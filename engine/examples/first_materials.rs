//! Reproducible routes to a usable pick on every island in WORLD.
//! --shaft SEED PATH writes an exclusive replay fixture and prints its ascent.
//! --check SEED PATH verifies the normal game save after that button sequence.
//! --worn and --check-worn start one block before the pick breaks on island 8111.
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

fn controller(emit: bool) -> impl Fn(&mut Game, u16, u32, &str) {
    move |g, keys, ticks, label| {
        if emit {
            println!("{keys} {ticks} {label}");
        }
        hold(g, keys, ticks);
        hold(g, 0, 7);
    }
}

fn climb(g: &mut Game, dig: [i32; 3], emit: bool) {
    let input = controller(emit);
    let press = |g: &mut Game, keys| input(g, keys, 5, "");
    let basalt = g.bag.count(12);
    input(g, 0, 12, "bottom");
    let bottom = g.player.xyz();
    let depth = dig[1] - bottom[1];
    assert!(depth >= 0);
    let stock = |g: &Game| g.bag.count(1) + g.bag.count(2) + g.bag.count(3);
    // Cut a side niche for building stone. Save the basalt for a kiln.
    if stock(g) < depth as u16 {
        let slate = g.bag.count(3);
        input(g, TRIANGLE, 50, "");
        assert_eq!(g.gathering().unwrap().0, 3);
        input(g, L, 64, "stone");
        assert_eq!(g.bag.count(3), slate + 4);
        input(g, CROSS, 60, "");
    }
    let before = stock(g);
    assert!(before >= depth as u16);
    if depth > 0 {
        press(g, RIGHT);
        press(g, RIGHT);
        assert_eq!(g.bag.bar[g.material], 3);
    }
    let floor = g.hit.map_or(bottom, |h| h.cell);
    for y in bottom[1]..dig[1] {
        if g.bag.count(g.bag.bar[g.material]) == 0 {
            match g.bag.bar[g.material] {
                3 => {
                    for key in [SELECT, LEFT, CROSS] {
                        press(g, key);
                    }
                }
                2 => press(g, LEFT),
                _ => unreachable!(),
            }
        }
        let id = g.bag.bar[g.material];
        let start = g.bag.count(id);
        input(g, L | R, 10, if y == bottom[1] { "jump" } else { "" });
        let at = [floor[0], y, floor[2]];
        assert_eq!(g.hit.unwrap().adjacent, at, "step {y}");
        press(g, R);
        input(g, 0, 9, "");
        assert_eq!(g.block(at), id);
        assert_eq!(g.bag.count(id) + 1, start);
        assert!(g.player.grounded);
        assert_eq!(g.player.xyz(), [dig[0], y + 1, dig[2]]);
    }
    assert_eq!(g.player.xyz(), dig);
    assert_eq!(stock(g) + depth as u16, before);
    assert_eq!(g.bag.count(12), basalt);
    input(g, TRIANGLE, 48, "top");
}

fn step_clear(g: &mut Game, seed: u32, dig: [i32; 3]) {
    // On these routes a foot still rests on the lip. Center the player on
    // the adjacent support before saving rather than relying on edge contact.
    match seed {
        73 => walk(g, -105, -51, 7, false),
        3419 => walk(g, 120, 0, 9, false),
        _ => {}
    }
    let [x, y, z] = g.player.xyz();
    assert!(g.player.grounded && y == dig[1]);
    assert!(matches!(g.block([x, y - 1, z]), 1..=4));
    assert_eq!((g.life.hp, g.life.deaths), (20, 0));
}

fn restore(g: &Game) -> Game {
    let bytes = save::encode(g, 1);
    let mut restored = Game::new(Terrain::classic(0));
    save::decode(&bytes).unwrap().restore(&mut restored);
    assert_eq!(restored.life.wear, g.life.wear);
    assert_eq!(save::encode(&restored, 1), bytes);
    assert!(restored.paused);
    hold(&mut restored, START, 1);
    assert!(!restored.paused);
    restored
}

fn mine(seed: u32, logs: u16) -> (Game, [i32; 3]) {
    let mut g = Game::new(Terrain::islands(seed));
    for key in [START, DOWN, TRIANGLE, START, 0] {
        hold(&mut g, key, 1);
    }
    assert!(
        !g.bag.creative && g.edits.0.is_empty() && g.bag.counts == [0; farcraft::inventory::ITEMS]
    );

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
    if logs == 4 {
        assert_eq!(seed, 8111);
        hold(&mut g, TRIANGLE, 5);
        gather(&mut g, 6, 3, 110);
        hold(&mut g, TRIANGLE, 4);
        gather(&mut g, 6, 4, 110);
    }
    let [tx, tz] = tree;
    let c = g.terrain.column(tx, tz);
    assert_eq!(
        (c.ground + 1..=c.trunk)
            .filter(|&h| g.block([tx, h as i32, tz]) == 0)
            .count(),
        logs as usize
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
        (logs - 2, 0, 0, 64)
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
    (g, dig)
}

// Mine a distinct ring of underground blocks, without manufacturing damage
// or injecting items. Keep the two spare logs for a second pick.
fn worn_pick() -> (Game, [i32; 3]) {
    let (mut g, dig) = mine(8111, 4);
    hold(&mut g, TRIANGLE, 50);
    let origin = g.player.xyz();
    let mut cells = std::collections::BTreeSet::new();
    for _ in 0..41 {
        for _ in 0..7 {
            if g.life.wear == 1 {
                break;
            }
            let Some((m, _)) = g.gathering() else {
                break;
            };
            if !matches!(m, 3 | 12) {
                break;
            }
            let p = g.hit.unwrap().cell;
            let before = g.life.wear;
            hold(&mut g, L, 15);
            hold(&mut g, 0, 1);
            assert!(cells.insert(p));
            assert_eq!(g.life.wear + 1, before);
            assert_eq!(g.block(p), 0);
            assert_eq!(g.player.xyz(), origin);
        }
        if g.life.wear == 1 {
            break;
        }
        hold(&mut g, CIRCLE, 4);
    }
    assert_eq!(cells.len(), 62);
    assert_eq!((g.life.wear, g.life.hp, g.life.deaths), (1, 20, 0));
    assert!(g.bag.count(3) >= 12);
    assert_eq!(g.bag.count(6), 2);
    hold(&mut g, CROSS, 65);
    hold(&mut g, 0, 12);
    (g, dig)
}

fn replace_pick(g: &mut Game, dig: [i32; 3], emit: bool) {
    let input = controller(emit);
    input(g, 0, 12, "last");
    assert!(g.life.equipped(PICK));
    assert_eq!(g.bag.bar[g.material], PICK);
    input(g, L, 18, "");
    input(g, 0, 45, "spent");
    assert_eq!((g.life.wear, g.bag.count(PICK)), (0, 0));
    let stock = g.bag.count(3);
    input(g, SELECT, 5, "recipe");
    input(g, START, 5, "");
    input(g, CROSS, 5, "ready");
    assert_eq!(g.bag.count(PICK), 1);
    assert_eq!(g.bag.count(3) + 2, stock);
    assert_eq!(g.bag.count(6), 0);
    input(g, R, 5, "equipped");
    assert_eq!((g.life.wear, g.bag.count(PICK)), (64, 0));
    input(g, L, 18, "");
    input(g, 0, 45, "used");
    assert_eq!(g.life.wear, 63);
    climb(g, dig, emit);
}

#[test]
fn replace_a_worn_pick_in_the_mine() {
    let (mut g, dig) = worn_pick();
    let mut b = restore(&g);
    replace_pick(&mut g, dig, false);
    replace_pick(&mut b, dig, false);
    assert_eq!(save::encode(&g, 1), save::encode(&b, 1));
    assert_eq!((g.player.xyz(), g.life.wear), (dig, 63));
}

fn play(seed: u32) {
    let (mut g, dig) = mine(seed, 2);
    let mut resumed = restore(&g);
    let depth = dig[1] - g.player.xyz()[1];
    for player in [&mut g, &mut resumed] {
        climb(player, dig, false);
        step_clear(player, seed, dig);
    }
    let bytes = save::encode(&g, 1);
    assert_eq!(bytes, save::encode(&resumed, 1));
    let mut top = restore(&resumed);
    hold(&mut top, 0, 120);
    assert!(top.player.grounded);
    assert_eq!(top.player.xyz(), g.player.xyz());
    assert_eq!((top.life.hp, top.life.deaths), (20, 0));
    println!(
        "{seed} dig={dig:?} depth={depth} at={:?} ticks={} hp={} wear={} bytes={}",
        g.player.xyz(),
        g.ticks,
        g.life.hp,
        g.life.wear,
        bytes.len()
    );
}

fn islands() {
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

fn main() {
    use std::{fs, io::Write};
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.is_empty() {
        return islands();
    }
    let [mode, seed, path] = args.as_slice() else {
        panic!("expected a replay mode, seed and save path");
    };
    let seed = seed.parse().unwrap();
    let worn = matches!(mode.as_str(), "--worn" | "--check-worn");
    let (bottom, dig) = if worn {
        assert_eq!(seed, 8111);
        worn_pick()
    } else {
        mine(seed, 2)
    };
    let route = if worn { replace_pick } else { climb };
    let mut g = restore(&bottom);
    match mode.as_str() {
        "--shaft" | "--worn" => {
            let mut file = fs::File::create_new(path).unwrap();
            file.write_all(&save::encode(&bottom, 1)).unwrap();
            route(&mut g, dig, true);
        }
        "--check" | "--check-worn" => {
            route(&mut g, dig, false);
            let b = fs::read(path).unwrap();
            let s = save::decode(&b).unwrap();
            assert_eq!(s.sequence, 2);
            assert_eq!(s.terrain, g.terrain);
            assert!(s.building && !s.bag.creative && s.player.grounded);
            assert_eq!(s.player.xyz(), dig);
            assert_eq!(s.bag, g.bag);
            assert_eq!(s.material, g.material);
            assert_eq!(s.edits, g.edits);
            assert_eq!(
                (s.life.hp, s.life.deaths, s.life.wear),
                (20, 0, g.life.wear)
            );
            let ticks = s.ticks;
            s.restore(&mut g);
            assert_eq!(save::encode(&g, 2), b);
            println!(
                "island {seed} at {dig:?} HP 20 wear {} ticks {ticks}",
                g.life.wear
            );
        }
        _ => panic!("unknown replay mode"),
    }
}

#[test]
fn make_a_pick_and_climb_home_on_each_island() {
    islands();
}
