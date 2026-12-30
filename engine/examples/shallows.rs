//! Reproducible shoreline and stepped basin for the PPSSPP surface experiment.
use farcraft::{
    fluid::{STREAM, WATER},
    input::{Input, CIRCLE, L, R, RIGHT, SQUARE},
    inventory::{BUCKET, WATER_BUCKET},
    play::Game,
    save,
    terrain::Terrain,
};

#[path = "trace/bend.rs"]
mod bend;
#[path = "trace/channel.rs"]
mod trace;

// Match the action and the stored item to the selected collection rule.
// At 24 ticks of L, removal happens on the last tick. A bucket needs one R.
const PAIL: bool = cfg!(feature = "water-pail");
const CARRIED: u8 = if PAIL { WATER_BUCKET } else { WATER };

fn island(place: &str) -> Game {
    let mut g = Game::new(Terrain::islands(7));
    match place {
        "coast" | "wade" => {
            // Sand at (35, -16), then one and two metres of natural water.
            g.player.base = [2, -1];
            g.player.pos = [3.5, 23., 0.5];
            assert_eq!(g.block([35, 22, -17]), WATER);
        }
        "spring" => {
            g = island("refill");
            g.player.pos[0] = 15.5;
            if PAIL {
                assert!(g.bag.add(BUCKET, 1));
                let next = (g.material + 1) % g.bag.bar.len();
                g.bag.bar[next] = BUCKET;
            }
            for x in 13..=19 {
                let id = match x {
                    13 | 17 => 3,
                    14..=16 => WATER,
                    _ => 0,
                };
                assert!(g.modify([x, 81, 8], id));
            }
            return g;
        }
        "refill" => {
            g = trace::channel(false);
            g.player.pos = [13.5, 82., 9.5];
            g.player.yaw = 0.;
            g.player.pitch = -1.14;
            g.building = true;
            if PAIL {
                assert!(g.bag.add(BUCKET, 1));
                g.bag.bar[g.material] = BUCKET;
            } else {
                g.bag.bar[g.material] = WATER;
            }
            assert!(!g.bag.creative && g.bag.count(WATER) == 0);
            return g;
        }
        "cascade" => {
            g = bend::channel(false);
            assert!(g.modify([15, 80, 19], 3));
            g.player.base = [0, 1];
            g.player.pos = [15.5, 81., 3.5];
            g.player.yaw = 0.;
            g.player.pitch = 0.13;
            assert_eq!(g.current([15, 83, 16]), Some([15, 82, 16]));
            return g;
        }
        "bend" | "elbow" => return bend::channel(place == "bend"),
        "drift" => return trace::channel(false),
        "east" | "west" => {
            g = trace::channel(place == "west");
            g.player.base = [1, 0];
            g.player.pos = [0.5, 83., 9.5];
            g.player.yaw = 0.;
            g.player.pitch = -1.14;
            let dx = if place == "west" { -1 } else { 1 };
            assert_eq!(g.current([16, 81, 8]), Some([16 + dx, 81, 8]));
            return g;
        }
        "tank" => {
            for x in 3..=13 {
                for z in 2..=12 {
                    let edge = x == 3 || x == 13 || z == 2 || z == 12;
                    let bed = if edge {
                        82
                    } else if z > 8 {
                        81
                    } else {
                        80
                    };
                    let material = if edge {
                        3
                    } else if (x + z) % 2 == 0 {
                        9
                    } else {
                        6
                    };
                    assert!(g.modify([x, bed, z], material));
                    for y in bed + 1..=82 {
                        assert!(g.modify([x, y, z], WATER));
                    }
                    if edge {
                        for y in 80..bed {
                            assert!(g.modify([x, y, z], 3));
                        }
                    }
                }
            }
            g.player.pos = [8.5, 83., 12.5];
        }
        _ => panic!("unknown shallows fixture {place}"),
    }
    g.player.yaw = -0.45;
    g.player.pitch = -0.55;
    if place == "wade" {
        g.player.yaw = 0.;
        g.bag.creative = false;
    }
    g.player.grounded = true;
    g
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let g = island(&args[1]);
    let initial = save::encode(&g, 1);
    let Some(path) = args.get(3) else {
        std::fs::write(&args[2], initial).unwrap();
        return;
    };
    assert_eq!(std::fs::read(&args[2]).unwrap(), initial);
    if args[1] == "refill" && path == "--generations" {
        let dry = std::fs::read(&args[4]).unwrap();
        check_generation(&initial, &dry, false);
        if let Some(last) = args.get(5) {
            check_generation(&dry, &std::fs::read(last).unwrap(), true);
        }
        return;
    }
    let bytes = std::fs::read(path).unwrap();
    let result = save::decode(&bytes).unwrap();
    let dt = result.ticks - g.ticks;
    assert!((260..=290).contains(&dt));
    // Reproduce both turns. The camera is at rest for the remaining ticks.
    let mut sim = Game::new(g.terrain);
    save::decode(&initial).unwrap().restore(&mut sim);
    sim.paused = false;
    if args[1] == "wade" {
        let trace = walk(&mut sim, dt);
        std::fs::write(&args[4], trace).unwrap();
    } else if args[1] == "spring" {
        let inputs = std::fs::read(&args[4]).unwrap();
        assert_eq!(inputs.len(), dt as usize);
        collect_twice(&mut sim, &inputs);
    } else if args[1] == "refill" {
        let inputs = std::fs::read(&args[4]).unwrap();
        assert_eq!(inputs.len(), dt as usize);
        refill(&mut sim, &inputs);
    } else if matches!(args[1].as_str(), "drift" | "bend") {
        let mut trace = String::new();
        for _ in 0..dt {
            sim.tick(Input::default());
            record(&sim, &mut trace);
        }
        if args[1] == "drift" {
            assert_eq!(sim.player.xyz(), [19, 81, 8]);
        } else {
            assert_eq!(sim.player.xyz(), [17, 81, 16]);
            assert_eq!(
                (sim.life.hp, sim.life.breath, sim.player.impacts),
                (20, 100, 0)
            );
        }
        assert_eq!(sim.player.velocity, [0.; 3]);
        std::fs::write(&args[4], trace).unwrap();
    } else if matches!(args[1].as_str(), "east" | "west" | "elbow" | "cascade") {
        let before = sim.player;
        for _ in 0..dt {
            sim.tick(Input::default());
            assert_eq!(sim.player, before);
        }
    } else {
        let inputs = std::fs::read(&args[4]).unwrap();
        assert_eq!(inputs.len(), dt as usize);
        for key in inputs {
            let keys = match key {
                0 => 0,
                1 => CIRCLE,
                2 => SQUARE,
                _ => panic!("unexpected key"),
            };
            sim.tick(Input {
                keys,
                ..Input::default()
            });
        }
    }
    let mut actual = Game::new(g.terrain);
    result.restore(&mut actual);
    println!(
        "{} ticks={dt} yaw={} expected={} pos={:?} bytes={}",
        args[1],
        actual.player.yaw,
        sim.player.yaw,
        actual.player.pos,
        bytes.len()
    );
    assert_eq!(actual.player.xyz(), sim.player.xyz());
    if !matches!(args[1].as_str(), "drift" | "bend") {
        assert_eq!(actual.player.xyz(), g.player.xyz());
    }
    assert!(save::encode(&sim, 2) == bytes, "complete save differs");
}

// The normal PBP has no input timeline. Check both complete saves
// against the small window around the scheduled press, including the
// inventory count and fluid queue. No state is taken from the result
// except the actual tick on which the player paused.
fn check_generation(input: &[u8], output: &[u8], place: bool) {
    let before = save::decode(input).unwrap();
    let after = save::decode(output).unwrap();
    let dt = after.ticks - before.ticks;
    let seq = if place { 3 } else { 2 };
    assert_eq!((before.sequence, after.sequence), (seq - 1, seq));
    assert!((260..=290).contains(&dt));
    let (keys, length) = if place {
        (R, 6)
    } else if PAIL {
        (R, 30)
    } else {
        (L, 30)
    };
    let mut matches = 0;
    for start in 47..=55 {
        let mut sim = Game::new(Terrain::islands(7));
        save::decode(input).unwrap().restore(&mut sim);
        sim.paused = false;
        for t in 0..dt {
            sim.tick(Input {
                keys: if (start..start + length).contains(&t) {
                    keys
                } else {
                    0
                },
                ..Input::default()
            });
        }
        if save::encode(&sim, seq) != output {
            continue;
        }
        assert_eq!(sim.edit_count, 1);
        assert_eq!(sim.bag.count(CARRIED), u16::from(!place));
        assert_eq!(sim.block([13, 81, 8]), if place { WATER } else { 0 });
        for x in 14..=19 {
            let p = [x, 81, 8];
            if place {
                let n = sim.sim.node(p).unwrap();
                assert_eq!((n.kind, n.level), (STREAM, (20 - x) as u8));
            } else {
                assert_eq!(sim.block(p), 0);
                assert!(sim.sim.node(p).is_none());
            }
        }
        matches += 1;
    }
    assert!(matches > 0, "no complete save match at generation {seq}");
    println!(
        "refill seq={seq} dt={dt} bytes={} matching starts={matches}",
        output.len()
    );
}

fn collect_twice(sim: &mut Game, inputs: &[u8]) {
    let p = [15, 81, 8];
    let renewable = cfg!(feature = "renew-sources");
    let expected = if renewable { WATER } else { STREAM };
    let before = sim.edit_count;
    let mut removed = 0;
    for (dt, &key) in inputs.iter().enumerate() {
        let keys = match key {
            0 => 0,
            3 => L,
            4 if PAIL => R,
            5 if PAIL => RIGHT,
            _ => panic!("unexpected spring input"),
        };
        let previous = sim.edit_count;
        sim.tick(Input {
            keys,
            ..Input::default()
        });
        if previous != sim.edit_count {
            removed += 1;
        }
        if dt == 129 || dt == 249 {
            assert_eq!(sim.block(p), expected);
            assert_eq!(
                sim.bag.count(CARRIED),
                if dt == 129 || !renewable { 1 } else { 2 }
            );
        }
    }
    // Without renewal, an empty bucket cannot remove the remaining stream.
    let edits = if PAIL && !renewable { 1 } else { 2 };
    assert_eq!(removed, edits);
    assert_eq!(sim.edit_count - before, edits);
    assert_eq!(sim.bag.count(CARRIED), if renewable { 2 } else { 1 });
    if PAIL {
        assert_eq!(sim.bag.count(WATER), 0);
        assert_eq!(sim.bag.count(BUCKET), u16::from(!renewable));
    }
    assert_eq!(sim.block(p), expected);
    assert_eq!(sim.sim.nodes, 3);
    for x in 14..=16 {
        let n = sim.sim.node([x, 81, 8]).unwrap();
        assert_eq!(n.kind, if x == 15 { expected } else { WATER });
        assert_eq!(n.order, 0);
    }
    assert!(!sim.sim.blocked && sim.sim.deferred == 0);
    println!(
        "renew={renewable} collected={} center={expected}",
        sim.bag.count(CARRIED)
    );
}

#[test]
fn repeated_collection_from_a_supported_channel() {
    let mut sim = island("spring");
    let mut inputs = [0; 275];
    if PAIL {
        inputs[74..81].fill(4);
        inputs[135..141].fill(5);
        inputs[188..195].fill(4);
    } else {
        inputs[51..81].fill(3);
        inputs[165..195].fill(3);
    }
    collect_twice(&mut sim, &inputs);
}

fn refill(sim: &mut Game, inputs: &[u8]) {
    let mut dry = None;
    let mut full = None;
    let before = sim.edit_count;
    let start = sim.ticks;
    for &key in inputs {
        let keys = match key {
            0 => 0,
            3 => L,
            4 => R,
            _ => panic!("unexpected channel key"),
        };
        sim.tick(Input {
            keys,
            ..Input::default()
        });
        if sim.bag.count(CARRIED) == 1 && (13..=19).all(|x| sim.block([x, 81, 8]) == 0) {
            dry.get_or_insert(sim.ticks - start);
        }
        if dry.is_some()
            && sim.block([13, 81, 8]) == WATER
            && (14..=19).all(|x| {
                sim.sim
                    .node([x, 81, 8])
                    .is_some_and(|n| n.kind == STREAM && n.level == (20 - x) as u8)
            })
        {
            full.get_or_insert(sim.ticks - start);
        }
    }
    println!("dry={dry:?} refilled={full:?}");
    assert_eq!(sim.edit_count - before, 2);
    assert_eq!(sim.bag.count(WATER), 0);
    if PAIL {
        assert_eq!(sim.bag.count(WATER_BUCKET), 0);
        assert_eq!(sim.bag.count(BUCKET), 1);
    }
    assert!(dry.unwrap() < full.unwrap());
    assert_eq!(sim.block([13, 81, 8]), WATER);
    for x in 14..=19 {
        let n = sim.sim.node([x, 81, 8]).unwrap();
        assert_eq!((n.kind, n.level), (STREAM, (20 - x) as u8));
    }
}

#[test]
fn mine_source_and_refill_from_the_bank() {
    for (left, right) in [(48, 160), (54, 170)] {
        let mut sim = Game::new(Terrain::islands(7));
        save::decode(&save::encode(&island("refill"), 1))
            .unwrap()
            .restore(&mut sim);
        sim.paused = false;
        let mut inputs = [0; 274];
        if PAIL {
            inputs[left + 23..left + 30].fill(4);
        } else {
            inputs[left..left + 30].fill(3);
        }
        inputs[right..right + 6].fill(4);
        refill(&mut sim, &inputs);
    }
}

#[test]
fn restore_flow_at_the_same_tick_across_frame_intervals() {
    fn pad(t: u32) -> Input {
        let keys = match t - 90 {
            51..81 if !PAIL => L,
            74..81 if PAIL => R,
            165..171 => R,
            _ => 0,
        };
        Input {
            keys,
            ..Input::default()
        }
    }

    let mut control = island("refill");
    let mut checkpoints = Vec::new();
    for elapsed in 0..276 {
        control.tick(pad(control.ticks));
        if matches!(elapsed + 1, 84 | 120 | 180) {
            let water = (13..=19)
                .filter(|&x| matches!(control.block([x, 81, 8]), WATER | STREAM))
                .count();
            match elapsed + 1 {
                84 => assert!(water > 0 && control.bag.count(CARRIED) == 1),
                120 => assert!(water == 0 && control.bag.count(CARRIED) == 1),
                180 => assert!((1..7).contains(&water) && control.bag.count(CARRIED) == 0),
                _ => unreachable!(),
            }
            checkpoints.push(save::encode(&control, 2));
        }
    }
    let expected = save::encode(&control, 3);
    for snapshot in checkpoints {
        for intervals in [
            &[16_683][..],
            &[33_367],
            &[50_000],
            &[9_000, 71_000, 110_000],
        ] {
            let mut replay = Game::new(control.terrain);
            save::decode(&snapshot).unwrap().restore(&mut replay);
            assert_eq!(save::encode(&replay, 2), snapshot);
            replay.paused = false;
            let mut remaining = (control.ticks - replay.ticks) * 1_000_000 / 60;
            for dt in intervals.iter().cycle() {
                let step = remaining.min(*dt);
                replay.advance(step, pad);
                remaining -= step;
                if remaining == 0 {
                    break;
                }
            }
            assert_eq!(replay.ticks, control.ticks);
            assert_eq!(save::encode(&replay, 3), expected);
        }
    }
}

fn record(g: &Game, trace: &mut String) {
    use std::fmt::Write;
    let p = g.player;
    writeln!(
        trace,
        "{} {} {} {} {} {} {} {}",
        g.ticks,
        p.base[0],
        p.base[1],
        p.pos[0].to_bits(),
        p.pos[1].to_bits(),
        p.pos[2].to_bits(),
        p.yaw.to_bits(),
        p.pitch.to_bits()
    )
    .unwrap();
}

fn walk(g: &mut Game, dt: u32) -> String {
    let mut trace = String::new();
    let mut air = 100;
    let mut change = None;
    for tick in 0..dt {
        g.tick(farcraft::benchmark::wade(tick));
        let p = g.player;
        record(g, &mut trace);
        air = air.min(g.life.breath);
        // After resurfacing there is a full second of open water before
        // the shore step. No repeated launches, even during the return.
        if (150..210).contains(&tick) {
            assert_eq!(p.pos[1], 22., "unsteady surface at tick {tick}");
            assert_eq!(p.velocity[1], 0.);
        }
        let state = (p.base, p.xyz()[1], p.eye()[1] < 23.);
        if change != Some(state) {
            println!(
                "wade {} {:?} {:?} air={}",
                g.ticks,
                p.xyz(),
                p.eye(),
                g.life.breath
            );
            change = Some(state);
        }
    }
    println!(
        "min air {air} actual {} hp={} position {:?}",
        g.life.breath, g.life.hp, g.player.pos
    );
    assert!(air < 100);
    assert_eq!((g.life.hp, g.life.breath, g.life.deaths), (20, 100, 0));
    assert_eq!(g.player.xyz(), [35, 23, -16]);
    trace
}

#[test]
fn leave_and_reach_the_beach() {
    let mut g = island("wade");
    walk(&mut g, 275);
}

#[test]
fn let_go_before_the_last_step() {
    let mut g = island("wade");
    for tick in 0..275 {
        let mut pad = farcraft::benchmark::wade(tick);
        if tick >= 204 {
            pad.keys = 0;
        }
        g.tick(pad);
    }
    assert_eq!(g.player.xyz(), [35, 23, -16]);
    assert!(g.player.grounded);
}

#[test]
fn islands_are_stationary_and_reversible() {
    for place in ["coast", "tank", "east", "west"] {
        let g = island(place);
        let mut sim = Game::new(g.terrain);
        save::decode(&save::encode(&g, 1))
            .unwrap()
            .restore(&mut sim);
        sim.paused = false;
        for _ in 0..280 {
            sim.tick(Input::default())
        }
        assert_eq!(sim.player.xyz(), g.player.xyz());
        assert!(sim.edits == g.edits);
    }
}
