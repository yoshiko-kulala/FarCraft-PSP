//! Reproducible routes to a usable pick on every island in WORLD.
//! Stick coordinates and all hold durations are controller input at 60 Hz.
use farcraft::{input::*, life::PICK, play::Game, save, terrain::Terrain};

fn hold(g: &mut Game, keys: u16, ticks: u32) {
    for _ in 0..ticks {
        g.tick(Input {
            keys,
            ..Input::default()
        });
    }
}
fn walk(g: &mut Game, x: i8, y: i8, ticks: u32, jump: bool) {
    for i in 0..ticks {
        let keys = if jump && i % 12 < 6 { R } else { 0 };
        g.tick(Input { keys, x, y });
    }
    hold(g, 0, 60);
}
fn gather(g: &mut Game, id: u8, quantity: u16, limit: usize) {
    for _ in 0..limit {
        if g.bag.count(id) >= quantity {
            break;
        }
        if let Some((item, count)) = g.gathering() {
            assert_eq!(count, g.bag.count(item));
            assert_eq!(g.block(g.hit.unwrap().cell), item);
        }
        hold(g, L, 1);
    }
    assert_eq!(g.bag.count(id), quantity);
    hold(g, 0, 1);
}
fn play(seed: u32) {
    let mut g = Game::new(Terrain::islands(seed));
    for key in [START, DOWN, TRIANGLE, START, 0] {
        hold(&mut g, key, 1);
    }
    assert!(!g.bag.creative && g.edits.0.is_empty() && g.bag.counts == [0; 64]);

    // Turn, first pitch adjustment, second pitch adjustment, trunk x/z.
    let (yaw, lo, up, tree): (i32, i32, u32, [i32; 2]) = match seed {
        7 => {
            walk(&mut g, 120, -24, 215, false);
            (33, 0, 13, [28, 4])
        }
        73 => {
            walk(&mut g, 52, 110, 248, false);
            (69, -18, 13, [18, 29])
        }
        971 => (14, 2, 7, [11, 3]),
        3419 => {
            walk(&mut g, 113, -50, 90, true);
            (31, 0, 14, [20, 4])
        }
        8111 => (-54, 10, 5, [3, 11]),
        54321 => {
            // Go west around the spire before heading south.
            walk(&mut g, -125, 0, 100, false);
            walk(&mut g, 0, 125, 380, true);
            (31, 0, 14, [3, 37])
        }
        _ => panic!("add a gathering route for seed {seed}"),
    };
    let stand = g.player.xyz();
    hold(&mut g, DOWN, 1);
    hold(
        &mut g,
        if yaw > 0 { CIRCLE } else { SQUARE },
        yaw.unsigned_abs(),
    );
    hold(
        &mut g,
        if lo > 0 { TRIANGLE } else { CROSS },
        lo.unsigned_abs(),
    );
    gather(&mut g, 6, 1, 100);
    hold(&mut g, TRIANGLE, up);
    gather(&mut g, 6, 2, 100);
    let [tx, tz] = tree;
    let c = g.terrain.column(tx, tz);
    assert_eq!(
        (c.ground + 1..=c.trunk)
            .filter(|&h| g.block([tx, h as i32, tz]) == 0)
            .count(),
        2
    );
    if seed == 3419 {
        // The ground under this tree has two stacked caverns.
        hold(&mut g, SQUARE, 31);
        walk(&mut g, -60, 107, 100, false);
    }
    let dig = g.player.xyz();
    hold(&mut g, CROSS, 95);
    gather(&mut g, 3, 2, 500);
    hold(&mut g, 0, 90);
    let (ore, stock) = g.gathering().unwrap();
    assert!(matches!(ore, 3 | 12));
    for key in [SELECT, R, R, R, UP, LEFT, LEFT, START, CROSS, R] {
        hold(&mut g, key, 1);
        hold(&mut g, 0, 1);
    }
    assert_eq!(
        (
            g.bag.count(6),
            g.bag.count(3),
            g.bag.count(PICK),
            g.life.wear
        ),
        (0, 0, 0, 64)
    );
    assert_eq!(g.gathering(), Some((ore, if ore == 3 { 0 } else { stock })));
    // A stone block normally takes 45 ticks. The pick cuts it in 15.
    hold(&mut g, L, 14);
    assert_eq!(g.life.wear, 64);
    hold(&mut g, L, 1);
    hold(&mut g, 0, 60);
    assert_eq!(
        (g.bag.count(ore), g.life.wear, g.life.hp, g.life.deaths),
        (1, 63, 20, 0)
    );
    let bytes = save::encode(&g, 1);
    let mut restored = Game::new(Terrain::classic(0));
    save::decode(&bytes).unwrap().restore(&mut restored);
    assert_eq!(restored.life.wear, 63);
    assert_eq!(save::encode(&restored, 1), bytes);
    println!(
        "{seed} tree={tree:?} stand={stand:?} dig={dig:?} at={:?} ticks={} hp={} wear={} bytes={}",
        g.player.xyz(),
        g.ticks,
        g.life.hp,
        g.life.wear,
        bytes.len()
    );
}

fn main() {
    let mut menu = Game::new(Terrain::islands(7));
    for key in [START, DOWN, 0, DOWN, 0, DOWN, 0, DOWN, 0] {
        hold(&mut menu, key, 1);
    }
    let mut seeds = Vec::new();
    loop {
        let seed = menu.seed();
        if seeds.contains(&seed) {
            break;
        }
        seeds.push(seed);
        play(seed);
        hold(&mut menu, TRIANGLE, 1);
        hold(&mut menu, 0, 1);
    }
    assert_eq!(seeds.len(), 6);
}

#[test]
fn make_use_and_restore_a_pick_on_each_island() {
    main();
}
