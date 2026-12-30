//! A fresh survival island. Only controller input changes the game.
//! --route emits the same presses for the ordinary PBP in check_demo.py.
use farcraft::{
    depot::{CHEST, PIPE},
    input::*,
    inventory::{BUCKET, WATER_BUCKET},
    life::{ALLOY, KILN},
    play::Game,
    save,
    terrain::Terrain,
};

struct Run {
    game: Game,
    emit: bool,
}

impl Run {
    fn hold(&mut self, keys: u16, ticks: u16, shot: &str) {
        if self.emit {
            println!("{keys} {ticks} {shot}");
        }
        for _ in 0..ticks {
            self.game.tick(Input {
                keys,
                ..Input::default()
            });
        }
        for _ in 0..7 {
            self.game.tick(Input::default());
        }
    }

    fn press(&mut self, buttons: &[u16]) {
        for &key in buttons {
            self.hold(key, 5, "");
        }
    }

    fn climb(&mut self, steps: i32) {
        for _ in 0..steps {
            let start = self.game.player.xyz()[1];
            self.hold(L | R, 10, "");
            self.hold(R, 5, if start == 20 { "step" } else { "" });
            self.hold(0, 9, "");
            assert!(self.game.player.grounded);
            assert_eq!(self.game.player.xyz()[1], start + 1);
        }
    }
}

fn workshop(g: &Game) {
    assert_eq!(g.terrain, Terrain::islands(8111));
    assert!(g.building && !g.bag.creative);
    assert_eq!(g.life.deaths, 0);
    let pail = g.bag.count(BUCKET) + g.bag.count(WATER_BUCKET) == 1;
    if pail {
        assert_eq!(
            g.bag.bar[g.material],
            if g.bag.count(BUCKET) == 1 {
                BUCKET
            } else {
                WATER_BUCKET
            }
        );
        assert_eq!(g.block([8, 21, 7]), 0);
        assert_eq!(g.bag.count(ALLOY), 0);
    }
    for (z, kind, item, count) in [
        (4, CHEST, 0, 0),
        (5, KILN, 0, 0),
        (6, CHEST, 0, 0),
        (7, PIPE, ALLOY, 1),
    ] {
        if pail && kind == PIPE {
            continue;
        }
        let cell = [8, 21, z];
        let node = g.sim.node(cell).unwrap();
        assert_eq!(g.block(cell), kind);
        assert_eq!(
            (node.kind, node.face, node.item, node.count),
            (kind, 2, item, count)
        );
    }
}

fn play(emit: bool, checkpoint: Option<&str>) -> Game {
    let mut r = Run {
        game: Game::new(Terrain::islands(8111)),
        emit,
    };
    r.press(&[START, DOWN, TRIANGLE, START, DOWN]);
    assert!(r.game.building && !r.game.bag.creative);
    assert_eq!(r.game.bag.counts, [0; farcraft::inventory::ITEMS]);
    assert!(r.game.edits.0.is_empty());

    // Clear the trunk and part of the crown to the southwest.
    r.hold(SQUARE, 54, "");
    for (up, mine) in [(9, 30), (5, 30), (5, 55), (4, 60), (3, 80)] {
        r.hold(TRIANGLE, up, if up == 9 { "tree" } else { "" });
        r.hold(L, mine, "");
    }
    assert_eq!((r.game.bag.count(6), r.game.bag.count(7)), (5, 4));
    r.hold(CIRCLE, 54, "");
    r.hold(CROSS, 90, "");
    r.hold(L, 360, "");
    r.hold(0, 20, "");
    r.hold(TRIANGLE, 50, "");
    r.hold(L, 192, "tunnel");
    assert_eq!(r.game.player.xyz(), [8, 20, 8]);
    assert_eq!((r.game.bag.count(3), r.game.bag.count(12)), (9, 2));

    if checkpoint == Some("--tunnel") {
        return r.game;
    }

    let bucket = checkpoint == Some("--bucket");
    if bucket {
        // The descent took two pieces of basalt. Reach the edge of the
        // same vein through the north wall of the shaft for the third.
        r.hold(TRIANGLE, 44, "roof");
        r.hold(L, 146, "ore");
        assert_eq!(r.game.bag.count(12), 3);
        r.hold(TRIANGLE, 15, "");
        r.hold(CROSS, 50, "");
    }

    // Build facing south so the far chest feeds the kiln towards us.
    r.press(&[SELECT, R, R, TRIANGLE, TRIANGLE]);
    r.hold(START, 5, "chests");
    r.press(&[START, CROSS, R, LEFT, SELECT, TRIANGLE]);
    r.hold(CROSS, 5, "basalt");
    r.press(&[
        CIRCLE, RIGHT, RIGHT, SELECT, SQUARE, R, R, R, LEFT, START, CROSS,
    ]);
    r.hold(R, 5, "kiln");
    r.press(&[LEFT, R]);
    if bucket {
        r.hold(0, 385, "alloy");
        r.press(&[UP, SELECT, SQUARE, R, DOWN, RIGHT, RIGHT]);
        assert_eq!(r.game.bag.count(ALLOY), 3);
        r.hold(START, 5, "craft");
        r.press(&[CROSS]);
        assert_eq!(r.game.bag.count(BUCKET), 1);
        r.hold(CROSS, 65, "");
        r.press(&[RIGHT, RIGHT]);
        r.climb(5);
        r.press(&[RIGHT, RIGHT, RIGHT]);
        r.climb(4);
        r.press(&[LEFT]);
        r.climb(1);
        r.press(&[LEFT, LEFT, LEFT, LEFT]);
        r.hold(TRIANGLE, 48, "");
        r.hold(0, 15, "surface");
        assert_eq!(r.game.edit_count, 39);
        assert_eq!(r.game.player.xyz(), [8, 30, 8]);
        workshop(&r.game);
        return r.game;
    }
    r.hold(0, 136, "alloy");
    if checkpoint == Some("--alloy") {
        return r.game;
    }
    r.press(&[UP, SELECT, SQUARE, RIGHT, RIGHT]);
    assert_eq!(r.game.bag.count(ALLOY), 1);
    r.hold(START, 5, "craft");
    r.press(&[CROSS, R]);
    r.hold(0, 124, "pipe");
    workshop(&r.game);

    // Fill the shaft with the remaining slate, foliage, wood and earth.
    r.hold(CROSS, 65, "");
    r.press(&[RIGHT, RIGHT]);
    r.climb(3);
    r.press(&[RIGHT, RIGHT, RIGHT]);
    r.climb(4);
    r.press(&[LEFT]);
    r.climb(1);
    r.press(&[SELECT, UP, LEFT, CROSS]);
    r.climb(2);
    r.hold(TRIANGLE, 48, "");
    r.hold(0, 15, "surface");
    assert_eq!(r.game.edit_count, 37);
    assert_eq!(r.game.player.xyz(), [8, 30, 8]);
    assert_eq!(r.game.bag.count(1), 1);
    assert_eq!(r.game.bag.counts.iter().copied().sum::<u16>(), 1);
    workshop(&r.game);
    r.game
}

fn check(bytes: &[u8], expected: &Game) {
    let mut g = Game::new(Terrain::islands(7));
    save::decode(bytes).unwrap().restore(&mut g);
    assert_eq!(save::encode(&g, 1), bytes);
    workshop(&g);
    assert_eq!(g.player.xyz(), expected.player.xyz());
    assert!(g.player.grounded);
    assert_eq!(g.bag, expected.bag);
    assert_eq!(g.edits, expected.edits);
}

// Verify both legs against the *actual* previous generation, including the
// clock and orientation left by the ordinary PBP's workshop playthrough.
fn shore_leg(before: &[u8], elapsed: u32, returning: bool, dig: bool) -> Vec<u8> {
    use farcraft::{
        benchmark::shore,
        fluid::{STREAM, WATER},
        inventory::WATER_BUCKET,
    };
    let previous = save::decode(before).unwrap();
    assert_eq!(previous.sequence, if returning { 2 } else { 1 });
    let mut g = Game::new(Terrain::islands(7));
    let seq = previous.sequence + 1;
    previous.restore(&mut g);
    assert_eq!(g.terrain, Terrain::islands(8111));
    assert!(g.paused && g.building && !g.bag.creative);
    assert_eq!(g.bag.count(BUCKET), u16::from(!returning));
    assert_eq!(g.bag.count(WATER_BUCKET), u16::from(returning));
    let start = g.ticks;
    g.tick(Input {
        keys: START,
        ..Input::default()
    });
    let action = if returning { 139 } else { 302 };
    assert!((action + 40..=action + 180).contains(&elapsed));
    assert!(!dig || cfg!(feature = "sea-refill"));
    let sea = [24, 22, 8];
    let sand = [20, 24, 8];
    let mut source = None;
    println!(
        "resuming at {start} eye {:?} yaw {} pitch {}",
        g.player.eye(),
        g.player.yaw,
        g.player.pitch
    );
    for t in 0..elapsed {
        if t == action {
            let h = g.hit.expect("expected shoreline in reach");
            println!(
                "tick {t} eye {:?} aiming {:?} adjacent {:?} block {}",
                g.player.eye(),
                h.cell,
                h.adjacent,
                g.block(h.cell)
            );
            if returning {
                assert_eq!(g.block(h.cell), 4);
                assert_eq!(g.block(h.adjacent), 0);
                source = Some(h.adjacent);
            } else {
                assert_eq!(h.cell, sea);
                assert!(g.sim.node(sea).is_none());
                assert_eq!(g.block(sea), WATER);
            }
        }
        let mut pad = shore(t, returning);
        if dig && !returning && (341..368).contains(&t) {
            if t == 341 {
                assert_eq!(g.block(sea), WATER);
                assert_eq!(g.hit.unwrap().cell, sea);
                assert_eq!(g.bag.count(WATER), 0);
            }
            pad.keys = L;
        }
        g.tick(pad);
        if t >= action {
            assert_eq!(g.bag.count(BUCKET), u16::from(returning));
            assert_eq!(g.bag.count(WATER_BUCKET), u16::from(!returning));
        }
        assert_eq!(g.life.deaths, 0);
        assert!(!g.sim.blocked && g.sim.deferred == 0);
    }
    assert_eq!(g.ticks, start + elapsed);
    let mined = dig && !cfg!(feature = "sea-pail");
    assert_eq!(g.bag.count(WATER), u16::from(mined));
    if let Some(cell) = source {
        assert_eq!(g.sim.node(cell).unwrap().kind, WATER);
        assert_eq!(g.block(sand), STREAM);
    } else {
        assert_eq!(
            g.block(sea),
            if cfg!(feature = "sea-refill") && !mined {
                WATER
            } else {
                0
            }
        );
        assert!(g.sim.node(sea).is_none());
    }
    let result = save::encode(&g, seq);
    save::decode(&result).unwrap().restore(&mut g);
    assert!(save::encode(&g, seq) == result);
    result
}

#[test]
fn replay_the_forged_bucket_after_two_cold_starts() {
    let bytes = save::encode(&play(false, Some("--bucket")), 1);
    let full = shore_leg(&bytes, 390, false, false);
    shore_leg(&full, 235, true, false);
    if cfg!(feature = "sea-refill") {
        let mined = shore_leg(&bytes, 390, false, true);
        assert_eq!(mined == full, cfg!(feature = "sea-pail"));
        shore_leg(&mined, 235, true, true);
    }
}

// Start at the shore with a full pail. All actions use the controller.
fn grow(before: &[u8], wet: bool, emit: bool, restart: bool) -> Game {
    use farcraft::{
        fluid::WATER,
        life::{FIELD, GRAIN, SEED},
    };
    let sea = save::decode(before).unwrap();
    assert_eq!(sea.sequence, 2);
    let mut r = Run {
        game: Game::new(Terrain::islands(7)),
        emit: false,
    };
    sea.restore(&mut r.game);
    assert!(r.game.building && !r.game.bag.creative && r.game.paused);
    assert_eq!(r.game.terrain, Terrain::islands(8111));
    assert_eq!(r.game.player.xyz(), [21, 24, 8]);
    if !cfg!(feature = "sea-refill") {
        assert_eq!(r.game.block([24, 22, 8]), 0);
    }
    workshop(&r.game);
    assert_eq!(r.game.bag.count(WATER_BUCKET), 1);
    assert_eq!(r.game.bag.count(1), 1);
    assert_eq!(r.game.bag.count(2), 2);
    let field = [19, 24, 8];
    let crop = [19, 25, 8];
    let inlet = [19, 24, 9];
    r.game.tick(Input {
        keys: START,
        ..Default::default()
    });
    // The normal build resumes at 9.7 s. The first turn starts at 10.1 s.
    for _ in 0..24 {
        r.game.tick(Input::default());
    }
    r.emit = emit;
    r.hold(CIRCLE, 80, "");
    r.hold(TRIANGLE, 19, "meadow");
    assert_eq!(r.game.hit.unwrap().cell, [16, 25, 8]);
    r.hold(L, 14, "");
    assert_eq!(r.game.bag.count(1), 2);
    r.hold(CROSS, 19, "");
    r.press(&[RIGHT, SELECT, RIGHT]);
    r.hold(START, 5, "field");
    r.press(&[CROSS, R, SELECT, RIGHT]);
    assert_eq!(r.game.block(field), FIELD);
    r.hold(START, 5, "seed");
    r.press(&[CROSS]);
    r.hold(TRIANGLE, 10, "plant");
    r.hold(R, 5, "sown");
    assert_eq!(r.game.block(crop), SEED);
    assert_eq!(r.game.bag.count(1), 0);
    assert_eq!(r.game.bag.count(2), 1);
    r.press(&[LEFT]);
    r.hold(SQUARE, 16, "");
    r.hold(CROSS, 16, "sand");
    assert_eq!(r.game.hit.unwrap().adjacent, inlet);
    r.hold(if wet { R } else { 0 }, 5, "pour");
    assert_eq!(r.game.block(inlet), if wet { WATER } else { 0 });
    r.hold(0, 300, "half");
    assert_eq!(
        r.game.sim.node(field).unwrap().level,
        if wet { 7 } else { 0 }
    );
    let level = r.game.sim.node(crop).unwrap().level;
    assert!(if wet {
        (1..=4).contains(&level)
    } else {
        level == 0
    });
    if restart {
        let mid = save::encode(&r.game, 3);
        save::decode(&mid).unwrap().restore(&mut r.game);
        assert!(mid == save::encode(&r.game, 3));
        r.game.tick(Input {
            keys: START,
            ..Default::default()
        });
    }
    if wet {
        // The outflow carries us away. Watch the last growth stages over the stream.
        assert_eq!(r.game.player.xyz(), [24, 23, 7]);
        r.hold(CIRCLE, 13, "");
        r.hold(TRIANGLE, 35, "growing");
        assert_eq!(r.game.hit.unwrap().cell, crop);
        assert_eq!(r.game.block(crop), SEED);
        r.hold(0, 373, "ripe");
        assert_eq!(r.game.hit.unwrap().cell, crop);
        assert_eq!(r.game.block(crop), GRAIN);
        r.hold(L, 14, "picked");
        assert_eq!(r.game.block(crop), 0);
    } else {
        r.hold(0, 373, "grown");
        assert_eq!(r.game.block(crop), SEED);
        assert_eq!(r.game.sim.node(crop).unwrap().level, 0);
        r.hold(CIRCLE, 16, "");
        r.hold(TRIANGLE, 16, "dry");
        assert_eq!(r.game.hit.unwrap().cell, crop);
        r.hold(0, 30, "");
    }
    for id in [GRAIN, SEED, BUCKET] {
        assert_eq!(r.game.bag.count(id), u16::from(wet));
    }
    assert_eq!(r.game.bag.count(WATER_BUCKET), u16::from(!wet));
    assert!(!r.game.sim.blocked && r.game.sim.deferred == 0);
    assert_eq!(r.game.life.deaths, 0);
    r.hold(0, 28, "finish");
    r.game
}

#[test]
fn water_a_field_with_the_first_pail_and_harvest_after_drifting() {
    let start = save::encode(&play(false, Some("--bucket")), 1);
    let full = shore_leg(&start, 389, false, false);
    for wet in [false, true] {
        let g = grow(&full, wet, false, false);
        let loaded = grow(&full, wet, false, true);
        assert!(save::encode(&g, 4) == save::encode(&loaded, 4));
    }
}

// Continue from the actual harvested generation. A build jump lets us see
// the top of the field above the incoming stream without another walk.
fn second_crop(before: &[u8], emit: bool, restart: bool) -> Game {
    use farcraft::life::{FIELD, GRAIN, RATION, SEED};
    let current = save::decode(before).unwrap();
    assert_eq!(current.sequence, 3);
    let mut r = Run {
        game: Game::new(Terrain::islands(7)),
        emit: false,
    };
    current.restore(&mut r.game);
    assert!(r.game.building && !r.game.bag.creative && r.game.paused);
    assert_eq!(r.game.terrain, Terrain::islands(8111));
    let bed = [19, 24, 8];
    let crop = [19, 25, 8];
    let stock = |g: &Game| [SEED, GRAIN, RATION, BUCKET].map(|id| g.bag.count(id));
    assert_eq!(stock(&r.game), [1, 1, 0, 1]);
    assert_eq!(r.game.player.xyz(), [24, 23, 7]);
    assert_eq!(r.game.block(bed), FIELD);
    assert_eq!(r.game.block(crop), 0);
    assert_eq!(r.game.sim.node(bed).unwrap().level, 7);
    let food = r.game.life.food;
    assert_eq!(food, 10);
    let edits = r.game.edits.clone();
    r.game.tick(Input {
        keys: START,
        ..Default::default()
    });
    for _ in 0..24 {
        r.game.tick(Input::default());
    }
    r.emit = emit;
    r.hold(RIGHT, 5, "seeds");
    assert_eq!(r.game.bag.bar[r.game.material], SEED);
    r.hold(CROSS, 16, "water");
    assert_eq!(
        r.game.block(r.game.hit.unwrap().cell),
        farcraft::fluid::STREAM
    );
    r.hold(L | R, 15, "above");
    let hit = r.game.hit.unwrap();
    assert_eq!((hit.cell, hit.adjacent), (bed, crop));
    assert_eq!(r.game.edits, edits);
    r.hold(R, 5, "");
    assert_eq!(r.game.block(crop), SEED);
    assert_eq!(stock(&r.game), [0, 1, 0, 1]);
    r.hold(0, 32, "");
    r.hold(TRIANGLE, 16, "sprout");
    assert_eq!(r.game.hit.unwrap().cell, crop);
    r.hold(0, 280, "progress");
    let level = r.game.sim.node(crop).unwrap().level;
    assert!((1..=4).contains(&level));
    if restart {
        let data = save::encode(&r.game, 4);
        save::decode(&data).unwrap().restore(&mut r.game);
        r.game.tick(Input {
            keys: START,
            ..Default::default()
        });
    }
    r.hold(0, 323, "ripe");
    assert_eq!(r.game.block(crop), GRAIN);
    r.hold(L, 14, "picked");
    assert_eq!(stock(&r.game), [1, 2, 0, 1]);
    assert_eq!(r.game.block(crop), 0);
    assert_eq!(r.game.edits, edits);
    r.press(&[SELECT, RIGHT]);
    r.hold(RIGHT, 5, "recipe");
    r.hold(START, 5, "crafted");
    assert_eq!(stock(&r.game), [1, 0, 1, 1]);
    r.hold(CROSS, 5, "serve");
    assert_eq!(r.game.bag.bar[r.game.material], RATION);
    assert_eq!(r.game.life.food, food);
    assert!(r.game.hit.is_none());
    r.hold(R, 40, "eat");
    assert_eq!(stock(&r.game), [1, 0, 0, 1]);
    assert_eq!(r.game.life.food, food + 6);
    assert_eq!(r.game.life.deaths, 0);
    assert_eq!(r.game.sim.node(bed).unwrap().level, 7);
    assert!(!r.game.sim.blocked && r.game.sim.deferred == 0);
    r.hold(0, 28, "finish");
    r.game
}

#[test]
fn harvest_twice_and_eat_a_meal_from_the_same_field() {
    let start = save::encode(&play(false, Some("--bucket")), 1);
    let full = shore_leg(&start, 389, false, false);
    let first = save::encode(&grow(&full, true, false, false), 3);
    let meal = second_crop(&first, false, false);
    let loaded = second_crop(&first, false, true);
    assert!(save::encode(&meal, 5) == save::encode(&loaded, 5));
}

fn compare_field() {
    let mut args = std::env::args().skip(2);
    let case = args.next().unwrap();
    let source = std::fs::read(args.next().unwrap()).unwrap();
    let path = args.next();
    let (g, sequence) = match case.as_str() {
        "wet" | "dry" => (grow(&source, case == "wet", path.is_none(), false), 3),
        "meal" => (second_crop(&source, path.is_none(), false), 4),
        _ => panic!("expected wet, dry or meal"),
    };
    if let Some(path) = path {
        let bytes = std::fs::read(path).unwrap();
        let end = save::decode(&bytes).unwrap();
        assert_eq!(end.sequence, sequence);
        assert_eq!(end.ticks, g.ticks);
        let mut restored = Game::new(Terrain::islands(7));
        end.restore(&mut restored);
        assert!(save::encode(&restored, sequence) == bytes);
        println!(
            "field {case}, PC {} PPSSPP {}, {:?} aim {} {}, bytes {}",
            g.ticks,
            restored.ticks,
            restored.player.eye(),
            restored.player.yaw,
            restored.player.pitch,
            bytes.len()
        );
        let expected = save::encode(&g, sequence);
        if expected != bytes {
            let first = expected.iter().zip(&bytes).position(|(a, b)| a != b);
            panic!(
                "first field save difference at {first:?}, {} vs {} bytes",
                expected.len(),
                bytes.len()
            );
        }
    }
}

fn compare_shore() {
    let mut args = std::env::args().skip(2);
    let dig = std::env::args().nth(5).as_deref() == Some("--dig");
    let initial = std::fs::read(args.next().unwrap()).unwrap();
    check(&initial, &play(false, Some("--bucket")));
    let mut before = initial;
    for returning in [false, true] {
        let actual = std::fs::read(args.next().unwrap()).unwrap();
        let end = save::decode(&actual).unwrap();
        let elapsed = end.ticks - save::decode(&before).unwrap().ticks;
        let expected = shore_leg(&before, elapsed, returning, dig);
        if expected != actual {
            let first = expected.iter().zip(&actual).position(|(a, b)| a != b);
            panic!(
                "first differing byte {first:?}, {} vs {} bytes",
                expected.len(),
                actual.len()
            );
        }
        println!(
            "exact shore save {} ticks +{} bytes {}",
            end.ticks,
            elapsed,
            actual.len()
        );
        before = actual;
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--field") {
        return compare_field();
    }
    if std::env::args().nth(1).as_deref() == Some("--shore") {
        return compare_shore();
    }
    let arg = std::env::args().nth(1);
    if matches!(arg.as_deref(), Some("--tunnel" | "--alloy")) {
        use std::io::Write;
        let game = play(false, arg.as_deref());
        let bytes = save::encode(&game, 1);
        let mut loaded = Game::new(Terrain::islands(7));
        save::decode(&bytes).unwrap().restore(&mut loaded);
        assert_eq!(save::encode(&loaded, 1), bytes);
        let mut out = std::fs::File::create_new(std::env::args().nth(2).unwrap()).unwrap();
        out.write_all(&bytes).unwrap();
        println!(
            "{} {:?} {} {}",
            game.ticks,
            game.player.eye(),
            game.player.yaw,
            game.player.pitch
        );
        return;
    }
    if matches!(arg.as_deref(), Some("--bucket-route" | "--bucket")) {
        let expected = play(arg.as_deref() == Some("--bucket-route"), Some("--bucket"));
        if arg.as_deref() == Some("--bucket") {
            let bytes = std::fs::read(std::env::args().nth(2).unwrap()).unwrap();
            check(&bytes, &expected);
            assert_eq!(bytes[4], 3);
            println!("Fresh island 8111: tree, shaft, 3 basalt, kiln, 3 alloy, bucket, ascent, restored {} bytes",bytes.len());
        }
        return;
    }
    let expected = play(arg.as_deref() == Some("--route"), None);
    check(&save::encode(&expected, 1), &expected);
    if let Some(path) = arg.filter(|s| s != "--route") {
        check(&std::fs::read(path).unwrap(), &expected);
        println!(
            "Restored matching island, pack, two chests, kiln, loaded pipe and surface position"
        );
    }
}

#[test]
fn harvest_refine_transport_and_return() {
    let g = play(false, None);
    check(&save::encode(&g, 1), &g);
}

#[test]
fn fresh_island_to_sea_and_back_to_the_sand() {
    use farcraft::{
        fluid::{STREAM, WATER},
        inventory::WATER_BUCKET,
    };
    let g = play(false, Some("--bucket"));
    let bytes = save::encode(&g, 1);
    check(&bytes, &g);
    let mut r = Run {
        game: Game::new(Terrain::islands(7)),
        emit: false,
    };
    save::decode(&bytes).unwrap().restore(&mut r.game);
    r.press(&[START]);
    r.hold(CIRCLE, 40, "");
    r.hold(CROSS, 19, "");
    for _ in 0..157 {
        r.game.tick(Input {
            y: -127,
            ..Input::default()
        });
    }
    r.hold(0, 35, "");
    let sea = r.game.hit.unwrap().cell;
    assert_eq!(sea, [24, 22, 8]);
    assert!(r.game.sim.node(sea).is_none());
    assert_eq!(r.game.block(sea), WATER);
    r.press(&[R]);
    assert_eq!(
        r.game.block(sea),
        if cfg!(feature = "sea-refill") {
            WATER
        } else {
            0
        }
    );
    assert_eq!(r.game.bag.count(WATER_BUCKET), 1);
    let full = save::encode(&r.game, 2);
    save::decode(&full).unwrap().restore(&mut r.game);
    r.press(&[START]);
    r.hold(CIRCLE, 80, "");
    let sand = r.game.hit.unwrap();
    assert_eq!(r.game.block(sand.cell), 4);
    r.press(&[R]);
    assert_eq!(r.game.bag.count(BUCKET), 1);
    assert_eq!(r.game.bag.count(WATER_BUCKET), 0);
    assert_eq!(r.game.sim.node(sand.adjacent).unwrap().kind, WATER);
    assert_eq!(r.game.block([20, 24, 8]), STREAM);
    assert_eq!(r.game.life.deaths, 0);
    let flow = save::encode(&r.game, 3);
    save::decode(&flow).unwrap().restore(&mut r.game);
    assert_eq!(save::encode(&r.game, 3), flow);
}
