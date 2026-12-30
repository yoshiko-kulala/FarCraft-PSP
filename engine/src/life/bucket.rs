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
            match self.block_placement(hit.adjacent, material) {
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
    fn returning_seawater_creates_an_active_source_without_a_redundant_edit() {
        let p = [35, 22, -18];
        let mut g = Game::new(Terrain::islands(7));
        g.bag.creative = false;
        assert_eq!(g.block(p), WATER);
        assert!(g.sim.node(p).is_none());
        assert!(g.modify(below(p), 3) || g.block(below(p)) == 3);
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
