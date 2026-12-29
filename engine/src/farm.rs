//! Moisture and growth depend on local water and live illumination.
use crate::{
    dynamics::*,
    edit::{Cell, MAX_EDITS},
    life::*,
    light::Field,
    play::Game,
    pulse::{ahead, behind},
};
pub fn farm(m: u8) -> bool {
    matches!(m, FIELD | SEED | GRAIN | REAPER | CUTTER)
}
impl Game {
    pub(crate) fn cultivate(&mut self, p: Cell, n: Node) {
        match n.kind {
            FIELD => {
                let wet = NEIGHBORS
                    .iter()
                    .any(|&d| matches!(self.block(plus(p, d)), 5 | 62));
                self.sim.change(p, |v| {
                    v.level = if wet { 7 } else { v.level.saturating_sub(1) }
                });
                self.sim.schedule(p, 10);
            }
            SEED => {
                if self
                    .sim
                    .node(below(p))
                    .is_some_and(|a| a.kind == FIELD && a.level > 0)
                    && Field::default().amount(self.terrain, &self.edits, above(p), self.sun()) >= 8
                {
                    if n.level >= 4 {
                        self.replace(p, GRAIN, n.face);
                        return;
                    }
                    self.sim.change(p, |v| v.level += 1);
                }
                self.sim.schedule(p, 20);
            }
            REAPER | CUTTER => {
                let target = ahead(p, n.face);
                let output = above(behind(p, n.face));
                let crop = n.kind == REAPER;
                let material = if crop { GRAIN } else { 12 };
                if self.power(p) > 0
                    && self.block(target) == material
                    && valid(output)
                    && self.block(output) == 0
                    && self
                        .sim
                        .node(below(output))
                        .is_none_or(|v| v.kind != crate::depot::INTAKE || v.count == 0)
                    && self.edits.0.len() < MAX_EDITS
                    && self.sim.bodies < MAX_BODIES
                    && self.sim.issued < u32::MAX
                    && self.sim.node(target).is_none_or(|a| a.count == 0)
                    && self.replace(target, if crop { SEED } else { 0 }, n.face)
                {
                    let ok = self.drop_stack(output, material, 1);
                    debug_assert!(ok);
                }
                self.sim.schedule(p, 5);
            }
            _ => {}
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{depot::*, pulse::LEVER, save, terrain::Terrain};
    #[test]
    fn no_growth_until_water_then_self_replant() {
        let mut g = Game::new(Terrain::islands(73));
        g.bag.facing = 1;
        for (p, id) in [
            ([16, 84, 1], FIELD),
            ([16, 85, 1], SEED),
            ([15, 85, 1], REAPER),
            ([15, 85, 2], LEVER),
            ([14, 85, 1], INTAKE),
            ([13, 85, 1], CHEST),
        ] {
            assert!(g.modify(p, id));
        }
        g.sim.change([14, 85, 1], |n| n.face = 3);
        g.interact([15, 85, 2]);
        for _ in 0..150 {
            g.dynamics();
        }
        assert_eq!(g.total(GRAIN), 0);
        for d in NEIGHBORS {
            let p = plus([16, 84, 0], d);
            if g.block(p) == 0 {
                g.modify(p, 3);
            }
        }
        g.modify([16, 84, 0], 5);
        for i in 0..500 {
            if i == 59 {
                save::decode(&save::encode(&g, 1)).unwrap().restore(&mut g);
            }
            g.dynamics();
        }
        let grown = g.sim.node([13, 85, 1]).unwrap().count;
        assert!(grown >= 4);
        assert_eq!(g.total(GRAIN), grown as usize);
    }
}
