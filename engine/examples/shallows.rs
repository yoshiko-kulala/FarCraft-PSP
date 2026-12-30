//! Reproducible shoreline and stepped basin for the PPSSPP surface experiment.
use farcraft::{
    fluid::WATER,
    input::{Input, CIRCLE, SQUARE},
    play::Game,
    save,
    terrain::Terrain,
};

fn island(place: &str) -> Game {
    let mut g = Game::new(Terrain::islands(7));
    match place {
        "coast" | "wade" => {
            // Sand at (35, -16), then one and two metres of natural water.
            g.player.base = [2, -1];
            g.player.pos = [3.5, 23., 0.5];
            assert_eq!(g.block([35, 22, -17]), WATER);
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
        _ => panic!("expected coast, wade or tank"),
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
    let bytes = std::fs::read(path).unwrap();
    let result = save::decode(&bytes).unwrap();
    let dt = result.ticks;
    assert!((260..=290).contains(&dt));
    // Reproduce both turns. The camera is at rest for the remaining ticks.
    let mut sim = Game::new(g.terrain);
    save::decode(&initial).unwrap().restore(&mut sim);
    sim.paused = false;
    if args[1] == "wade" {
        let trace = walk(&mut sim, dt);
        std::fs::write(&args[4], trace).unwrap();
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
    assert_eq!(actual.player.xyz(), g.player.xyz());
    assert!(save::encode(&sim, 2) == bytes, "complete save differs");
}

fn walk(g: &mut Game, dt: u32) -> String {
    use std::fmt::Write;
    let mut trace = String::new();
    let mut air = 100;
    let mut change = None;
    for tick in 0..dt {
        g.tick(farcraft::benchmark::wade(tick));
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
    for place in ["coast", "tank"] {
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
