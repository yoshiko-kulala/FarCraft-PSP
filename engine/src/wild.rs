//! The marsh tuft and the nocturnal keel. Movement is resolved against
//! actual edits, with a short breadth-first search only near the player.
pub mod model;
mod species;
use crate::{
    dynamics::*,
    edit::Cell,
    inventory::DIRECTIONS,
    life::DEN,
    light::Field,
    play::Game,
    pulse::ahead,
    terrain::{hash, HEIGHT},
};
use alloc::vec::Vec;
pub use species::{species, Model, Reaction, Species};
pub const TUFT: u8 = 5;
pub const KEEL: u8 = 6;
pub const MAX_WILD: usize = 48;
pub const DEN_LIGHT_LIMIT: u8 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DenState {
    Sleeping,
    Powered,
    Blocked,
    Bright,
    Occupied,
    Full,
    Ready,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DenInfo {
    pub power: u8,
    pub light: Option<u8>,
    pub state: DenState,
}
fn distance(a: Cell, b: Cell) -> i32 {
    (a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs()
}
pub fn creature(b: &Body) -> bool {
    species(b.kind).is_some()
}
impl Game {
    fn wild_space(&self, p: Cell) -> Option<DenState> {
        if self.occupied(p) {
            Some(DenState::Occupied)
        } else if !matches!(self.block(p), 0 | 62) {
            Some(DenState::Blocked)
        } else if self
            .sim
            .active(self.player.base)
            .filter(|b| creature(b))
            .count()
            >= MAX_WILD
        {
            Some(DenState::Full)
        } else {
            None
        }
    }

    fn den_light(&self, q: Cell) -> u8 {
        Field::default().amount(self.terrain, &self.edits, q, self.sun())
    }

    /// Inspect the next possible spawn without consuming an event, allocating
    /// an entity ID or setting the simulation's capacity warning.
    pub fn den_info(&self, p: Cell) -> Option<DenInfo> {
        if self.sim.node(p)?.kind != DEN {
            return None;
        }
        let q = above(p);
        let power = self.power(p);
        let light = valid(q).then(|| self.den_light(q));
        let state = if !awake(chunk(p), self.player.base) {
            DenState::Sleeping
        } else if power != 0 {
            DenState::Powered
        } else if light.is_none() || !matches!(self.block(q), 0 | 62) {
            DenState::Blocked
        } else if light.is_some_and(|v| v > DEN_LIGHT_LIMIT) {
            DenState::Bright
        } else if let Some(reason) = self.wild_space(q) {
            reason
        } else if self.sim.bodies >= MAX_BODIES || self.sim.issued == u32::MAX {
            DenState::Full
        } else {
            DenState::Ready
        };
        Some(DenInfo {
            power,
            light,
            state,
        })
    }

    pub fn wild(&mut self, p: Cell, kind: u8) -> bool {
        let Some(rule) = species(kind) else {
            return false;
        };
        if self.wild_space(p).is_some() {
            return false;
        }
        self.sim.spawn(Body {
            kind,
            cell: p,
            hp: rule.hp,
            ..Default::default()
        })
    }
    pub(crate) fn den(&mut self, p: Cell) {
        let q = above(p);
        if self.power(p) == 0 && valid(q) && self.den_light(q) <= DEN_LIGHT_LIMIT {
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
        // Use the occupied storey while standing on a constructed floor.
        // Otherwise a draw far below the deck can consume the only spawn.
        // Never scan all heights or give a column a second attempt.
        let on_deck = self.player.grounded
            && self
                .edits
                .get([x, y - 1, z])
                .is_some_and(|id| id != 0 && !crate::fluid::liquid(id))
            && y > self.terrain.column(x, z).crest() + 1;
        for i in 0..4 {
            let h = hash(self.terrain.seed, self.ticks as i32, i);
            let a = x + ((h & 31) as i32) - 16;
            let b = z + (((h >> 5) & 31) as i32) - 16;
            let column = self.terrain.column(a, b);
            let mut q = [a, column.crest() + 1, b];
            // A low porch must not suppress the adjacent natural ground.
            // Outside the same three-cell band as the underground check,
            // restrict a raised host to its current level, even above air.
            let raised =
                on_deck && y > q[1] && (y - q[1] > 3 || self.edits.get([a, y - 1, b]).is_some());
            if y + 3 < column.ground as i32 || raised {
                q[1] = y;
            }
            // All visitors use the same exclusion distance as the host.
            // Keep the four draws and the active simulation centred on
            // the host. A den has its own occupancy and power rules.
            if !valid(q)
                || core::iter::once([x, y, z])
                    .chain(self.visitors.iter().copied())
                    .any(|v| distance(q, v) < 6)
            {
                continue;
            }
            let floor = self.block(below(q));
            let Some(kind) = species::natural(floor, || {
                Field::default().amount(self.terrain, &self.edits, q, self.sun())
            }) else {
                continue;
            };
            if self.wild(q, kind) {
                break;
            }
        }
    }
    fn path_step(&self, b: Body, target: Cell, rule: &Species) -> Option<Cell> {
        let flee = rule.reaction == Reaction::Flee;
        let distance0 = distance(b.cell, target);
        let roaming = distance0 > rule.range;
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
                    || self.blocks_creature(p)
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
    pub(crate) fn animal(&mut self, b: &mut Body, rule: &Species) -> bool {
        b.age = b.age.saturating_add(1);
        if b.hp == 0 {
            return !self.drop_stack(b.cell, rule.drop.0, rule.drop.1);
        }
        let p = b.cell;
        if crate::fluid::hot(self.block(p)) {
            b.hp = b.hp.saturating_sub(3);
        }
        let under = below(p);
        let current = self.current(p).filter(|q| valid(*q));
        if current == Some(under)
            || (valid(under)
                && matches!(
                    self.block(under),
                    0 | crate::fluid::STREAM | crate::motion::OPEN
                ))
        {
            // A busy shaft delays the fall. Only a floor ends it.
            if !self.blocks_creature(under) {
                b.cell = under;
                b.fall = b.fall.saturating_add(1);
            }
            return true;
        }
        // Settle each landing before the channel can carry us over another lip.
        if b.fall > 3 {
            b.hp = b.hp.saturating_sub(b.fall - 3);
        }
        b.fall = 0;
        if b.hp == 0 {
            return !self.drop_stack(b.cell, rule.drop.0, rule.drop.1);
        }
        if let Some(q) = current.filter(|&q| !self.blocks_creature(q)) {
            b.cell = q;
            return true;
        }
        if b.wait > 0 {
            b.wait -= 1;
            return true;
        }
        let target = self.player.xyz();
        if let Reaction::Pursue { damage, recovery } = rule.reaction {
            if distance(p, target) <= 1 {
                self.hurt(damage);
                b.wait = recovery;
                return true;
            }
        }
        // Keep close attacks, but do not climb out to bypass the queue.
        if current.is_some() {
            return true;
        }
        if let Some(next) = self.path_step(*b, target, rule) {
            b.face = (0..4)
                .find(|&f| {
                    let q = ahead(p, f);
                    q[0] == next[0] && q[2] == next[2]
                })
                .unwrap_or(0);
            b.cell = next;
        }
        b.wait = rule.rest;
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
                if let Some(b) = r.bodies.values().find(|b| {
                    b.cell[0] == at[0]
                        && b.cell[2] == at[2]
                        && at[1] >= b.cell[1]
                        && species(b.kind)
                            .is_some_and(|rule| at[1] - b.cell[1] < i32::from(rule.hit_height))
                }) {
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
    use crate::{life::PLUME, terrain::Terrain};
    #[test]
    fn guard_still_absorbs_a_melee_hit() {
        for (armor, hp, left) in [(0, 17, 0), (1, 18, 0), (80, 18, 77)] {
            let mut g = Game::new(Terrain::islands(7));
            g.bag.creative = false;
            g.life.armor = armor;
            g.player.pos = [8.5, 81., 8.5];
            for z in 7..=8 {
                assert!(g.modify([8, 80, z], 3));
            }
            assert!(g.wild([8, 81, 7], KEEL));
            for _ in 0..8 {
                g.dynamics();
                if g.life.hp < 20 {
                    break;
                }
            }
            assert_eq!((g.life.hp, g.life.armor), (hp, left));
        }
    }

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
    fn inspecting_a_den_distinguishes_obstacles_without_consuming_a_spawn() {
        let mut g = Game::new(Terrain::islands(7));
        let p = [-1, 80, 1];
        let q = above(p);
        let check = |g: &Game, state| {
            let snapshot = crate::save::encode(g, 1);
            let info = g.den_info(p).unwrap();
            assert_eq!(info.state, state);
            assert_eq!(info.power, g.power(p));
            assert!(snapshot == crate::save::encode(g, 1));
            info.light.unwrap()
        };
        assert!(g.den_info(p).is_none());
        assert!(g.modify(p, DEN));
        assert_eq!(check(&g, DenState::Bright), 15);
        assert!(g.modify(above(q), 3));
        assert_eq!(check(&g, DenState::Ready), 0);
        assert!(g.modify([0, 81, 1], crate::light::PEARL));
        assert!(check(&g, DenState::Bright) > DEN_LIGHT_LIMIT);
        assert!(g.modify([0, 81, 1], 0));
        assert!(g.modify(q, 3));
        check(&g, DenState::Blocked);
        assert!(g.modify(q, 0));
        g.player.base = [-5, 0];
        check(&g, DenState::Sleeping);
        g.player.base = [0, 0];
        g.visitors.push(q);
        check(&g, DenState::Occupied);
        g.visitors.clear();
        assert!(g.modify(below(p), crate::pulse::LEVER));
        assert!(g.interact(below(p)));
        g.dynamics();
        check(&g, DenState::Powered);
        assert_eq!(g.sim.bodies, 0);
        assert!(g.interact(below(p)));
        g.dynamics();
        g.dynamics();
        assert_eq!(g.sim.bodies, 1);
        let roof = [4, HEIGHT - 1, 2];
        assert!(g.modify(roof, DEN));
        assert_eq!(g.den_info(roof).unwrap().light, None);
        assert_eq!(g.den_info(roof).unwrap().state, DenState::Blocked);
    }

    #[test]
    fn den_inspection_agrees_at_the_light_and_population_limits() {
        let p = [15, 83, 0];
        let mut g = Game::new(Terrain::islands(7));
        assert!(g.modify(p, DEN));
        for (offset, light, state) in [
            (12_000, DEN_LIGHT_LIMIT + 1, DenState::Bright),
            (12_200, DEN_LIGHT_LIMIT, DenState::Ready),
        ] {
            g.sun_offset = offset;
            let info = g.den_info(p).unwrap();
            assert_eq!((info.light, info.state), (Some(light), state));
            g.den(p);
            assert_eq!(g.sim.bodies, usize::from(state == DenState::Ready));
        }
        assert_eq!(g.den_info(p).unwrap().state, DenState::Occupied);

        let mut g = Game::new(Terrain::islands(7));
        herd(&mut g, MAX_WILD as i32);
        assert!(g.modify(p, DEN));
        assert!(g.modify(above(above(p)), 3));
        assert_eq!(g.den_info(p).unwrap().state, DenState::Full);
        g.den(p);
        assert_eq!(g.sim.bodies, MAX_WILD);
        assert!(!g.sim.blocked);
    }

    #[test]
    fn natural_spawns_check_the_host_distance_and_local_sky() {
        let t = Terrain::islands(7);
        // Choose real ten-second draws. Keep the floor under the first
        // draw level with the player and check that exact cell only.
        for (tick, dx, dz, offset, expected_light, expected) in [
            (24_000, -1, -4, 30_000, 2, None),
            (39_000, 2, 4, 0, 15, None),
            (39_000, 2, 4, 9_000, 5, None),
            (39_000, 2, 4, 9_200, 4, Some(KEEL)),
        ] {
            let mut g = Game::new(t);
            g.ticks = tick;
            g.sun_offset = offset;
            let h = hash(t.seed, tick as i32, 0);
            assert_eq!(
                ((h & 31) as i32 - 16, ((h >> 5) & 31) as i32 - 16),
                (dx, dz)
            );
            let (x, z) = (8 + dx, 8 + dz);
            let y = t.column(x, z).crest() + 1;
            let cell = [x, y, z];
            g.player.pos = [8.5, y as f32, 8.5];
            if g.block(below(cell)) != 3 {
                assert!(g.modify(below(cell), 3));
            }
            assert_eq!(g.block(cell), 0);
            assert_eq!(g.den_light(cell), expected_light);
            g.wildlife();
            let kind = g
                .sim
                .active(g.player.base)
                .find(|b| b.cell == cell)
                .map(|b| b.kind);
            assert_eq!(kind, expected, "at {tick} plus {offset}");
        }
    }

    #[cfg(feature = "lava-light")]
    #[test]
    fn natural_night_spawn_uses_the_same_lava_threshold_as_a_den() {
        // First draw at tick 39000 is (+2,+4). Keep both kinds of floor
        // at the same height and just move the light across its cutoff.
        for (dx, level, spawn) in [(5, 5, false), (6, 3, true)] {
            for den in [false, true] {
                let mut g = Game::new(Terrain::islands(7));
                g.ticks = 39_000;
                g.sun_offset = 15_000;
                g.player.pos = [8.5, 81., 8.5];
                g.player.grounded = true;
                assert!(g.modify([8, 80, 8], 3));
                let p = [10, 80, 12];
                assert!(g.modify(p, if den { DEN } else { 3 }));
                assert!(g.modify([10 + dx, 81, 12], crate::fluid::LAVA));
                assert_eq!(g.den_light(above(p)), level);
                if den {
                    let info = g.den_info(p).unwrap();
                    assert_eq!(info.state == DenState::Ready, spawn);
                    g.den(p);
                } else {
                    g.wildlife();
                }
                let found = g
                    .sim
                    .active(g.player.base)
                    .any(|b| b.kind == KEEL && b.cell == above(p));
                assert_eq!(found, spawn);
            }
        }
    }

    #[test]
    fn raised_floor_keeps_nearby_ground_and_respects_host_distance() {
        let t = Terrain::islands(7);
        // First draw is (+2,+4) at 39000 and (-1,-4) at 24000.
        for (tick, dx, dz, height, floor, expected) in [
            (39_000, 2, 4, 1, false, Some(0)),
            (39_000, 2, 4, 3, false, Some(0)),
            (39_000, 2, 4, 4, false, None),
            (39_000, 2, 4, 3, true, Some(3)),
            (39_000, 2, 4, 16, true, Some(16)),
            (24_000, -1, -4, 16, true, None),
        ] {
            let mut g = Game::new(t);
            g.ticks = tick;
            g.sun_offset = (54_000 - tick) % crate::light::DAY;
            let [x, z] = (0..16)
                .map(|x| [x, 8])
                .find(|&[x, z]| {
                    let top = t.column(x + dx, z + dz).crest();
                    top >= t.column(x, z).crest() && top + height + 1 < HEIGHT
                })
                .unwrap();
            let (a, b) = (x + dx, z + dz);
            let ground = t.column(a, b).crest();
            let y = ground + height + 1;
            g.player.pos = [x as f32 + 0.5, y as f32, z as f32 + 0.5];
            g.player.grounded = true;
            assert!(g.modify([x, y - 1, z], 3));
            if g.block([a, ground, b]) != 3 {
                assert!(g.modify([a, ground, b], 3));
            }
            if floor {
                assert!(g.modify([a, y - 1, b], 3));
            }
            g.wildlife();
            let found = g
                .sim
                .active(g.player.base)
                .find(|v| v.kind == KEEL && v.cell[0] == a && v.cell[2] == b)
                .map(|v| v.cell[1] - ground - 1);
            assert_eq!(
                found, expected,
                "tick {tick}, height {height}, floor {floor}"
            );
        }
    }

    #[test]
    fn visitor_distance_includes_height_and_does_not_disable_dens() {
        // Tick 39000 first draws (+2, +4) across both negative boundaries.
        let q = [0, 81, 0];
        for (visitor, ok) in [
            ([-1, 81, -4], false),
            ([-1, 81, -5], true),
            ([0, 76, 0], false),
            ([0, 87, 0], true),
        ] {
            for den in [false, true] {
                let mut world = Game::new(Terrain::islands(7));
                world.ticks = 39_000;
                world.sun_offset = 15_000;
                world.player.base = [-1, -1];
                world.player.pos = [14.5, 81., 12.5];
                world.player.grounded = true;
                assert!(world.modify([-2, 80, -4], 3));
                assert!(world.modify(below(q), if den { DEN } else { 3 }));
                world.visitors.push([15, 81, 15]);
                world.visitors.push(visitor);
                if den {
                    world.den(below(q));
                } else {
                    world.wildlife();
                }
                let spawned = world
                    .sim
                    .active(world.player.base)
                    .any(|v| v.kind == KEEL && v.cell == q);
                assert_eq!(spawned, ok || den, "{visitor:?}, den={den}");
            }
        }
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
