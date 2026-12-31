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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Growth {
    NoField,
    Dry,
    Dark,
    Growing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HarvestState {
    Ready,
    NoPower,
    Waiting,
    Blocked,
    IntakeBusy,
    Limit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Harvester {
    pub kind: u8,
    pub face: u8,
    pub power: u8,
    pub state: HarvestState,
}

fn harvest_item(kind: u8) -> u8 {
    if kind == REAPER {
        GRAIN
    } else {
        12
    }
}

impl Game {
    /// Evaluate the same conditions as a scheduled harvest without consuming a tick.
    pub fn harvester(&self, p: Cell) -> Option<Harvester> {
        let n = self
            .sim
            .node(p)
            .filter(|n| matches!(n.kind, REAPER | CUTTER))?;
        Some(self.inspect_harvester(p, n))
    }

    fn inspect_harvester(&self, p: Cell, n: Node) -> Harvester {
        use HarvestState::*;
        let target = ahead(p, n.face);
        let output = above(behind(p, n.face));
        let power = self.power(p);
        let state = if power == 0 {
            NoPower
        } else if self.block(target) != harvest_item(n.kind) {
            Waiting
        } else if !valid(output) || self.block(output) != 0 {
            Blocked
        } else if self
            .sim
            .node(below(output))
            .is_some_and(|v| v.kind == crate::depot::INTAKE && v.count > 0)
        {
            IntakeBusy
        } else if self.edits.0.len() >= MAX_EDITS
            || self.sim.bodies >= MAX_BODIES
            || self.sim.issued == u32::MAX
            || self.sim.node(target).is_some_and(|a| a.count != 0)
        {
            Limit
        } else {
            Ready
        };
        Harvester {
            kind: n.kind,
            face: n.face,
            power,
            state,
        }
    }

    /// Evaluate a seed at this cell without advancing its scheduled update.
    pub fn growth(&self, p: Cell) -> Growth {
        match self.sim.node(below(p)).filter(|n| n.kind == FIELD) {
            None => Growth::NoField,
            Some(n) if n.level == 0 => Growth::Dry,
            Some(_)
                if Field::default().amount(self.terrain, &self.edits, above(p), self.sun()) < 8 =>
            {
                Growth::Dark
            }
            _ => Growth::Growing,
        }
    }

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
                if self.growth(p) == Growth::Growing {
                    if n.level >= 4 {
                        self.replace(p, GRAIN, n.face);
                        return;
                    }
                    self.sim.change(p, |v| v.level += 1);
                }
                self.sim.schedule(p, 20);
            }
            REAPER | CUTTER => {
                let info = self.inspect_harvester(p, n);
                if info.state == HarvestState::Ready
                    && self.replace(
                        ahead(p, n.face),
                        if n.kind == REAPER { SEED } else { 0 },
                        n.face,
                    )
                {
                    let ok = self.drop_stack(above(behind(p, n.face)), harvest_item(n.kind), 1);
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
    fn inspecting_a_seed_predicts_growth_without_touching_the_save() {
        use Growth::*;
        let mut g = Game::new(Terrain::islands(8111));
        let seed = [-16, 71, 15];
        let bed = below(seed);
        let source = [-17, 70, 15];
        g.player.base = chunk(seed);
        assert!(g.modify(seed, SEED));
        let check = |g: &mut Game, expected| {
            let before = save::encode(g, 1);
            assert_eq!(g.growth(seed), expected);
            assert!(before == save::encode(g, 1));
            let n = g.sim.node(seed).unwrap();
            g.cultivate(seed, n);
            assert_eq!(
                g.sim.node(seed).unwrap().level,
                n.level + u8::from(expected == Growing)
            );
        };
        check(&mut g, NoField);
        assert!(g.modify(bed, FIELD));
        check(&mut g, Dry);
        assert!(g.modify(source, crate::fluid::WATER));
        g.cultivate(bed, g.sim.node(bed).unwrap());
        check(&mut g, Growing);
        g.sun_offset = crate::light::DAY / 2;
        check(&mut g, Dark);
        assert!(g.modify([-16, 72, 16], crate::light::PEARL));
        check(&mut g, Growing);
        assert!(g.modify(bed, 0));
        check(&mut g, NoField);
    }

    #[cfg(feature = "lava-light")]
    #[test]
    fn cooling_lava_takes_away_the_light_but_keeps_irrigation() {
        use crate::fluid::{LAVA, WATER};
        let mut g = Game::new(Terrain::islands(8111));
        g.sun_offset = crate::light::DAY / 2;
        let seed = [-16, 71, 15];
        let bed = below(seed);
        assert!(g.modify(bed, FIELD));
        assert!(g.modify(seed, SEED));
        assert!(g.modify([-17, 70, 15], WATER));
        g.cultivate(bed, g.sim.node(bed).unwrap());
        assert_eq!(g.growth(seed), Growth::Dark);
        let source = [-16, 72, 17];
        assert!(g.modify(source, LAVA));
        assert_eq!(g.growth(seed), Growth::Growing);
        let state = save::encode(&g, 1);
        save::decode(&state).unwrap().restore(&mut g);
        assert_eq!(g.growth(seed), Growth::Growing);
        assert!(g.modify(above(source), WATER));
        g.fluid_update(source, g.sim.node(source).unwrap());
        assert_eq!(g.block(source), 12);
        assert_eq!(g.growth(seed), Growth::Dark);
        let cooled = save::encode(&g, 2);
        save::decode(&cooled).unwrap().restore(&mut g);
        assert_eq!(g.growth(seed), Growth::Dark);
    }

    #[test]
    fn harvester_inspection_matches_the_next_scheduled_action() {
        use HarvestState::*;
        for kind in [CUTTER, REAPER] {
            for face in 0..4 {
                let mut g = Game::new(Terrain::islands(7));
                let p = [-16, 86, -1];
                g.player.base = chunk(p);
                g.bag.facing = face;
                let front = ahead(p, face);
                let rear = behind(p, face);
                let output = above(rear);
                let item = if kind == REAPER { GRAIN } else { 12 };
                assert!(g.harvester(p).is_none());
                assert!(g.modify(p, kind));
                let n = g.sim.node(p).unwrap();
                let check = |g: &mut Game, want| {
                    let before = save::encode(g, 1);
                    let info = g.harvester(p).unwrap();
                    assert_eq!((info.kind, info.face, info.state), (kind, face, want));
                    assert_eq!(info.power, if want == NoPower { 0 } else { 15 });
                    assert!(save::encode(g, 1) == before);
                    let old = g.block(front);
                    let count = g.total(item);
                    g.cultivate(p, n);
                    if want == Ready {
                        assert_eq!(g.block(front), if kind == REAPER { SEED } else { 0 });
                        assert_eq!(g.total(item), count + 1);
                    } else {
                        assert_eq!(g.block(front), old);
                        assert_eq!(g.total(item), count);
                    }
                };
                check(&mut g, NoPower);
                assert!(g.modify(below(p), LEVER));
                assert!(g.interact(below(p)));
                g.dynamics();
                check(&mut g, Waiting);
                assert!(g.modify(front, item));
                assert!(g.modify(output, 3));
                check(&mut g, Blocked);
                assert!(g.modify(output, 0));
                assert!(g.modify(rear, INTAKE));
                assert!(g.harvester(rear).is_none());
                assert!(g.deposit(rear, item, 1));
                check(&mut g, IntakeBusy);
                g.consume(rear, 1);
                let issued = g.sim.issued;
                g.sim.issued = u32::MAX;
                check(&mut g, Limit);
                g.sim.issued = issued;
                check(&mut g, Ready);
            }
        }
    }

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
