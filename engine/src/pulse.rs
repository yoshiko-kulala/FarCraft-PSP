//! Tide signals. Sample all inputs first; changes only affect the next update.
use crate::{dynamics::*, edit::Cell, inventory::DIRECTIONS, play::Game};
use alloc::vec::Vec;
pub const WIRE: u8 = 18;
pub const LEVER: u8 = 19;
pub const BUTTON: u8 = 20;
pub const PLATE: u8 = 21;
pub const DELAY: u8 = 22;
pub const SENSE: u8 = 23;
pub const NOT: u8 = 24;
pub const AND: u8 = 25;
pub const OR: u8 = 26;
pub const XOR: u8 = 27;
pub const CLOCK: u8 = 28;
pub const MEMORY: u8 = 29;
pub const COMPARE: u8 = 30;
pub fn circuit(id: u8) -> bool {
    (WIRE..=COMPARE).contains(&id) || id == crate::rail::DETECT
}
pub fn ahead(p: Cell, face: u8) -> Cell {
    plus(p, DIRECTIONS[face as usize])
}
pub fn behind(p: Cell, face: u8) -> Cell {
    ahead(p, (face + 2) % 4)
}
fn on(v: bool) -> u8 {
    if v {
        15
    } else {
        0
    }
}
impl Game {
    pub fn interact(&mut self, p: Cell) -> bool {
        if self.block(p) == crate::life::CAMP {
            // Do not displace a working home with a covered site. An
            // existing registration survives a later obstruction.
            if !self.bag.creative && !self.clear_camp(p) {
                return false;
            }
            self.life.home = p;
            return true;
        }
        if crate::depot::container(self.block(p)) {
            return self.stow(p);
        }
        if crate::rail::track(self.block(p)) {
            return self.unload_cart(p) || self.board(p);
        }
        let Some(n) = self.sim.node(p) else {
            return false;
        };
        let v = match n.kind {
            LEVER => n.setting ^ 1,
            BUTTON => 4,
            DELAY | CLOCK => n.setting.wrapping_add(1) % 8,
            _ => return false,
        };
        self.sim.change(p, |a| a.setting = v);
        self.sim.schedule(p, 1);
        true
    }
    pub fn output(&self, from: Cell, to: Cell) -> u8 {
        self.sim.node(from).map_or(0, |n| {
            if matches!(n.kind, DELAY..=XOR | MEMORY | COMPARE) && ahead(from, n.face) != to {
                0
            } else {
                n.signal
            }
        })
    }
    pub fn power(&self, p: Cell) -> u8 {
        NEIGHBORS
            .iter()
            .map(|&d| self.output(plus(p, d), p))
            .max()
            .unwrap_or(0)
    }
    pub fn other_at(&self, p: Cell) -> bool {
        if !self.peer_bounds.is_empty() {
            return self
                .peer_bounds
                .iter()
                .any(|(lo, hi)| (0..3).all(|i| (lo[i]..=hi[i]).contains(&p[i])));
        }
        self.visitors.iter().any(|&v| p == v || p == above(v))
    }
    pub fn occupied(&self, p: Cell) -> bool {
        self.occupied_by(p, |_| true)
    }
    // A stack can trigger a plate without supporting a falling creature.
    pub(crate) fn blocks_creature(&self, p: Cell) -> bool {
        self.occupied_by(p, |b| b.kind != crate::depot::DROP)
    }
    fn occupied_by(&self, p: Cell, blocks: impl Fn(&Body) -> bool) -> bool {
        self.player.overlaps(p)
            || self.other_at(p)
            || self
                .sim
                .regions
                .get(&chunk(p))
                .is_some_and(|r| r.bodies.values().any(|b| b.cell == p && blocks(b)))
    }
    fn sample(&self, p: Cell, mut n: Node) -> (Node, bool) {
        let f = n.face;
        let back = behind(p, f);
        let a = self.output(back, p);
        let left = self.output(ahead(p, (f + 3) % 4), p);
        let right = self.output(ahead(p, (f + 1) % 4), p);
        let mut repeat = false;
        n.signal = match n.kind {
            LEVER => on(n.setting != 0),
            BUTTON => {
                repeat = n.setting > 0;
                n.setting = n.setting.saturating_sub(1);
                on(repeat)
            }
            PLATE | crate::rail::DETECT => {
                repeat = true;
                on(self.occupied(above(p)))
            }
            WIRE => self.power(p).saturating_sub(1),
            DELAY => {
                let d = 2 + n.setting.min(7);
                n.memory = ((n.memory << 1) | ((a != 0) as u16)) & ((1 << d) - 1);
                repeat = n.memory != 0;
                on(n.memory & (1 << (d - 1)) != 0)
            }
            SENSE => {
                let prev = n.memory;
                n.memory = 1 + self.block(back) as u16 + ((a as u16) << 8);
                let edge = prev != 0 && prev != n.memory;
                repeat = edge;
                on(edge)
            }
            NOT => on(a == 0),
            AND => on(left > 0 && right > 0),
            OR => on(left > 0 || right > 0),
            XOR => on((left > 0) ^ (right > 0)),
            CLOCK => {
                repeat = true;
                n.age = n.age.wrapping_add(1);
                if n.age >= n.setting as u16 + 3 {
                    n.age = 0;
                    15 - n.signal
                } else {
                    n.signal
                }
            }
            MEMORY => {
                if right > 0 {
                    0
                } else if left > 0 {
                    15
                } else {
                    n.signal
                }
            }
            COMPARE => {
                if a >= left.max(right) {
                    a
                } else {
                    0
                }
            }
            _ => 0,
        };
        (n, repeat)
    }
    pub(crate) fn signals(&mut self, cells: &[Cell]) {
        let changes: Vec<_> = cells
            .iter()
            .filter_map(|&p| {
                let n = self.sim.node(p)?;
                if !circuit(n.kind) {
                    return None;
                }
                let (next, repeat) = self.sample(p, n);
                Some((p, n.signal, next, repeat))
            })
            .collect();
        for &(p, _, v, _) in &changes {
            self.sim.change(p, |n| *n = v);
        }
        for (p, old, v, repeat) in changes {
            if repeat {
                self.sim.schedule(p, 1);
            }
            if v.signal != old {
                for d in NEIGHBORS {
                    self.sim.schedule(plus(p, d), 1);
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{save, terrain::Terrain};
    #[test]
    fn truth_tables_and_simultaneous_inputs() {
        for (kind, answers) in [(AND, 8), (OR, 14), (XOR, 6), (MEMORY, 2)] {
            for bits in 0..4 {
                let mut g = Game::new(Terrain::islands(7));
                let p = [16, 90, 0];
                g.modify(p, kind);
                for (i, x) in [15, 17].into_iter().enumerate() {
                    g.modify([x, 90, 0], LEVER);
                    if bits & (1 << i) != 0 {
                        g.interact([x, 90, 0]);
                    }
                }
                g.dynamics();
                assert_eq!(g.power([16, 90, -1]), 0);
                g.dynamics();
                assert_eq!(g.power([16, 90, -1]), on(answers & (1 << bits) != 0));
            }
        }
    }
    #[test]
    fn delayed_pulse_and_clock_recover_exact_phase() {
        let mut g = Game::new(Terrain::islands(7));
        for (z, id) in [
            (2, BUTTON),
            (1, WIRE),
            (0, DELAY),
            (-1, COMPARE),
            (-2, NOT),
            (-3, SENSE),
        ] {
            g.modify([16, 91, z], id);
        }
        g.modify([7, 91, 0], CLOCK);
        g.dynamics();
        // The inverter goes high on its first sample. Its initial edge is real.
        g.dynamics();
        assert_eq!(g.power([16, 91, -4]), 15);
        g.dynamics();
        assert_eq!(g.power([16, 91, -4]), 0);
        g.interact([16, 91, 2]);
        let mut pulse = Vec::new();
        let mut edges = 0;
        let mut clocks = 0;
        for i in 0..32 {
            g.dynamics();
            if i == 2 {
                let bytes = save::encode(&g, 1);
                save::decode(&bytes).unwrap().restore(&mut g);
            }
            if g.power([16, 91, -2]) > 0 {
                pulse.push(i);
            }
            if g.power([16, 91, -4]) > 0 {
                edges += 1;
            }
            if g.power([7, 91, 1]) > 0 {
                clocks += 1;
            }
        }
        assert_eq!(pulse, [4, 5, 6, 7]);
        assert_eq!(edges, 2);
        assert!((14..=18).contains(&clocks));
    }
    #[test]
    fn loops_attenuate_and_plate_releases() {
        let mut g = Game::new(Terrain::islands(7));
        g.player.pos = [8.5, 90., 8.5];
        g.modify([8, 89, 8], PLATE);
        for x in 9..=15 {
            for z in 8..=9 {
                g.modify([x, 89, z], WIRE);
            }
        }
        for _ in 0..12 {
            g.dynamics();
        }
        assert_eq!(g.power([15, 90, 8]), 8);
        g.player.pos[1] = 95.;
        for _ in 0..18 {
            g.dynamics();
        }
        assert_eq!(g.power([9, 90, 9]), 0);
    }
}
