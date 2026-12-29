//! The marsh tuft and the nocturnal keel. Movement is resolved against
//! actual edits, with a short breadth-first search only near the player.
pub mod model;
use crate::{
    dynamics::*,
    edit::Cell,
    inventory::DIRECTIONS,
    life::{DEN, PLUME},
    light::Field,
    play::Game,
    pulse::ahead,
    terrain::{hash, HEIGHT},
};
use alloc::vec::Vec;
pub const TUFT: u8 = 5;
pub const KEEL: u8 = 6;
pub const MAX_WILD: usize = 48;
fn distance(a: Cell, b: Cell) -> i32 {
    (a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs()
}
pub fn creature(b: &Body) -> bool {
    matches!(b.kind, KEEL | TUFT)
}
impl Game {
    pub fn wild(&mut self, p: Cell, kind: u8) -> bool {
        if !matches!(kind, TUFT | KEEL)
            || self.occupied(p)
            || !matches!(self.block(p), 0 | 62)
            || self
                .sim
                .active(self.player.base)
                .filter(|b| creature(b))
                .count()
                >= MAX_WILD
        {
            return false;
        }
        self.sim.spawn(Body {
            kind,
            cell: p,
            hp: if kind == TUFT { 6 } else { 10 },
            ..Default::default()
        })
    }
    pub(crate) fn den(&mut self, p: Cell) {
        let q = above(p);
        if self.power(p) == 0
            && valid(q)
            && Field::default().amount(self.terrain, &self.edits, q, self.sun()) <= 4
        {
            self.wild(q, KEEL);
        }
        self.sim.schedule(p, 30);
    }
    pub(crate) fn wildlife(&mut self) {
        if !self.terrain.islands
            || self.ticks == 0
            || self.ticks % 600 != 0
            || self.player.pos[1] >= HEIGHT as f32
        {
            return;
        }
        let [x, y, z] = self.player.xyz();
        for i in 0..4 {
            let h = hash(self.terrain.seed, self.ticks as i32, i);
            let a = x + ((h & 31) as i32) - 16;
            let b = z + (((h >> 5) & 31) as i32) - 16;
            let column = self.terrain.column(a, b);
            let mut q = [a, column.crest() + 1, b];
            if y + 3 < column.ground as i32 {
                q[1] = y;
            }
            if !valid(q) || distance(q, [x, y, z]) < 6 {
                continue;
            }
            let floor = self.block(below(q));
            if !matches!(floor, 1..=4 | 8 | 12 | DEN) {
                continue;
            }
            let brightness = Field::default().amount(self.terrain, &self.edits, q, self.sun());
            let species = if brightness <= 4 {
                KEEL
            } else if brightness >= 10 && matches!(floor, 1 | 8) {
                TUFT
            } else {
                continue;
            };
            if self.wild(q, species) {
                break;
            }
        }
    }
    fn path_step(&self, b: Body, target: Cell) -> Option<Cell> {
        let flee = b.kind == TUFT;
        let distance0 = distance(b.cell, target);
        let roaming = distance0 > if flee { 5 } else { 12 };
        let limit = if roaming { 5 } else { 24 };
        let mut queue = Vec::with_capacity(limit);
        queue.push((b.cell, b.cell));
        let mut cursor = 0;
        let mut best = None;
        let mut score = distance0;
        let start = (hash(self.terrain.seed, b.id as i32, (b.age / 4) as i32) & 3) as usize;
        while cursor < queue.len() && queue.len() < limit {
            let (at, step) = queue[cursor];
            cursor += 1;
            for i in 0..4 {
                let mut p = plus(at, DIRECTIONS[(i + start) % 4]);
                if !matches!(self.block(p), 0 | 62 | 61) {
                    if self.block(above(at)) != 0 {
                        continue;
                    }
                    p = above(p);
                } else if self.block(below(p)) == 0 {
                    p = below(p);
                }
                if !valid(p)
                    || queue.iter().any(|(q, _)| *q == p)
                    || self.occupied(p)
                    || !matches!(self.block(p), 0 | 62 | 61)
                    || self.block(below(p)) == 0
                {
                    continue;
                }
                let first = if cursor == 1 { p } else { step };
                if roaming {
                    return Some(p);
                }
                queue.push((p, first));
                let d = distance(p, target);
                if (flee && d > score) || (!flee && d < score) {
                    best = Some(first);
                    score = d;
                    if d <= 1 && !flee {
                        return best;
                    }
                }
                if queue.len() == limit {
                    break;
                }
            }
        }
        best
    }
    pub(crate) fn animal(&mut self, b: &mut Body) -> bool {
        b.age = b.age.saturating_add(1);
        if b.hp == 0 {
            return !self.drop_stack(b.cell, PLUME, 1);
        }
        let p = b.cell;
        if crate::fluid::hot(self.block(p)) {
            b.hp = b.hp.saturating_sub(3);
        }
        let under = below(p);
        if let Some(q) = self.current(p).filter(|q| valid(*q) && !self.occupied(*q)) {
            if q[1] < p[1] {
                b.fall = b.fall.saturating_add(1);
            }
            b.cell = q;
            return true;
        }
        if matches!(self.block(under), 0 | 62 | 61) && valid(under) && !self.occupied(under) {
            b.cell = under;
            b.fall = b.fall.saturating_add(1);
            return true;
        }
        if b.fall > 3 {
            b.hp = b.hp.saturating_sub(b.fall - 3);
        }
        b.fall = 0;
        if b.hp == 0 {
            return !self.drop_stack(b.cell, PLUME, 1);
        }
        if b.wait > 0 {
            b.wait -= 1;
            return true;
        }
        let target = self.player.xyz();
        if b.kind == KEEL && distance(p, target) <= 1 {
            self.hurt(3);
            b.wait = 8;
        } else {
            if let Some(next) = self.path_step(*b, target) {
                b.face = (0..4)
                    .find(|&f| {
                        let q = ahead(p, f);
                        q[0] == next[0] && q[2] == next[2]
                    })
                    .unwrap_or(0);
                b.cell = next;
            }
            b.wait = if b.kind == KEEL { 2 } else { 4 };
        }
        true
    }
    pub fn swing(&mut self) -> bool {
        let eye = self.player.eye();
        let dir = self.player.direction();
        let [x, z] = self.player.base;
        let mut hit = None;
        for step in 1..=16 {
            let at: Cell = core::array::from_fn(|i| {
                libm::floorf(eye[i] + dir[i] * step as f32 * 0.25) as i32 + [x * 16, 0, z * 16][i]
            });
            if !matches!(self.block(at), 0 | 62 | 61) {
                break;
            }
            if let Some(r) = self.sim.regions.get(&chunk(at)) {
                if let Some(b) = r
                    .bodies
                    .values()
                    .find(|b| creature(b) && (b.cell == at || above(b.cell) == at))
                {
                    hit = Some((chunk(at), b.id));
                    break;
                }
            }
        }
        if let Some((k, id)) = hit {
            let b = self
                .sim
                .regions
                .get_mut(&k)
                .unwrap()
                .bodies
                .get_mut(&id)
                .unwrap();
            b.hp = b.hp.saturating_sub(if self.life.wear > 0 { 6 } else { 3 });
            self.life.wear = self.life.wear.saturating_sub(1);
            return true;
        }
        false
    }
}
// Isolated camera for a full population of moving animals.
pub fn herd(g: &mut Game, count: i32) {
    use crate::simulation::Mode;
    g.player.switch(Mode::Fly);
    g.player.pos = [8.5, 85., 14.5];
    g.player.pitch = -0.43;
    g.player.yaw = 0.;
    for z in -4..20 {
        for x in -4..20 {
            assert!(g.modify([x, 81, z], 3));
        }
    }
    for i in 0..count {
        let kind = if i % 2 == 0 { KEEL } else { TUFT };
        assert!(g.wild([4 + i % 8, 82, 1 + i / 8], kind));
    }
    g.pending.clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::Terrain;
    #[test]
    fn hostile_navigation_attack_and_melee_drop() {
        let mut g = Game::new(Terrain::islands(7));
        for x in 3..=12 {
            for z in -2..12 {
                g.modify([x, 80, z], 3);
            }
        }
        g.player.pos = [8.5, 81., 8.5];
        g.bag.creative = false;
        for y in 81..=82 {
            g.modify([8, y, 5], 3);
        }
        g.wild([8, 81, 3], KEEL);
        for _ in 0..45 {
            g.dynamics();
        }
        assert!(g.life.hp < 20);
        let b = *g.sim.active([0; 2]).next().unwrap();
        let [x, _, z] = b.cell;
        g.player.yaw = libm::atan2f((x - 8) as f32, (8 - z) as f32);
        for _ in 0..4 {
            assert!(g.swing());
        }
        g.dynamics();
        assert_eq!(g.total(PLUME), 1);
        assert!(!g.sim.active([0; 2]).any(creature));
        g.wild([7, 81, 8], TUFT);
        for _ in 0..10 {
            g.dynamics();
        }
        assert!(g
            .sim
            .active([0; 2])
            .any(|b| creature(b) && distance(b.cell, g.player.xyz()) > 1));
    }
    #[test]
    fn dark_den_obeys_lamp_and_power() {
        let mut g = Game::new(Terrain::islands(7));
        let p = [15, 80, 1];
        g.modify(p, DEN);
        g.dynamics();
        assert_eq!(g.sim.bodies, 0);
        g.modify([15, 84, 1], 3);
        g.modify([16, 81, 1], 15);
        for _ in 0..33 {
            g.dynamics();
        }
        assert_eq!(g.sim.bodies, 0);
        g.modify([16, 81, 1], 0);
        g.modify([14, 80, 1], 19);
        g.interact([14, 80, 1]);
        for _ in 0..37 {
            g.dynamics();
        }
        assert_eq!(g.sim.bodies, 0);
        g.interact([14, 80, 1]);
        g.dynamics();
        g.dynamics();
        assert_eq!(g.sim.bodies, 1);
        g.player.base = [10, 10];
        let frozen = g.sim.clone();
        for _ in 0..20 {
            g.dynamics();
        }
        assert_eq!(g.sim, frozen);
    }
}
