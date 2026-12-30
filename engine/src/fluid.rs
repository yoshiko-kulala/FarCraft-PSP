//! Pressure is recomputed from live neighbors. Natural seas do not drive a flood.
use crate::{dynamics::*, edit::Cell, inventory::DIRECTIONS, play::Game};
pub const WATER: u8 = 5;
pub const LAVA: u8 = 17;
pub const STREAM: u8 = 62;
pub const MOLTEN: u8 = 63;
const LAVA_STRENGTH: u8 = 4;
pub fn liquid(m: u8) -> bool {
    matches!(m, WATER | LAVA | STREAM | MOLTEN)
}
pub fn hot(m: u8) -> bool {
    matches!(m, LAVA | MOLTEN)
}
pub fn strength(n: Node) -> u8 {
    match n.kind {
        WATER => 7,
        LAVA => LAVA_STRENGTH,
        STREAM | MOLTEN => n.level,
        _ => 0,
    }
}
impl Game {
    // Count only dynamic water sources along the four horizontal axes.
    // A vertical supply takes precedence. Untouched sea has no node.
    fn pressure(&self, p: Cell, lava: bool) -> (u8, u8, u8) {
        let mut sources = 0;
        let mut best = (0, 0);
        if let Some(n) = self.sim.node(above(p)) {
            if hot(n.kind) == lava && strength(n) > 0 {
                return (strength(n), n.face, 0);
            }
        }
        for (face, d) in DIRECTIONS.iter().enumerate() {
            let q = plus(p, *d);
            if let Some(n) = self.sim.node(q) {
                let feeds = hot(n.kind) == lava && strength(n) > best.0 + 1;
                let source = cfg!(feature = "renew-sources") && !lava && n.kind == WATER;
                if feeds || source {
                    let floor = self.block(below(q));
                    if floor != 0 && !liquid(floor) {
                        if source && floor != crate::motion::OPEN {
                            sources += 1;
                        }
                        if feeds {
                            best = (strength(n) - 1, (face as u8 + 2) % 4);
                        }
                    }
                }
            }
        }
        (best.0, best.1, sources)
    }
    // A sleeping source can fall down several ledges, spending one unit of
    // pressure for each horizontal step and none for a fall. Inspect at most
    // four chunks. A distant or weak source needs no terrain queries.
    pub(crate) fn incoming_lava(&self, p: Cell) -> bool {
        if !valid(p) || self.block(p) != 0 {
            return false;
        }
        let reach = i32::from(LAVA_STRENGTH) - 1;
        let [left, top] = chunk(plus(p, [-reach, 0, -reach]));
        let [right, bottom] = chunk(plus(p, [reach, 0, reach]));
        for x in left..=right {
            for z in top..=bottom {
                if let Some(r) = self.sim.regions.get(&[x, z]) {
                    for (&q, n) in &r.nodes {
                        if q[1] >= p[1]
                            && hot(n.kind)
                            && strength(*n) > 0
                            && self.lava_path(q, p, i32::from(strength(*n).min(LAVA_STRENGTH)) - 1)
                        {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    fn lava_path(&self, mut q: Cell, target: Cell, steps: i32) -> bool {
        let distance = |a: Cell| (a[0] - target[0]).abs() + (a[2] - target[2]).abs();
        if q == target {
            return true;
        }
        if distance(q) > steps {
            return false;
        }
        // Resolve a whole vertical run without recursion. Pressure can
        // also increase in an existing molten stream when its source wakes.
        let column = self.terrain.column(q[0], q[2]);
        loop {
            if q == target {
                return true;
            }
            let under = below(q);
            let m = self
                .edits
                .get(under)
                .unwrap_or_else(|| column.block(under[1]));
            if matches!(m, 0 | MOLTEN) {
                if under[1] < target[1] {
                    return false;
                }
                q = under;
            } else if liquid(m) {
                return false;
            } else {
                break;
            }
        }
        // After a fall the flow can double back underneath an overhang.
        // Include detours as long as the remaining pressure allows them.
        if steps > 0 {
            for d in DIRECTIONS {
                let next = plus(q, d);
                if valid(next)
                    && distance(next) < steps
                    && matches!(self.block(next), 0 | MOLTEN)
                    && self.lava_path(next, target, steps - 1)
                {
                    return true;
                }
            }
        }
        false
    }
    fn flow_to(&mut self, p: Cell, q: Cell, lava: bool) {
        if !valid(q) || self.block(q) != 0 {
            return;
        }
        let (level, face, _) = self.pressure(q, lava);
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
                if self.player.overlaps(rock) || self.other_at(rock) || !self.replace(rock, 12, 0) {
                    self.sim.schedule(p, 1);
                }
                return;
            }
        }
        let mut level = strength(n);
        if matches!(n.kind, STREAM | MOLTEN) {
            let (new, face, sources) = self.pressure(p, lava);
            // Promote an existing supported stream on its scheduled
            // update, never the air cell during a neighbour's flood.
            // Replacing the node also notifies adjacent resting streams.
            if cfg!(feature = "renew-sources") && n.kind == STREAM && sources >= 2 && new == 6 {
                let floor = self.block(below(p));
                if !matches!(floor, 0 | crate::motion::OPEN) && !liquid(floor) {
                    if !self.replace(p, WATER, 0) {
                        self.sim.blocked = true;
                    }
                    return;
                }
            }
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
        downstream(&self.sim, p, self.sim.node(p)?, |cell| self.block(cell))
    }
}

// Loose items, creatures and swimmers agree on the outlet, including
// waterfalls and blocked channels. Swimmers use a velocity in m/s.
fn downstream(sim: &Sim, p: Cell, n: Node, block: impl Fn(Cell) -> u8) -> Option<Cell> {
    if n.kind != STREAM {
        return None;
    }
    let floor = block(below(p));
    if floor == 0 || liquid(floor) {
        return Some(below(p));
    }
    // The saved face describes inflow. Prefer straight flow, including
    // an open end leading to a dry chute. Never push back up a gradient.
    let forward = plus(p, DIRECTIONS[n.face as usize]);
    match block(forward) {
        0 => return Some(forward),
        STREAM if sim.node(forward).is_some_and(|next| next.level < n.level) => {
            return Some(forward)
        }
        _ => {}
    }
    if n.level <= 1 {
        return None;
    }
    // A side channel must already take its supply from this cell.
    // Two equally valid turns cancel. Include a U-turn below a fall.
    let mut outlet = None;
    for (face, d) in DIRECTIONS.into_iter().enumerate() {
        if face as u8 == n.face {
            continue;
        }
        let q = plus(p, d);
        if sim.node(q).is_some_and(|next| {
            next.kind == STREAM && next.level == n.level - 1 && next.face == face as u8
        }) {
            if outlet.is_some() {
                return None;
            }
            outlet = Some(q);
        }
    }
    outlet
}

impl Sim {
    pub(crate) fn water_push(&self, p: Cell, w: &impl crate::simulation::Blocks) -> [f32; 3] {
        let Some(n) = self.node(p) else {
            return [0.; 3];
        };
        let Some(q) = downstream(self, p, n, |[x, y, z]| w.block(x, y, z)) else {
            return [0.; 3];
        };
        let speed = 0.85 + 0.15 * strength(n) as f32;
        core::array::from_fn(|i| (q[i] - p[i]) as f32 * speed)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{save, terrain::Terrain};
    #[test]
    fn bends_reject_stale_pressure_confluences_and_ambiguous_forks() {
        let mut g = Game::new(Terrain::islands(7));
        let p = [-1, 81, -1];
        let east = [0, 81, -1];
        let south = [-1, 81, 0];
        let north = [-1, 81, -2];
        assert!(g.modify(below(p), 3));
        for (q, face, level) in [(p, 1, 5), (east, 3, 5), (south, 2, 4), (north, 0, 4)] {
            assert!(g.replace(q, STREAM, face));
            g.sim.change(q, |n| n.level = level);
        }
        assert_eq!(g.current(p), None);
        assert_eq!(g.current(east), Some(below(east)));
        assert!(g.modify(below(east), 3));
        assert_eq!(g.current(east), None);
        assert!(g.modify(north, 0));
        assert_eq!(g.current(p), Some(south));
        g.sim.change(south, |n| n.face = 3);
        assert_eq!(g.current(p), None);
        g.sim.change(south, |n| {
            n.face = 2;
            n.level = 3;
        });
        assert_eq!(g.current(p), None);
        g.sim.change(south, |n| n.level = 4);
        g.sim.change(east, |n| {
            n.face = 1;
            n.level = 4;
        });
        assert_eq!(g.current(p), Some(east));
        assert!(g.modify(east, 0));
        assert_eq!(g.current(p), Some(east));
        assert!(g.modify(east, 3));
        for id in [WATER, LAVA, MOLTEN, 0] {
            assert!(g.modify(south, id));
            assert_eq!(g.current(p), None);
        }
    }

    #[test]
    fn sleeping_flow_needs_enough_pressure_to_reach_the_camp() {
        let mut g = Game::new(Terrain::islands(7));
        for x in -1..=1 {
            assert!(g.modify([x, 80, -1], 3));
        }
        let source = [1, 81, -1];
        let feet = [-1, 81, -1];
        assert!(g.replace(source, MOLTEN, 0));
        g.sim.change(source, |n| n.level = 2);
        assert!(!g.incoming_lava(feet));
        g.sim.change(source, |n| n.level = 3);
        assert!(g.incoming_lava(feet));
        assert!(g.modify([0, 80, -1], WATER));
        assert!(!g.incoming_lava(feet));
        assert!(g.modify([0, 80, -1], 3));
        assert!(g.modify([0, 81, -1], WATER));
        assert!(!g.incoming_lava(feet));
    }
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
    fn trough(id: u8) -> Game {
        let mut g = Game::new(Terrain::islands(7));
        for x in -3..=1 {
            for z in -2..=0 {
                assert!(g.replace([x, 80, z], 3, 0));
                if z != -1 || x == -3 || x == 1 {
                    assert!(g.replace([x, 81, z], 3, 0));
                }
            }
        }
        for x in [-2, 0] {
            assert!(g.replace([x, 81, -1], id, 0));
        }
        g
    }

    #[test]
    fn two_sources_settle_after_the_next_tick_even_across_save_and_chunk_edges() {
        let mut g = trough(WATER);
        let p = [-1, 81, -1];
        g.dynamics();
        assert_eq!(g.block(p), STREAM);
        let bytes = save::encode(&g, 1);
        let mut restored = Game::new(g.terrain);
        save::decode(&bytes).unwrap().restore(&mut restored);
        for _ in 0..8 {
            g.dynamics();
            restored.dynamics();
            assert_eq!(save::encode(&g, 2), save::encode(&restored, 2));
        }
        let target = if cfg!(feature = "renew-sources") {
            WATER
        } else {
            STREAM
        };
        assert_eq!(g.block(p), target);
        assert_eq!(g.sim.nodes, 3);
        assert!(g
            .sim
            .regions
            .values()
            .flat_map(|r| r.nodes.values())
            .all(|n| n.order == 0));
        for _ in 0..32 {
            assert!(g.replace(p, 0, 0));
            for _ in 0..6 {
                g.dynamics();
            }
            assert_eq!(g.block(p), target);
            assert_eq!(g.sim.nodes, 3);
            assert!(!g.sim.blocked && g.sim.deferred == 0);
        }
    }

    #[test]
    fn diagonal_feeders_do_not_turn_a_floodplain_into_a_source_field() {
        let mut g = Game::new(Terrain::islands(7));
        for x in -8..=7 {
            for z in -8..=7 {
                assert!(g.replace([x, 80, z], 3, 0));
            }
        }
        for p in [[-1, 81, -1], [0, 81, 0]] {
            assert!(g.replace(p, WATER, 0));
        }
        for _ in 0..96 {
            g.dynamics();
        }
        let mut sources = 0;
        for region in g.sim.regions.values() {
            for (&[x, _, z], n) in &region.nodes {
                assert_eq!(n.order, 0);
                if n.kind == WATER {
                    assert!((-1..=0).contains(&x) && (-1..=0).contains(&z));
                    sources += 1;
                }
            }
        }
        assert_eq!(
            sources,
            if cfg!(feature = "renew-sources") {
                4
            } else {
                2
            }
        );
        let seq = g.sim.sequence;
        for _ in 0..96 {
            g.dynamics();
        }
        assert_eq!(seq, g.sim.sequence);
        assert!(!g.sim.blocked && g.sim.nodes <= 112);
    }

    #[test]
    fn missing_feeder_before_the_next_update_cancels_renewal() {
        let mut g = trough(WATER);
        g.dynamics();
        let p = [-1, 81, -1];
        assert_eq!(g.block(p), STREAM);
        assert!(g.replace([0, 81, -1], 3, 0));
        for _ in 0..6 {
            g.dynamics();
        }
        assert_eq!(g.block(p), STREAM);
        assert_eq!(g.sim.node(p).unwrap().level, 6);
        assert!(g.replace([-2, 81, -1], 3, 0));
        for _ in 0..6 {
            g.dynamics();
        }
        assert_eq!(g.block(p), 0);
        assert_eq!(g.sim.nodes, 0);
    }

    #[test]
    fn a_fall_or_lava_cannot_become_a_source() {
        let p = [-1, 81, -1];
        for mode in ["lava", "drop", "above", "edge", "one"] {
            let mut g = trough(if mode == "lava" { LAVA } else { WATER });
            match mode {
                "drop" => {
                    assert!(g.replace(below(p), 0, 0));
                    assert!(g.replace([-1, 79, -1], 3, 0));
                }
                "above" => {
                    for d in DIRECTIONS {
                        assert!(g.replace(plus(above(p), d), 3, 0));
                    }
                    assert!(g.replace(above(p), WATER, 0));
                }
                "edge" => {
                    assert!(g.replace([0, 80, -1], 0, 0));
                    assert!(g.replace([0, 79, -1], 3, 0));
                }
                "one" => assert!(g.replace([0, 81, -1], 3, 0)),
                _ => {}
            }
            for _ in 0..12 {
                g.dynamics();
            }
            assert_eq!(
                g.block(p),
                if mode == "lava" { MOLTEN } else { STREAM },
                "{mode}"
            );
            if mode == "edge" {
                assert!(g.replace([0, 80, -1], 3, 0));
                for _ in 0..4 {
                    g.dynamics();
                }
                assert_eq!(
                    g.block(p),
                    if cfg!(feature = "renew-sources") {
                        WATER
                    } else {
                        STREAM
                    }
                );
            }
        }
    }

    #[test]
    fn a_hole_in_the_sea_needs_two_registered_feeders() {
        let mut g = Game::new(Terrain::islands(7));
        let p = [35, 22, -18];
        let left = [34, 22, -18];
        let right = [36, 22, -18];
        g.player.base = [2, -2];
        for q in [left, p, right] {
            assert_eq!(g.block(q), WATER);
            assert!(g.sim.node(q).is_none());
            if g.block(below(q)) != 3 {
                assert!(g.replace(below(q), 3, 0));
            }
        }
        assert!(g.replace(p, 0, 0));
        for _ in 0..8 {
            g.dynamics();
        }
        assert_eq!(g.block(p), 0);
        for (i, q) in [left, right].into_iter().enumerate() {
            assert!(g.replace(q, 0, 0));
            assert!(g.replace(q, WATER, 0));
            assert_eq!(g.edits.get(q), None);
            for _ in 0..8 {
                g.dynamics();
            }
            let active = i == 1 && cfg!(feature = "renew-sources");
            assert_eq!(g.block(p), if active { WATER } else { STREAM });
            assert_eq!(g.sim.node(p).unwrap().kind, g.block(p));
            let bytes = save::encode(&g, 2);
            save::decode(&bytes).unwrap().restore(&mut g);
            assert_eq!(save::encode(&g, 2), bytes);
        }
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
