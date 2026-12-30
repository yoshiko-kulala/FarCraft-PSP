//! A single R press exchanges one container and one source. The player
//! and the host use the same prediction for the outline and the action.
use super::Placement;
use crate::{
    edit::Hit,
    fluid::{liquid, LAVA, WATER},
    inventory::{BUCKET, LAVA_BUCKET, MAX_STACK, WATER_BUCKET},
    play::Game,
};

impl Game {
    /// The caller reads the current material once for both mining and HUD.
    /// A source placed back at sea level has a node even without an edit.
    pub fn requires_pail(&self, cell: crate::edit::Cell, material: u8) -> bool {
        cfg!(feature = "sea-pail")
            && !self.bag.creative
            && material == WATER
            && (cfg!(feature = "water-pail")
                || (self.sim.node(cell).is_none() && self.edits.get(cell).is_none()))
    }

    // Restrict the recovery path to common, inert building blocks. Do not
    // displace a stream, a lava source or the cell beyond a changed target.
    pub(crate) fn can_plug_water(&self, item: u8) -> bool {
        cfg!(feature = "water-pail") && !self.bag.creative && matches!(item, 1..=3 | 12)
    }

    // A bucket may draw from an open sea surface without creating a hole.
    // Never treat placed water (even at the original sea height) as an
    // infinite reservoir or schedule a flood across the unloaded ocean.
    #[cfg(feature = "sea-refill")]
    pub(super) fn replenished_sea(&self, p: crate::edit::Cell) -> bool {
        use crate::{
            dynamics::{above, below, plus},
            inventory::DIRECTIONS,
        };
        let natural =
            |q| self.sim.node(q).is_none() && self.edits.get(q).is_none() && self.block(q) == WATER;
        if !natural(p) || self.block(above(p)) != 0 {
            return false;
        }
        let floor = self.block(below(p));
        if matches!(floor, 0 | crate::motion::OPEN) || (liquid(floor) && !natural(below(p))) {
            return false;
        }
        let mut feeds = 0;
        for direction in DIRECTIONS {
            let q = plus(p, direction);
            if crate::fluid::hot(self.block(q)) {
                return false;
            }
            if natural(q) {
                feeds += 1;
            }
        }
        feeds >= 2
    }
    pub(super) fn bucket_action(&self, hit: Hit, id: u8) -> Placement {
        let target = self.block(hit.cell);
        let (cell, material, output) = if id == BUCKET {
            let output = match target {
                WATER => WATER_BUCKET,
                LAVA => LAVA_BUCKET,
                _ => return Placement::NeedSource,
            };
            if self.occupied(hit.cell) || !crate::dynamics::valid(hit.cell) {
                return Placement::Blocked;
            }
            if self.edits.0.len() >= crate::edit::MAX_EDITS && self.edits.get(hit.cell).is_none() {
                return Placement::Capacity;
            }
            (hit.cell, 0, output)
        } else {
            if liquid(target) {
                return Placement::BucketFull;
            }
            if target == 0 {
                return Placement::Blocked;
            }
            let material = if id == WATER_BUCKET { WATER } else { LAVA };
            match self.block_placement(hit.adjacent, material, 0) {
                Placement::Block(cell) => (cell, material, BUCKET),
                reason => return reason,
            }
        };
        if !self.bag.creative && self.bag.count(output) >= MAX_STACK {
            return Placement::PackFull;
        }
        Placement::Bucket {
            cell,
            material,
            output,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        dynamics::{above, below, MAX_NODES},
        fluid::{MOLTEN, STREAM},
        input::{Input, CROSS, R, SELECT, START, UP},
        inventory::{pack_cursor, pack_item, MAX_STACK, PACK_LEN},
        life::ALLOY,
        play::BuildView,
        save,
        simulation::Player,
        terrain::Terrain,
    };
    const SOURCE: [i32; 3] = [13, 81, 8];
    fn pool(source: u8) -> Game {
        let mut g = Game::new(Terrain::islands(7));
        g.bag.creative = false;
        g.building = true;
        for p in [
            below(SOURCE),
            [12, 81, 8],
            [14, 81, 8],
            [13, 81, 7],
            [13, 81, 9],
        ] {
            assert!(g.modify(p, 3));
        }
        assert!(g.modify(SOURCE, source));
        g.player = Player::on_ground([0, 0], [13.5, 82., 9.5]);
        g.player.pitch = -1.14;
        g
    }
    fn pad(keys: u16) -> Input {
        Input {
            keys,
            ..Input::default()
        }
    }
    fn press(g: &mut Game, key: u16) {
        g.tick(pad(key));
        g.tick(pad(0));
    }
    fn hit(cell: [i32; 3]) -> Hit {
        Hit {
            cell,
            adjacent: above(cell),
        }
    }
    #[test]
    fn menu_skips_world_states_and_one_press_exchanges_one_bucket() {
        for i in 0..PACK_LEN {
            let id = pack_item(i);
            assert_eq!(pack_cursor(id), i);
            assert!(!matches!(id, 0 | 60..=63));
        }
        for (source, filled) in [(WATER, WATER_BUCKET), (LAVA, LAVA_BUCKET)] {
            let mut g = pool(source);
            g.bag.bar[g.material] = 1;
            assert!(g.bag.add(ALLOY, 2));
            press(&mut g, SELECT);
            press(&mut g, UP);
            assert_eq!(g.cursor, pack_cursor(BUCKET));
            press(&mut g, START);
            assert_eq!(g.bag.count(ALLOY), 2);
            assert!(g.bag.add(ALLOY, 1));
            press(&mut g, START);
            press(&mut g, CROSS);
            assert_eq!(g.bag.count(ALLOY), 0);
            assert_eq!(g.bag.bar[g.material], BUCKET);
            assert_eq!(g.hit.unwrap().cell, SOURCE);
            for (n, result, id) in [(1, 0, filled), (2, source, BUCKET)] {
                for _ in 0..55 {
                    g.tick(pad(R));
                    assert_eq!(g.edit_count, 1);
                    assert_eq!(g.block(SOURCE), result);
                    assert_eq!(g.bag.bar[g.material], id);
                    assert_eq!(g.bag.count(id), 1);
                    assert_eq!(g.bag.count(source), 0);
                    assert_eq!(g.bag.count(BUCKET) + g.bag.count(filled), 1);
                }
                g.tick(pad(0));
                let bytes = save::encode(&g, n);
                save::decode(&bytes).unwrap().restore(&mut g);
                // The edit count belongs to the session, not the save.
                assert_eq!(g.edit_count, 0);
                assert_eq!(save::encode(&g, n), bytes);
                press(&mut g, START);
                press(&mut g, SELECT);
                assert_eq!(pack_item(g.cursor), id);
                press(&mut g, CROSS);
            }
        }
    }
    #[test]
    fn no_exchange_on_flow_full_stack_occupied_cell_or_world_limit() {
        for (source, filled) in [(WATER, WATER_BUCKET), (LAVA, LAVA_BUCKET)] {
            let mut g = pool(source);
            assert!(g.bag.add(BUCKET, 1) && g.bag.add(filled, MAX_STACK));
            let collect = hit(SOURCE);
            let pour = hit(below(SOURCE));
            for (target, id, reason) in [
                (collect, BUCKET, Placement::PackFull),
                (collect, filled, Placement::BucketFull),
                (pour, filled, Placement::Blocked),
            ] {
                let before = save::encode(&g, 1);
                assert_eq!(g.placement(target, id), reason);
                assert!(!g.build_action(target, id));
                assert_eq!(save::encode(&g, 1), before);
            }
            assert!(g.bag.take(filled, MAX_STACK));
            assert!(g.drop_stack(SOURCE, 3, 1));
            assert!(!g.build_action(collect, BUCKET));
            assert_eq!(g.block(SOURCE), source);
            let mut g = pool(source);
            assert!(g.bag.add(BUCKET, MAX_STACK));
            assert!(g.build_action(collect, BUCKET));
            assert!(g.bag.add(BUCKET, 1));
            assert_eq!(g.placement(pour, filled), Placement::PackFull);
            assert!(!g.build_action(pour, filled));
            assert!(g.bag.take(BUCKET, 1));
            g.sim.nodes = MAX_NODES;
            assert_eq!(g.placement(pour, filled), Placement::Capacity);
            assert!(!g.build_action(pour, filled));
            assert_eq!(g.block(SOURCE), 0);
            assert_eq!(g.bag.count(filled), 1);
            assert_eq!(g.bag.count(BUCKET), MAX_STACK - 1);
        }
        for kind in [STREAM, MOLTEN, 3] {
            let mut g = pool(kind);
            assert!(g.bag.add(BUCKET, 1));
            assert_eq!(g.placement(hit(SOURCE), BUCKET), Placement::NeedSource);
            assert!(!g.build_action(hit(SOURCE), BUCKET));
            assert_eq!(g.block(SOURCE), kind);
            assert_eq!(g.bag.count(BUCKET), 1);
        }
    }
    #[cfg(feature = "water-pail")]
    #[test]
    fn plug_a_source_only_on_a_fresh_press_and_recover_the_earth() {
        let mut g = pool(WATER);
        g.bag.bar[g.material] = 2;
        assert_eq!(g.placement(hit(SOURCE), 2), Placement::Empty);
        assert!(g.bag.add(2, 3));
        g.tick(pad(0));
        assert_eq!(g.placement(g.hit.unwrap(), 2), Placement::Block(SOURCE));
        for _ in 0..60 {
            g.tick(pad(R));
        }
        assert_eq!(g.block(SOURCE), 2);
        assert_eq!(g.block(above(SOURCE)), 0);
        assert_eq!(g.sim.node(SOURCE), None);
        assert_eq!(g.edit_count, 1);
        assert_eq!(g.bag.count(2), 2);
        let bytes = save::encode(&g, 1);
        save::decode(&bytes).unwrap().restore(&mut g);
        press(&mut g, START);
        for _ in 0..12 {
            g.tick(pad(crate::input::L));
        }
        assert_eq!(g.block(SOURCE), 0);
        assert_eq!(g.bag.count(2), 3);
        for id in [WATER, BUCKET, WATER_BUCKET] {
            assert_eq!(g.bag.count(id), 0);
        }
    }

    #[cfg(feature = "water-pail")]
    #[test]
    fn plugging_a_source_cannot_bury_a_player_or_drop_or_follow_a_stale_target() {
        for occupant in 0..3 {
            let mut g = pool(WATER);
            assert!(g.bag.add(3, 1));
            match occupant {
                0 => g.player.pos = [13.5, 81., 8.5],
                1 => g.visitors.push(SOURCE),
                _ => assert!(g.drop_stack(SOURCE, 1, 1)),
            }
            assert_eq!(g.placement(hit(SOURCE), 3), Placement::Blocked);
            assert!(!g.build_action(hit(SOURCE), 3));
            assert_eq!(g.block(SOURCE), WATER);
            assert_eq!(g.bag.count(3), 1);
        }
        let mut g = pool(WATER);
        g.bag.bar[g.material] = 12;
        assert!(g.bag.add(12, 1));
        g.tick(pad(0));
        let view = BuildView::at(&g, g.hit);
        assert!(g.modify(SOURCE, LAVA));
        g.tick_with_view(pad(R), view);
        for _ in 0..30 {
            g.tick(pad(R));
        }
        assert_eq!(g.block(SOURCE), LAVA);
        assert_eq!(g.block(above(SOURCE)), 0);
        assert_eq!(g.bag.count(12), 1);
    }

    #[test]
    fn a_changed_source_requires_a_fresh_press() {
        let mut g = pool(WATER);
        assert!(g.bag.add(BUCKET, 1));
        g.bag.bar[g.material] = BUCKET;
        g.tick(pad(0));
        let view = BuildView::at(&g, g.hit);
        assert!(g.modify(SOURCE, LAVA));
        g.tick_with_view(pad(R), view);
        for _ in 0..25 {
            g.tick(pad(R));
        }
        assert_eq!(g.block(SOURCE), LAVA);
        assert_eq!(g.bag.count(BUCKET), 1);
        g.tick(pad(0));
        press(&mut g, R);
        assert_eq!(g.bag.count(LAVA_BUCKET), 1);
    }
    #[test]
    fn drawing_from_open_sea_only_refills_the_bucket_in_the_trial() {
        let p = [24, 22, 8];
        let mut g = Game::new(Terrain::islands(8111));
        g.bag.creative = false;
        assert!(g.bag.add(BUCKET, 1));
        let edits = g.edits.clone();
        let nodes = g.sim.nodes;
        assert_eq!(g.block(p), WATER);
        assert!(g.build_action(hit(p), BUCKET));
        assert!(!g.build_action(hit(p), BUCKET));
        assert_eq!((g.bag.count(BUCKET), g.bag.count(WATER_BUCKET)), (0, 1));
        if cfg!(feature = "sea-refill") {
            assert_eq!(g.block(p), WATER);
            assert_eq!(g.edits, edits);
            assert_eq!(g.sim.nodes, nodes);
        } else {
            assert_eq!(g.block(p), 0);
        }
        let bytes = save::encode(&g, 1);
        save::decode(&bytes).unwrap().restore(&mut g);
        assert_eq!(g.bag.count(WATER_BUCKET), 1);
        assert_eq!(save::encode(&g, 1), bytes);
    }

    #[cfg(feature = "sea-refill")]
    #[test]
    fn open_sea_checks_support_cover_and_only_natural_feeds() {
        use crate::{dynamics::plus, inventory::DIRECTIONS};
        let p = [24, 22, 8];
        let mut g = Game::new(Terrain::islands(8111));
        let mut adjacent = DIRECTIONS.map(|d| plus(p, d));
        adjacent.sort_by_key(|&q| g.block(q) != WATER);
        assert!(g.replenished_sea(p));
        assert!(g.modify(above(p), 3));
        assert!(!g.replenished_sea(p));
        assert!(g.modify(above(p), 0));
        assert!(g.modify(below(p), 0));
        assert!(!g.replenished_sea(p));
        assert!(g.modify(below(p), 3));
        for &q in &adjacent[2..] {
            if g.block(q) != 3 {
                assert!(g.modify(q, 3));
            }
        }
        assert!(g.replenished_sea(p));
        assert!(g.modify(adjacent[2], LAVA));
        assert!(!g.replenished_sea(p));
        assert!(g.modify(adjacent[2], 3));
        assert!(g.modify(adjacent[0], 0));
        assert!(!g.replenished_sea(p));
        assert!(g.modify(adjacent[0], WATER));
        // Restoring the original terrain material clears the edit but
        // installs a dynamic source. It must not count as unmodified sea.
        assert_eq!(g.edits.get(adjacent[0]), None);
        assert!(!g.replenished_sea(p));
        g.bag.creative = false;
        assert!(g.bag.add(BUCKET, 1));
        assert!(g.build_action(hit(p), BUCKET));
        assert_eq!(g.block(p), 0);
    }

    #[cfg(feature = "sea-pail")]
    #[test]
    fn existing_water_items_survive_both_survival_pail_trials() {
        let p = [24, 22, 8];
        let mut g = Game::new(Terrain::islands(8111));
        g.bag.creative = false;
        g.life.wear = 7;
        assert!(g.bag.add(WATER, 2));
        assert!(g.bag.add(BUCKET, 1));
        assert!(g.requires_pail(p, g.block(p)));
        // A covered cell cannot refill, but is still part of the natural sea.
        assert!(g.modify(above(p), 3));
        assert!(!g.replenished_sea(p));
        let before = save::encode(&g, 1);
        assert!(!g.build_action(hit(p), 0));
        assert_eq!(g.life.wear, 7);
        assert!(save::encode(&g, 1) == before);
        assert!(g.build_action(hit(p), BUCKET));
        assert_eq!(g.block(p), 0);
        assert!(g.build_action(hit(below(p)), WATER_BUCKET));
        assert_eq!(g.edits.get(p), None);
        let bytes = save::encode(&g, 2);
        save::decode(&bytes).unwrap().restore(&mut g);
        if cfg!(feature = "water-pail") {
            assert!(g.requires_pail(p, g.block(p)));
            assert!(!g.build_action(hit(p), 0));
            assert!(g.build_action(hit(p), BUCKET));
            assert_eq!(g.bag.count(WATER_BUCKET), 1);
            assert_eq!(g.bag.count(WATER), 2);
            assert_eq!(g.life.wear, 7);
        } else {
            assert!(!g.requires_pail(p, g.block(p)));
            assert!(g.build_action(hit(p), 0));
            assert_eq!(g.bag.count(WATER), 3);
            assert_eq!(g.bag.count(BUCKET), 1);
            assert_eq!(g.life.wear, 6);
        }
        assert_eq!(g.block(p), 0);
        let mut creative = Game::new(Terrain::islands(8111));
        creative.bag.creative = true;
        assert!(!creative.requires_pail(p, creative.block(p)));
        assert!(creative.build_action(hit(p), 0));
        assert_eq!(creative.block(p), 0);
    }

    #[cfg(feature = "sea-refill")]
    #[test]
    fn carry_refilled_water_to_a_walled_basin_and_mine_it_after_loading() {
        let mut g = Game::new(Terrain::islands(8111));
        g.bag.creative = false;
        g.building = true;
        let sea = [24, 22, 8];
        let basin = [22, 31, 8];
        for cell in [
            [22, 23, 8],
            below(basin),
            [21, 31, 8],
            [23, 31, 8],
            [22, 31, 7],
            [22, 31, 9],
        ] {
            assert!(g.modify(cell, 3) || g.block(cell) == 3);
        }
        assert!(g.bag.add(BUCKET, 1));
        g.bag.bar[g.material] = BUCKET;
        for n in 1..=2 {
            // Move between the two fixtures directly. Use normal button
            // inputs for collection, pouring and the entire mining action.
            g.player = Player::on_ground([1, 0], [6.5, 24., 8.5]);
            g.player.yaw = core::f32::consts::FRAC_PI_2;
            g.player.pitch = -0.91;
            g.tick(pad(0));
            assert_eq!(g.hit.unwrap().cell, sea);
            press(&mut g, R);
            assert_eq!(g.block(sea), WATER);
            assert_eq!(g.bag.count(WATER_BUCKET), 1);
            g.player = Player::on_ground([1, 0], [6.5, 32., 9.5]);
            g.player.pitch = -1.14;
            g.tick(pad(0));
            assert_eq!(g.hit.unwrap().adjacent, basin);
            press(&mut g, R);
            assert_eq!(g.sim.node(basin).unwrap().kind, WATER);
            assert_eq!(g.bag.count(BUCKET), 1);
            let bytes = save::encode(&g, n);
            save::decode(&bytes).unwrap().restore(&mut g);
            press(&mut g, START);
            assert_eq!(g.hit.unwrap().cell, basin);
            for _ in 0..24 {
                g.tick(pad(crate::input::L));
            }
            if cfg!(feature = "water-pail") {
                assert!(g.mining.is_none());
                assert_eq!(g.block(basin), WATER);
                assert_eq!(g.bag.count(WATER), 0);
                g.tick(pad(0));
                press(&mut g, R);
                assert_eq!(g.block(basin), 0);
                assert_eq!(g.bag.count(WATER_BUCKET), 1);
                assert_eq!(g.bag.count(BUCKET), 0);
                return;
            }
            assert_eq!(g.block(basin), 0);
            assert_eq!(g.bag.count(WATER), n as u16);
            assert_eq!(g.bag.count(WATER_BUCKET), 0);
            assert_eq!(g.bag.count(BUCKET), 1);
        }
    }

    #[test]
    fn returning_seawater_creates_an_active_source_without_a_redundant_edit() {
        let p = [35, 22, -18];
        let mut g = Game::new(Terrain::islands(7));
        g.bag.creative = false;
        assert_eq!(g.block(p), WATER);
        assert!(g.sim.node(p).is_none());
        assert!(g.modify(below(p), 3) || g.block(below(p)) == 3);
        // Isolate this cell so both modes exercise a real removal.
        for d in &crate::inventory::DIRECTIONS[..3] {
            let q = crate::dynamics::plus(p, *d);
            if g.block(q) == WATER {
                assert!(g.modify(q, 3));
            }
        }
        assert!(g.bag.add(BUCKET, 1));
        assert!(g.build_action(hit(p), BUCKET));
        assert_eq!(g.block(p), 0);
        assert!(g.build_action(hit(below(p)), WATER_BUCKET));
        assert_eq!(g.edits.get(p), None);
        assert_eq!(g.sim.node(p).unwrap().kind, WATER);
        assert_eq!(g.bag.count(BUCKET), 1);
        assert!(save::decode(&save::encode(&g, 1)).is_ok());
    }
}
