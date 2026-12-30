//! Pressure is recomputed from live neighbors. Only placed sources drive a flood.
use crate::{dynamics::*, edit::Cell, inventory::DIRECTIONS, play::Game};
pub const WATER: u8 = 5;
pub const LAVA: u8 = 17;
pub const STREAM: u8 = 62;
pub const MOLTEN: u8 = 63;
pub fn liquid(m: u8) -> bool {
    matches!(m, WATER | LAVA | STREAM | MOLTEN)
}
pub fn hot(m: u8) -> bool {
    matches!(m, LAVA | MOLTEN)
}
pub fn strength(n: Node) -> u8 {
    match n.kind {
        WATER => 7,
        LAVA => 4,
        STREAM | MOLTEN => n.level,
        _ => 0,
    }
}
impl Game {
    fn pressure(&self, p: Cell, lava: bool) -> (u8, u8) {
        let mut best = (0, 0);
        if let Some(n) = self.sim.node(above(p)) {
            if hot(n.kind) == lava && strength(n) > 0 {
                return (strength(n), n.face);
            }
        }
        for (face, d) in DIRECTIONS.iter().enumerate() {
            let q = plus(p, *d);
            if let Some(n) = self.sim.node(q) {
                if hot(n.kind) == lava && strength(n) > best.0 + 1 {
                    let floor = self.block(below(q));
                    if floor != 0 && !liquid(floor) {
                        best = (strength(n) - 1, (face as u8 + 2) % 4);
                    }
                }
            }
        }
        best
    }
    // A dormant source can spread on the first update after respawn.
    // Use the same support and remaining strength checks as flow_to.
    pub(crate) fn incoming_lava(&self, p: Cell) -> bool {
        valid(p) && self.block(p) == 0 && self.pressure(p, true).0 != 0
    }
    fn flow_to(&mut self, p: Cell, q: Cell, lava: bool) {
        if !valid(q) || self.block(q) != 0 {
            return;
        }
        let (level, face) = self.pressure(q, lava);
        if level == 0 {
            return;
        }
        if self.replace(q, if lava { MOLTEN } else { STREAM }, face) {
            self.sim.change(q, |n| n.level = level);
        } else {
            self.sim.blocked = true;
            self.sim.schedule(p, 10);
        }
    }
    pub(crate) fn fluid_update(&mut self, p: Cell, n: Node) {
        let lava = hot(n.kind);
        for d in NEIGHBORS {
            let q = plus(p, d);
            let m = self.block(q);
            if liquid(m) && hot(m) != lava {
                let rock = if lava { p } else { q };
                if self.player.overlaps(rock) || !self.replace(rock, 12, 0) {
                    self.sim.schedule(p, 1);
                }
                return;
            }
        }
        let mut level = strength(n);
        if matches!(n.kind, STREAM | MOLTEN) {
            let (new, face) = self.pressure(p, lava);
            if new == 0 {
                self.replace(p, 0, 0);
                return;
            }
            if new != level || face != n.face {
                self.sim.change(p, |v| {
                    v.level = new;
                    v.face = face;
                });
                for d in NEIGHBORS {
                    self.sim.schedule(plus(p, d), 1);
                }
                level = new;
            }
        }
        let floor = self.block(below(p));
        if floor == 0 {
            self.flow_to(p, below(p), lava);
        } else if !liquid(floor) && level > 1 {
            for d in DIRECTIONS {
                self.flow_to(p, plus(p, d), lava);
            }
        }
    }
    pub fn current(&self, p: Cell) -> Option<Cell> {
        let n = self.sim.node(p)?;
        if n.kind != STREAM {
            return None;
        }
        let q = plus(p, DIRECTIONS[n.face as usize]);
        if self.block(below(p)) == 0 || liquid(self.block(below(p))) {
            Some(below(p))
        } else if self.block(q) == 0 || self.block(q) == STREAM {
            Some(q)
        } else {
            None
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{save, terrain::Terrain};
    #[test]
    fn spread_fall_seam_and_source_removal() {
        let mut g = Game::new(Terrain::islands(7));
        for x in 7..=23 {
            for z in -8..=8 {
                g.modify([x, 80, z], 3);
            }
        }
        assert!(g.modify([15, 83, 0], WATER));
        for _ in 0..25 {
            g.dynamics();
        }
        assert_eq!(g.block([15, 82, 0]), STREAM);
        assert_eq!(g.current([16, 81, 0]), Some([17, 81, 0]));
        assert_eq!(g.block([22, 81, 0]), 0);
        assert_eq!(g.sim.nodes, 87);
        let bytes = save::encode(&g, 1);
        save::decode(&bytes).unwrap().restore(&mut g);
        assert!(g.modify([15, 83, 0], 0));
        for _ in 0..40 {
            g.dynamics();
        }
        assert_eq!(g.sim.nodes, 0);
    }
    #[test]
    fn renew_basalt() {
        let mut g = Game::new(Terrain::islands(7));
        for x in 0..=6 {
            for dz in -1..=1 {
                g.modify([x, 81, dz], 3);
            }
            for dz in [-1, 1] {
                g.modify([x, 82, dz], 3);
            }
        }
        g.modify([0, 82, 0], 3);
        g.modify([6, 82, 0], 3);
        g.modify([1, 82, 0], WATER);
        g.modify([5, 82, 0], LAVA);
        for _ in 0..12 {
            g.dynamics();
        }
        let x = (2..5).find(|&x| g.block([x, 82, 0]) == 12).unwrap();
        for _ in 0..30 {
            assert!(g.modify([x, 82, 0], 0));
            for _ in 0..5 {
                g.dynamics();
            }
            assert_eq!(g.block([x, 82, 0]), 12);
        }
    }
}
