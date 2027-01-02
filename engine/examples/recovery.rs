//! Controller fixtures for recovery above, below and at a full stack.
//! Only the starting snapshot is prepared. Each later save is compared
//! with a fresh replay, including the chest, pending updates and lost items.
use farcraft::{
    depot::CHEST,
    input::*,
    inventory::{MAX_STACK, WATER_BUCKET},
    play::Game,
    save,
    terrain::{Terrain, LIMIT},
};

const FLOOR: [i32; 3] = [8, 80, 8];
const BASALT: u8 = 12;

fn prepare(case: &str) -> Vec<u8> {
    let mut g = Game::new(Terrain::islands(7));
    g.player.pos = [8.5, 81., 8.5];
    g.player.pitch = -1.5;
    g.player.grounded = true;
    g.building = case != "above";
    g.bag.creative = false;
    g.life.deaths = 1;
    g.life.grave = match case {
        "above" => [8, 83, 8],
        "below" => [8, 79, 8],
        "edge" => [-LIMIT, 95, -LIMIT],
        "empty" => [0; 3],
        // No stock was dropped. Early saves still recorded the death site.
        "legacy" => [9, 79, 8],
        "full" | "water" | "split" => [8, 81, 8],
        _ => panic!("unknown recovery case"),
    };
    let item = if case == "water" {
        WATER_BUCKET
    } else {
        BASALT
    };
    g.bag.bar[0] = item;
    let floor = match case {
        "full" | "water" | "split" => {
            let (bag, lost) = match case {
                "water" => (MAX_STACK, MAX_STACK),
                "split" => (MAX_STACK, 12),
                _ => (995, 14),
            };
            assert!(g.bag.add(item, bag));
            g.life.lost[item as usize] = lost;
            CHEST
        }
        "below" => {
            assert!(g.modify([8, 78, 8], 3));
            2
        }
        _ => 3,
    };
    if matches!(case, "above" | "below" | "edge") {
        g.life.lost[item as usize] = 3;
    }
    assert!(g.modify(FLOOR, floor));
    let data = save::encode(&g, 1);
    assert_eq!(data[4], if case == "water" { 3 } else { 2 });
    data
}

fn key(g: &mut Game, keys: u16) {
    g.tick(Input {
        keys,
        ..Input::default()
    });
}

fn leg(before: &[u8], case: &str, duration: u32) -> Vec<u8> {
    let mut g = Game::new(Terrain::islands(7));
    let state = save::decode(before).unwrap();
    let seq = state.sequence;
    state.restore(&mut g);
    assert!(save::encode(&g, seq) == before);
    let item = g.bag.bar[0];
    let stock = g.total(item);
    let start = g.ticks;
    let store = seq == 2;
    assert!(duration.abs_diff(if store { 120 } else { 156 }) <= 4);
    key(&mut g, START);
    for _ in 0..60 {
        key(&mut g, 0);
    }
    if store {
        assert_eq!(g.life.recovery_bearing(&g.player), Some("HERE"));
        assert_eq!(g.bag.count(item), MAX_STACK);
        assert_eq!(g.hit.unwrap().cell, FLOOR);
        let sequence: &[u16] = match case {
            "water" => &[SELECT, TRIANGLE, CROSS, CIRCLE],
            // A non-empty chest defaults to TAKE. Switch back to STORE.
            "split" => &[SELECT, UP, R, CROSS, CIRCLE],
            _ => &[SELECT, R, CROSS, CIRCLE],
        };
        for &input in sequence {
            key(&mut g, input);
            if input != CIRCLE {
                key(&mut g, 0);
            }
            assert_eq!(g.total(item), stock);
        }
        assert_eq!(g.ticks, start + 60);
        assert!(!g.panel);
    } else if case == "split" {
        assert_eq!(g.recovery_storage(), Some((item, 12)));
        key(&mut g, UP);
    } else if case == "above" {
        assert_eq!(g.life.recovery_bearing(&g.player), Some("ABOVE"));
        key(&mut g, R);
    } else if case == "below" {
        assert_eq!(g.life.recovery_bearing(&g.player), Some("BELOW"));
        for _ in 0..15 {
            key(&mut g, L);
        }
    }
    while g.ticks < start + duration {
        assert!(!g.panel && !g.paused);
        key(&mut g, 0);
        assert_eq!(g.total(item), stock);
    }
    assert_eq!(g.life.deaths, 1);
    assert!(!g.sim.blocked);
    let pending = g.life.lost[item as usize];
    match case {
        "full" | "water" | "split" => {
            let (left, chest_before, chest_after, final_bag) = match case {
                "water" => (999, 0, 999, 999),
                "split" => (11, 1, 12, 999),
                _ => (10, 0, 11, 998),
            };
            let chest = g.sim.node(FLOOR).unwrap();
            if !store {
                assert_eq!(
                    (g.bag.count(item), pending, chest.count),
                    (999, left, chest_before)
                );
                assert_eq!(g.recovery_storage(), Some((item, left)));
                assert_eq!(g.life.grave, [8, 81, 8]);
            } else {
                assert_eq!(
                    (g.bag.count(item), pending, chest.count),
                    (final_bag, 0, chest_after)
                );
                assert_eq!(chest.item, item);
                assert_eq!(g.recovery_storage(), None);
                assert_eq!(g.life.grave, [0; 3]);
            }
        }
        "legacy" | "empty" => {
            assert!(!g.life.has_recovery());
            assert_eq!(
                g.life.grave,
                if case == "legacy" { [9, 79, 8] } else { [0; 3] }
            );
        }
        "edge" => {
            assert_eq!(pending, 3);
            assert_eq!(g.life.recovery_bearing(&g.player), Some("LEFT"));
        }
        "above" | "below" => {
            assert_eq!(g.bag.count(item), 3);
            assert_eq!(g.life.grave, [0; 3]);
            assert_eq!(
                g.player.xyz(),
                [8, if case == "below" { 79 } else { 81 }, 8]
            );
            assert_eq!(g.bag.count(2), u16::from(case == "below"));
        }
        _ => unreachable!(),
    }
    let data = save::encode(&g, seq + 1);
    save::decode(&data).unwrap().restore(&mut g);
    assert!(save::encode(&g, seq + 1) == data);
    println!(
        "{case} {} ticks, pack {}, lost {pending}, total {stock}, {} bytes",
        g.ticks,
        g.bag.count(item),
        data.len()
    );
    data
}

fn main() {
    let mut args = std::env::args().skip(1);
    let case = args.next().unwrap();
    let source = args.next().unwrap();
    let Some(result) = args.next() else {
        std::fs::write(source, prepare(&case)).unwrap();
        return;
    };
    let before = std::fs::read(source).unwrap();
    let actual = std::fs::read(result).unwrap();
    let duration = save::decode(&actual).unwrap().ticks - save::decode(&before).unwrap().ticks;
    let expected = leg(&before, &case, duration);
    assert!(
        expected == actual,
        "first differing byte {:?}",
        expected.iter().zip(&actual).position(|(x, y)| x != y)
    );
}

#[test]
fn reach_items_by_jumping_or_digging_the_floor() {
    for case in ["above", "below", "empty", "legacy", "edge"] {
        leg(&prepare(case), case, 156);
    }
}

#[test]
fn make_room_after_reloading_partial_recovery_and_keep_every_item() {
    for case in ["full", "water", "split"] {
        let first = leg(&prepare(case), case, 156);
        leg(&first, case, 120);
    }
}
