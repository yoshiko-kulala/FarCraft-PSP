//! A stroke is one atomic cell displacement at the 10 Hz boundary.
use crate::{
    dynamics::*,
    edit::{Cell, MAX_EDITS},
    inventory::DIRECTIONS,
    play::{Game, Local},
    pulse::ahead,
    terrain::LIMIT,
};
pub const RAM: u8 = 31;
pub const GRIP: u8 = 32;
pub const GATE: u8 = 33;
pub const HEAD: u8 = 60;
pub const OPEN: u8 = 61;
pub const STROKE: usize = 8;
fn movable(id: u8) -> bool {
    matches!(id,1..=3|6..=15)
}
pub fn machine(id: u8) -> bool {
    matches!(id, RAM | GRIP | GATE | OPEN)
}
impl Game {
    // Only the leading cell can overlap an actor. All destinations and the
    // worst-case edit count are checked before the first world write.
    fn shove(&mut self, p: Cell, face: u8) -> bool {
        let q = ahead(p, face);
        if self.other_at(p)
            || self.other_at(q)
            || !valid(q)
            || self.block(q) != 0
            || self
                .sim
                .regions
                .get(&chunk(q))
                .is_some_and(|r| r.bodies.values().any(|b| b.cell == q))
        {
            return false;
        }
        let mut moved = self.player;
        if self.player.overlaps(p) {
            // A stroke against the head could otherwise leave the cart
            // behind in a different chunk with its occupant flag set.
            if self.rider().is_some() {
                return false;
            }
            let d = DIRECTIONS[face as usize];
            moved.pos[0] += d[0] as f32;
            moved.pos[2] += d[2] as f32;
            for (i, j) in [(0, 0), (2, 1)] {
                let shift = libm::floorf(moved.pos[i] / 16.) as i32;
                moved.base[j] += shift;
                moved.pos[i] -= (shift * 16) as f32;
                if moved.base[j].unsigned_abs() > LIMIT as u32 / 16 {
                    return false;
                }
            }
            if moved.blocked(
                &Local {
                    terrain: self.terrain,
                    edits: &self.edits,
                    tile: &self.tile,
                    origin: self.origin,
                },
                moved.pos,
            ) || moved.overlaps(p)
                || self
                    .visitors
                    .iter()
                    .any(|&v| moved.overlaps(v) || moved.overlaps(above(v)))
            {
                return false;
            }
        }
        let bodies: alloc::vec::Vec<_> = self
            .sim
            .regions
            .get(&chunk(p))
            .into_iter()
            .flat_map(|r| r.bodies.values())
            .filter(|b| b.cell == p)
            .copied()
            .collect();
        if !bodies.is_empty() && moved.overlaps(q) {
            return false;
        }
        for mut body in bodies {
            self.sim
                .regions
                .get_mut(&chunk(p))
                .unwrap()
                .bodies
                .remove(&body.id);
            body.cell = q;
            self.sim
                .regions
                .entry(chunk(q))
                .or_default()
                .bodies
                .insert(body.id, body);
        }
        self.player = moved;
        true
    }
    fn extend(&mut self, p: Cell, face: u8) -> bool {
        let first = ahead(p, face);
        let mut at = first;
        let mut line = [([0; 3], 0); STROKE];
        let mut len = 0;
        while valid(at) {
            let m = self.block(at);
            if m == 0 {
                break;
            }
            if !movable(m) || len == STROKE {
                return false;
            }
            line[len] = (at, m);
            len += 1;
            at = ahead(at, face);
        }
        if !valid(at) || self.edits.0.len() + len + 1 > MAX_EDITS {
            return false;
        }
        if self.occupied(at) && !self.shove(at, face) {
            return false;
        }
        for &(source, m) in line[..len].iter().rev() {
            if self.block(at) != m {
                self.replace(at, m, face);
            }
            at = source;
        }
        self.replace(first, HEAD, face)
    }
    fn retract(&mut self, p: Cell, n: Node) -> bool {
        let h = ahead(p, n.face);
        if self.block(h) != HEAD || self.edits.0.len() + 2 > MAX_EDITS {
            return false;
        }
        let target = ahead(h, n.face);
        let id = self.block(target);
        if n.kind == GRIP && valid(target) && movable(id) {
            self.replace(target, 0, 0);
            self.replace(h, id, 0)
        } else {
            self.replace(h, 0, 0)
        }
    }
    pub(crate) fn actuate(&mut self, p: Cell, n: Node) {
        let powered = self.power(p) != 0;
        let ok = match n.kind {
            GATE if powered => self.replace(p, OPEN, n.face),
            OPEN if !powered => !self.occupied(p) && self.replace(p, GATE, n.face),
            RAM | GRIP if powered != (n.flags & 1 != 0) => {
                let done = if powered {
                    self.extend(p, n.face)
                } else {
                    self.retract(p, n)
                };
                if done {
                    self.sim.change(p, |v| v.flags ^= 1);
                }
                done
            }
            _ => true,
        };
        if !ok {
            self.sim.schedule(p, 3);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        pulse::{LEVER, PLATE},
        terrain::Terrain,
    };
    #[test]
    fn push_pull_and_overload() {
        let mut g = Game::new(Terrain::islands(7));
        g.bag.facing = 1;
        g.modify([15, 90, 0], GRIP);
        g.modify([14, 90, 0], LEVER);
        for x in 16..25 {
            g.modify([x, 90, 0], 3);
        }
        g.interact([14, 90, 0]);
        let before = g.edits.clone();
        for _ in 0..4 {
            g.dynamics();
        }
        assert_eq!(g.edits, before);
        g.modify([24, 90, 0], 0);
        for _ in 0..5 {
            g.dynamics();
        }
        assert_eq!(g.block([16, 90, 0]), HEAD);
        assert_eq!(g.block([24, 90, 0]), 3);
        assert!(!g.modify([16, 90, 0], 0));
        assert!(!g.modify([15, 90, 0], 0));
        g.interact([14, 90, 0]);
        for _ in 0..5 {
            g.dynamics();
        }
        assert_eq!(g.block([16, 90, 0]), 3);
        assert_eq!(g.block([17, 90, 0]), 0);
        assert_eq!((16..26).filter(|&x| g.block([x, 90, 0]) == 3).count(), 8);
    }
    #[test]
    fn seated_player_and_cart_block_a_stroke_together() {
        use crate::rail::{CART, RAIL};
        for y in [81, 82] {
            let mut g = Game::new(Terrain::islands(7));
            let track = [15, 80, 3];
            let ram = [14, y, 3];
            g.bag.facing = 1;
            assert!(g.modify(track, RAIL));
            assert!(g.launch_cart(track, CART));
            assert!(g.board(track));
            assert!(g.modify(ram, RAM));
            let before = crate::save::encode(&g, 1);
            assert!(!g.extend(ram, 1));
            assert_eq!(crate::save::encode(&g, 1), before);
            assert_eq!(g.player.xyz(), g.rider().unwrap().cell);
            assert!(g.board(track));
            if y == 82 {
                assert!(g.extend(ram, 1));
                assert_eq!(g.player.xyz(), [16, 81, 3]);
            }
        }
    }

    #[test]
    fn player_shove_checks_room_and_rebases() {
        let mut g = Game::new(Terrain::islands(7));
        g.bag.facing = 1;
        g.modify([14, 90, 3], RAM);
        g.modify([13, 90, 3], LEVER);
        g.modify([16, 91, 3], 3);
        g.player.pos = [15.5, 90., 3.5];
        g.interact([13, 90, 3]);
        for _ in 0..5 {
            g.dynamics();
        }
        assert_eq!(g.player.xyz(), [15, 90, 3]);
        assert_eq!(g.block([15, 90, 3]), 0);
        g.modify([16, 91, 3], 0);
        for _ in 0..5 {
            g.dynamics();
        }
        assert_eq!(g.player.xyz(), [16, 90, 3]);
        assert_eq!(g.player.base, [1, 0]);
        assert_eq!(g.block([15, 90, 3]), HEAD);
    }
    #[test]
    fn visitor_blocks_a_stroke_and_its_cross_chunk_payload() {
        let mut g = Game::new(Terrain::islands(7));
        let start = [14, 90, 3];
        let p = ahead(start, 1);
        let q = ahead(p, 1);
        g.bag.facing = 1;
        assert!(g.modify(start, RAM));
        g.visitors.push(below(p));
        assert!(!g.extend(start, 1));
        g.visitors[0] = q;
        assert!(g.drop_stack(p, 3, 17));
        assert!(g.drop_stack(p, 3, 2));
        let old = crate::save::encode(&g, 1);
        assert!(!g.extend(start, 1));
        assert_eq!(crate::save::encode(&g, 1), old);
        g.visitors.clear();
        assert!(g.extend(start, 1));
        assert_eq!(g.block(p), HEAD);
        let cargo = g.sim.active(chunk(start)).collect::<alloc::vec::Vec<_>>();
        assert_eq!(cargo.len(), 1);
        assert_eq!((cargo[0].cell, cargo[0].item, cargo[0].count), (q, 3, 19));
        assert!(g.sim.regions[&chunk(q)].bodies.contains_key(&cargo[0].id));
    }
    #[test]
    fn visitor_blocks_a_falling_grain_until_clear() {
        let mut g = Game::new(Terrain::islands(7));
        let foot = [16, 87, 3];
        let source = above(above(foot));
        assert!(g.modify(below(foot), 3));
        assert!(g.modify(source, GRAVEL));
        g.visitors.push(foot);
        for _ in 0..8 {
            g.dynamics();
        }
        assert_eq!(
            g.sim
                .active(chunk(source))
                .find(|b| b.kind == FALL)
                .unwrap()
                .cell,
            source
        );
        g.visitors.clear();
        for _ in 0..8 {
            g.dynamics();
        }
        assert_eq!(g.block(foot), GRAVEL);
        assert!(!g.sim.active(chunk(source)).any(|b| b.kind == FALL));
    }
    #[test]
    fn concurrent_strokes_and_gate_hold() {
        let mut g = Game::new(Terrain::islands(73));
        for (x, face, lever) in [(14, 1, 13), (18, 3, 19)] {
            g.bag.facing = face;
            g.modify([x, 90, 0], RAM);
            g.modify([x, 90, 1], LEVER);
            g.interact([x, 90, 1]);
            g.modify([x + (x - lever), 90, 0], 3);
        }
        g.modify([8, 90, 7], GATE);
        g.modify([8, 89, 7], PLATE);
        g.player.pos = [8.5, 90., 7.5];
        for _ in 0..3 {
            g.dynamics();
        }
        assert_eq!((15..=17).filter(|&x| g.block([x, 90, 0]) == 3).count(), 2);
        assert_eq!(g.block([8, 90, 7]), OPEN);
        g.player.pos[1] = 90.5;
        for _ in 0..3 {
            g.dynamics();
        }
        assert_eq!(g.block([8, 90, 7]), OPEN);
        g.player.pos[1] = 94.;
        for _ in 0..5 {
            g.dynamics();
        }
        assert_eq!(g.block([8, 90, 7]), GATE);
    }
}
