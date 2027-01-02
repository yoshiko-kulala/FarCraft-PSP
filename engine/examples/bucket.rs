//! Two ordinary launches per channel. Only the preparation grants alloy.
//! Crafting, filling, saving, loading and pouring use the normal controls.
use farcraft::{
    fluid::{LAVA, MOLTEN, STREAM, WATER},
    input::{Input, CROSS, R, SELECT, START, UP},
    inventory::{BUCKET, LAVA_BUCKET, WATER_BUCKET},
    life::ALLOY,
    play::Game,
    save,
    terrain::Terrain,
};

const SOURCE: [i32; 3] = [13, 81, 8];

fn channel(liquid: u8) -> Game {
    let mut g = Game::new(Terrain::islands(7));
    for x in 12..=20 {
        for z in 7..=9 {
            assert!(g.modify([x, 80, z], 3));
            if z != 8 || x == 12 || x == 20 {
                assert!(g.modify([x, 81, z], if x % 2 == 0 { 3 } else { 9 }));
            }
        }
    }
    g.player.base = [0, 0];
    g.player.pos = [13.5, 82., 9.5];
    g.player.grounded = true;
    g.player.yaw = 0.;
    g.player.pitch = -1.14;
    g.building = true;
    g.bag.creative = false;
    g.bag.bar[g.material] = 1;
    assert!(g.bag.add(ALLOY, 3));
    assert!(g.modify(SOURCE, liquid));
    for _ in 0..180 {
        g.tick(Input::default());
    }
    assert_eq!(g.hit.unwrap().cell, SOURCE);
    check_flow(&g, liquid);
    g
}

fn check_flow(g: &Game, liquid: u8) {
    let (flow, end) = match liquid {
        WATER => (STREAM, 19),
        LAVA => (MOLTEN, 16),
        0 => (0, 13),
        _ => unreachable!(),
    };
    assert_eq!(g.block(SOURCE), liquid);
    for x in 14..=19 {
        let p = [x, 81, 8];
        if x <= end {
            let n = g.sim.node(p).unwrap();
            assert_eq!((n.kind, n.level), (flow, (end + 1 - x) as u8));
        } else {
            assert_eq!(g.block(p), 0);
            assert!(g.sim.node(p).is_none());
        }
    }
}

#[derive(Clone, Copy)]
enum Course {
    Bend,
    Drop,
}

impl Course {
    fn route(self) -> Vec<([i32; 3], u8, u8)> {
        // Cell, pressure, horizontal inlet. A fall carries its incoming
        // pressure and face to the bottom, then flows out along +Z.
        match self {
            Self::Bend => vec![
                ([14, 81, 8], 3, 1),
                ([14, 81, 7], 2, 0),
                ([14, 81, 6], 1, 0),
            ],
            Self::Drop => vec![
                ([14, 81, 8], 3, 1),
                ([14, 80, 8], 3, 1),
                ([14, 79, 8], 3, 1),
                ([14, 79, 9], 2, 2),
                ([14, 79, 10], 1, 2),
            ],
        }
    }

    fn check(self, g: &Game, wet: bool) {
        assert_eq!(g.block(SOURCE), if wet { LAVA } else { 0 });
        let route = self.route();
        for (p, level, face) in &route {
            if wet {
                let n = g.sim.node(*p).unwrap();
                assert_eq!((n.kind, n.level, n.face), (MOLTEN, *level, *face));
            } else {
                assert_eq!(g.block(*p), 0);
                assert!(g.sim.node(*p).is_none());
            }
        }
        let flowing = g
            .sim
            .regions
            .values()
            .flat_map(|r| r.nodes.values())
            .filter(|n| n.kind == MOLTEN)
            .count();
        assert_eq!(flowing, if wet { route.len() } else { 0 });
    }

    fn setup(self) -> Game {
        let mut g = Game::new(Terrain::islands(7));
        for p in [
            [12, 81, 8],
            [13, 81, 7],
            [13, 81, 9],
            [13, 80, 8],
            [13, 81, 11],
        ] {
            assert!(g.modify(p, 3));
        }
        let route = self.route();
        for &(p, _, _) in &route {
            let floor = [p[0], p[1] - 1, p[2]];
            if route.iter().any(|(q, _, _)| *q == floor) {
                continue;
            }
            assert!(g.modify(floor, 3));
            for [dx, _, dz] in farcraft::inventory::DIRECTIONS {
                let q = [p[0] + dx, p[1], p[2] + dz];
                if q != SOURCE && !route.iter().any(|(v, _, _)| *v == q) && g.block(q) == 0 {
                    assert!(g.modify(q, 9));
                }
            }
        }
        g.player.base = [0, 0];
        g.player.pos = [13.5, 82., 11.65];
        g.player.grounded = true;
        g.player.yaw = 0.;
        g.player.pitch = -0.49;
        g.building = true;
        g.bag.creative = false;
        g.bag.bar[g.material] = 1;
        assert!(g.bag.add(ALLOY, 3));
        assert!(g.modify(SOURCE, LAVA));
        for _ in 0..180 {
            g.tick(Input::default());
        }
        assert_eq!(g.hit.unwrap().cell, SOURCE);
        self.check(&g, true);
        g
    }
}

#[test]
fn turn_and_drop_keep_the_inlet_after_recovery() {
    for course in [Course::Bend, Course::Drop] {
        let first = save::encode(&course.setup(), 1);
        let dry = replay_course(&first, LAVA, false, 202, 75, Some(course));
        let wet = replay_course(&dry, LAVA, true, 276, 51, Some(course));
        let mut g = Game::new(Terrain::islands(7));
        save::decode(&wet).unwrap().restore(&mut g);
        course.check(&g, true);
        assert_eq!(save::encode(&g, 3), wet);
    }
}

fn replay(input: &[u8], liquid: u8, pour: bool, dt: u32, start: u32) -> Vec<u8> {
    replay_course(input, liquid, pour, dt, start, None)
}

fn craft_bucket(g: &mut Game) {
    // A solo menu stops the world. CROSS closes it without advancing
    // time, and the next simulated tick releases that button.
    for key in [SELECT, 0, UP, 0, START, 0, CROSS] {
        g.tick(Input {
            keys: key,
            ..Input::default()
        });
    }
    assert!(!g.panel);
    assert_eq!(g.bag.count(BUCKET), 1);
}

#[test]
fn save_every_tick_of_drain_and_refill_matches_continuous_play() {
    for course in [Course::Bend, Course::Drop] {
        let mut g = course.setup();
        craft_bucket(&mut g);
        g.tick(Input::default());
        let route = course.route();
        for pour in [false, true] {
            g.tick(Input {
                keys: R,
                ..Input::default()
            });
            let mut frames = Vec::new();
            let mut partial = false;
            for _ in 0..=90 {
                assert_eq!(g.block(SOURCE), if pour { LAVA } else { 0 });
                assert_eq!(g.bag.count(BUCKET), u16::from(pour));
                assert_eq!(g.bag.count(LAVA_BUCKET), u16::from(!pour));
                let count = route
                    .iter()
                    .filter(|(p, _, _)| g.block(*p) == MOLTEN)
                    .count();
                partial |= (1..route.len()).contains(&count);
                frames.push(save::encode(&g, 7));
                g.tick(Input::default());
            }
            assert!(partial, "missed liquid in transit");
            course.check(&g, pour);
            // Each step uses a new game. Compare both the saved bytes
            // and the next update including scheduled fluid jobs.
            for (t, pair) in frames.windows(2).enumerate() {
                let mut copy = Game::new(Terrain::islands(7));
                save::decode(&pair[0]).unwrap().restore(&mut copy);
                assert_eq!(save::encode(&copy, 7), pair[0]);
                copy.paused = false;
                copy.tick(Input::default());
                assert_eq!(save::encode(&copy, 7), pair[1], "pour={pour} tick={t}");
            }
        }
    }
}

fn replay_course(
    input: &[u8],
    liquid: u8,
    pour: bool,
    dt: u32,
    start: u32,
    course: Option<Course>,
) -> Vec<u8> {
    let mut g = Game::new(Terrain::islands(7));
    save::decode(input).unwrap().restore(&mut g);
    g.paused = false;
    for tick in 0..dt {
        if !pour && tick == 32 {
            craft_bucket(&mut g);
        }
        let keys = if (start..start + 36).contains(&tick) {
            R
        } else {
            0
        };
        g.tick(Input {
            keys,
            ..Input::default()
        });
    }
    let filled = if liquid == WATER {
        WATER_BUCKET
    } else {
        LAVA_BUCKET
    };
    assert_eq!(g.bag.count(ALLOY), 0);
    assert_eq!(g.bag.count(liquid), 0);
    assert_eq!(g.bag.count(BUCKET), u16::from(pour));
    assert_eq!(g.bag.count(filled), u16::from(!pour));
    assert_eq!(g.bag.bar[g.material], if pour { BUCKET } else { filled });
    assert_eq!(g.edit_count, 1);
    assert_eq!(g.life.hp, 20);
    if let Some(course) = course {
        course.check(&g, pour);
    } else {
        check_flow(&g, if pour { liquid } else { 0 });
    }
    save::encode(&g, if pour { 3 } else { 2 })
}

// The third generation contains the working pail and the source that the
// player has already collected and poured back. Both trials start here.
fn poured_channel() -> Vec<u8> {
    let original = save::encode(&channel(WATER), 1);
    let filled = replay(&original, WATER, false, 204, 75);
    replay(&filled, WATER, true, 276, 51)
}

fn legacy_channel() -> Vec<u8> {
    let mut g = channel(WATER);
    assert!(g.bag.take(ALLOY, 3));
    assert!(g.bag.add(2, 3));
    g.bag.bar[g.material] = 2;
    let bytes = save::encode(&g, 1);
    assert_eq!(bytes[4], 2);
    bytes
}

fn recover_poured(before: &[u8], dt: u32, first: u32, second: u32, plug: bool) -> Vec<u8> {
    use farcraft::input::L;
    let guarded = cfg!(feature = "water-pail");
    let mut g = Game::new(Terrain::islands(7));
    save::decode(before).unwrap().restore(&mut g);
    g.paused = false;
    let (first_key, second_key) = if plug { (R, L) } else { (L, R) };
    assert_eq!(g.bag.bar[g.material], if plug { 2 } else { BUCKET });
    check_flow(&g, WATER);
    for t in 0..dt {
        if t == first {
            assert_eq!(g.hit.unwrap().cell, SOURCE);
        }
        if t == second {
            if plug {
                assert_eq!(g.block(SOURCE), 2);
                assert_eq!(g.bag.count(2), 2);
                assert_eq!(g.hit.unwrap().cell, SOURCE);
                assert!((14..=19).all(|x| g.block([x, 81, 8]) == 0));
            } else {
                assert_eq!(g.block(SOURCE), if guarded { WATER } else { 0 });
                assert_eq!(g.bag.count(WATER), u16::from(!guarded));
            }
        }
        let keys = if (first..first + 36).contains(&t) {
            first_key
        } else if (second..second + 36).contains(&t) {
            second_key
        } else {
            0
        };
        g.tick(Input {
            keys,
            ..Input::default()
        });
        if guarded && !plug && keys == L {
            assert!(g.mining.is_none());
        }
    }
    check_flow(&g, 0);
    if plug {
        assert_eq!(g.edit_count, 2);
        assert_eq!(g.bag.count(2), 3);
        for id in [WATER, BUCKET, WATER_BUCKET] {
            assert_eq!(g.bag.count(id), 0);
        }
        let bytes = save::encode(&g, 2);
        assert_eq!(bytes[4], 2);
        return bytes;
    }
    assert_eq!(g.edit_count, 1);
    assert_eq!(g.bag.count(WATER_BUCKET), u16::from(guarded));
    assert_eq!(g.bag.count(BUCKET), u16::from(!guarded));
    assert_eq!(g.bag.count(WATER), u16::from(!guarded));
    save::encode(&g, 4)
}

#[test]
fn mining_then_scooping_a_returned_source_only_gives_one_drop() {
    let bytes = recover_poured(&poured_channel(), 276, 45, 135, false);
    let mut game = Game::new(Terrain::islands(7));
    save::decode(&bytes).unwrap().restore(&mut game);
    assert!(save::encode(&game, 4) == bytes);
}

#[cfg(feature = "water-pail")]
#[test]
fn stop_a_legacy_water_channel_without_a_bucket_or_alloy() {
    let bytes = recover_poured(&legacy_channel(), 276, 48, 135, true);
    let mut game = Game::new(Terrain::islands(7));
    save::decode(&bytes).unwrap().restore(&mut game);
    assert!(save::encode(&game, 2) == bytes);
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if matches!(args[0].as_str(), "--placed" | "--plug") {
        let plug = args[0] == "--plug";
        assert!(!plug || cfg!(feature = "water-pail"));
        let original = if plug {
            legacy_channel()
        } else {
            poured_channel()
        };
        if args.len() == 2 {
            let mut file = std::fs::File::create_new(&args[1]).unwrap();
            std::io::Write::write_all(&mut file, &original).unwrap();
        } else {
            assert_eq!(args.len(), 5);
            assert_eq!(std::fs::read(&args[1]).unwrap(), original);
            let stored = std::fs::read(&args[2]).unwrap();
            let dt = save::decode(&stored).unwrap().ticks - save::decode(&original).unwrap().ticks;
            assert!(dt.abs_diff(276) <= 6);
            let expected = recover_poured(
                &original,
                dt,
                args[3].parse().unwrap(),
                args[4].parse().unwrap(),
                plug,
            );
            assert!(expected == stored);
            println!("placed source, {dt} ticks, exact {} bytes", stored.len());
        }
        return;
    }
    let course = match args[0].as_str() {
        "lava-bend" => Some(Course::Bend),
        "lava-drop" => Some(Course::Drop),
        _ => None,
    };
    let liquid = match args[0].as_str() {
        "water" => WATER,
        "lava" | "roof-lava" | "lava-bend" | "lava-drop" => LAVA,
        _ => panic!("unknown bucket channel"),
    };
    let mut g = course.map_or_else(|| channel(liquid), Course::setup);
    if args[0] == "roof-lava" {
        // Keep the camera and the input replay identical to the open
        // channel. Cover both banks across the x=16 chunk boundary.
        for x in 9..=21 {
            for z in 4..=13 {
                assert!(g.modify([x, 85, z], 3));
            }
        }
    }
    let original = save::encode(&g, 1);
    assert_eq!(original[4], 2);
    if course.is_none() && args.len() == 4 && args[1] == "--backup" {
        let filled = replay(&original, liquid, false, 204, 75);
        assert_eq!(filled[4], 3);
        for (path, bytes) in [(&args[2], original), (&args[3], filled)] {
            let mut file = std::fs::File::create_new(path).unwrap();
            std::io::Write::write_all(&mut file, &bytes).unwrap();
        }
        return;
    }
    if args.len() == 2 {
        let mut file = std::fs::File::create_new(&args[1]).unwrap();
        std::io::Write::write_all(&mut file, &original).unwrap();
        return;
    }
    assert_eq!(std::fs::read(&args[1]).unwrap(), original);
    let mut input = original;
    for (i, path) in args[2..].iter().enumerate() {
        assert!(i < 2);
        let output = std::fs::read(path).unwrap();
        assert_eq!(output[4], 3);
        let dt = save::decode(&output).unwrap().ticks - save::decode(&input).unwrap().ticks;
        let (ticks, press) = if i == 0 { (204, 75) } else { (276, 51) };
        assert!(dt.abs_diff(ticks) <= 6, "unexpected tick count {dt}");
        let matches = (press - 6..=press + 6)
            .filter(|&start| replay_course(&input, liquid, i == 1, dt, start, course) == output)
            .count();
        assert!(
            matches > 0,
            "complete save differs for {} stage {i}",
            args[0]
        );
        println!(
            "{} sequence={} ticks={dt} bytes={} matching starts={matches}",
            args[0],
            i + 2,
            output.len()
        );
        input = output;
    }
}
#[test]
fn two_channels_round_trip_across_a_held_shoulder_and_reload() {
    for liquid in [WATER, LAVA] {
        let original = save::encode(&channel(liquid), 1);
        let full = replay(&original, liquid, false, 204, 75);
        let empty = replay(&full, liquid, true, 276, 51);
        assert_eq!([original[4], full[4], empty[4]], [2, 3, 3]);
        assert_eq!(save::decode(&empty).unwrap().sequence, 3);
    }
}

#[cfg(feature = "molten-motion")]
#[test]
fn real_bend_and_fall_faces_follow_the_saved_channel() {
    use farcraft::render::{
        molten::{self, Span},
        Work, LIMIT_QUADS,
    };
    let falls = cfg!(feature = "molten-falls");
    for course in [Course::Bend, Course::Drop] {
        let original = save::encode(&course.setup(), 1);
        let dry = replay_course(&original, LAVA, false, 202, 75, Some(course));
        let poured = replay_course(&dry, LAVA, true, 275, 51, Some(course));
        let mut work = Work::default();
        let mut g = Game::new(Terrain::islands(7));
        save::decode(&original).unwrap().restore(&mut g);
        work.tile.generate(g.terrain, 0, 0);
        for y in [64, 80] {
            work.tile.fill(&mut work.section, y);
            g.edits.overlay(&mut work.section, [0, 0], y);
            assert!(work.mesh.append(&work.section, y, LIMIT_QUADS));
        }
        let before = work.mesh.vertices.clone();
        for (data, wet) in [(&original, true), (&dry, false), (&poured, true)] {
            let mut g = Game::new(Terrain::islands(7));
            save::decode(data).unwrap().restore(&mut g);
            course.check(&g, wet);
            let mut turn = 0;
            let mut wall = 0;
            let mut budget = molten::LIMIT;
            // Deliberately retain the entire pre-edit mesh after draining.
            molten::filter(
                &g.sim,
                g.ticks,
                [0, 0],
                &work.mesh.vertices,
                &mut budget,
                |span| {
                    let Span::Moving(q) = span else { return };
                    assert!(wet);
                    let [x, y, z] = q[0].xyz;
                    let [u, v, w] = q[3].xyz;
                    if [x, y, z] == [14, 82, 6] && [u, v, w] == [15, 82, 9] {
                        assert_eq!(q[0].uv[0] - q[3].uv[0], 24);
                        turn += 1;
                    }
                    if y < v && z == 9 && w == 9 && x == 14 && u == 15 {
                        assert_eq!(q[0].uv[0] - q[3].uv[0], 8 * (v - y) as u8);
                        wall += v - y;
                    }
                },
            );
            assert_eq!(work.mesh.vertices, before);
            assert_eq!(
                turn,
                i8::from(wet && falls && matches!(course, Course::Bend))
            );
            assert_eq!(
                wall,
                if wet && falls && matches!(course, Course::Drop) {
                    2
                } else {
                    0
                }
            );
        }
    }
}

#[cfg(feature = "molten-motion")]
#[test]
fn lava_scroll_uses_real_cross_chunk_faces_after_bucket_and_reload() {
    use farcraft::render::{
        molten::{self, Span},
        Work, LIMIT_QUADS,
    };
    let original = save::encode(&channel(LAVA), 1);
    let dry = replay(&original, LAVA, false, 202, 75);
    let poured = replay(&dry, LAVA, true, 276, 51);
    let mut before = Vec::<Vec<farcraft::render::Vertex>>::new();
    for (data, wet) in [(&original, true), (&dry, false), (&poured, true)] {
        let mut g = Game::new(Terrain::islands(7));
        save::decode(data).unwrap().restore(&mut g);
        check_flow(&g, if wet { LAVA } else { 0 });
        let mut remaining = molten::LIMIT;
        let mut edges = Vec::new();
        for x in 0..2 {
            let key = [x, 0];
            let mut work = Work::default();
            work.tile.generate(g.terrain, x, 0);
            work.tile.fill(&mut work.section, 80);
            g.edits.overlay(&mut work.section, key, 80);
            assert!(work.mesh.append(&work.section, 80, LIMIT_QUADS));
            let input = &work.mesh.vertices;
            let saved = input.clone();
            if wet {
                assert!(molten::candidate(&g.sim.regions[&key]));
            } else {
                // Even a stale, still-resident mesh must stop moving.
                molten::filter(
                    &g.sim,
                    g.ticks,
                    key,
                    &before[x as usize],
                    &mut remaining,
                    |span| {
                        assert!(matches!(span, Span::Resident(_)));
                    },
                );
            }
            let mut consumed = 0;
            molten::filter(
                &g.sim,
                g.ticks,
                key,
                input,
                &mut remaining,
                |span| match span {
                    Span::Resident(vertices) => {
                        assert_eq!(vertices, &input[consumed..consumed + vertices.len()]);
                        consumed += vertices.len();
                    }
                    Span::Moving(q) => {
                        for (v, base) in q.iter().zip(&input[consumed..]) {
                            assert_eq!((v.xyz, v.color, v.pad), (base.xyz, base.color, MOLTEN));
                            assert_eq!(v.xyz[1], 82);
                        }
                        assert!(q[2].uv[0] > q[0].uv[0]);
                        edges.push((
                            x * 16 + q[0].xyz[0] as i32,
                            x * 16 + q[2].xyz[0] as i32,
                            q[0].uv[0] % 32,
                            q[2].uv[0] % 32,
                        ));
                        consumed += 4;
                    }
                },
            );
            assert_eq!(consumed, input.len());
            assert_eq!(*input, saved);
            if before.len() < 2 {
                before.push(saved);
            }
        }
        assert_eq!(edges.len(), if wet { 2 } else { 0 });
        if wet {
            assert_eq!(
                (edges[0].0, edges[0].1, edges[1].0, edges[1].1),
                (14, 16, 16, 17)
            );
            assert_eq!(edges[0].3, edges[1].2);
        }
    }
}
