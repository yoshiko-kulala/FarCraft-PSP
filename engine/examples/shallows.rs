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
        "coast" => {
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
        _ => panic!("expected coast or tank"),
    }
    g.player.yaw = -0.45;
    g.player.pitch = -0.55;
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
