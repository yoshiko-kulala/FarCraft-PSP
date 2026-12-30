//! A level survival channel across x=16. Resume without touching the stick.
use farcraft::{
    fluid::{STREAM, WATER},
    input::Input,
    play::Game,
    save,
    terrain::Terrain,
};

fn channel() -> Game {
    let mut g = Game::new(Terrain::islands(7));
    for x in 12..=20 {
        for z in 7..=9 {
            assert!(g.modify([x, 80, z], 3));
            if z != 8 || x == 12 || x == 20 {
                assert!(g.modify([x, 81, z], if x % 2 == 0 { 6 } else { 9 }));
                if x % 2 == 0 {
                    assert!(g.modify([x, 82, z], 3));
                }
            }
        }
    }
    g.player.base = [0, 0];
    g.player.pos = [12.5, 83., 8.5];
    g.player.grounded = true;
    g.bag.creative = false;
    g.building = false;
    assert!(g.modify([13, 81, 8], WATER));
    for _ in 0..90 {
        g.tick(Input::default());
    }
    for x in 14..=19 {
        let n = g.sim.node([x, 81, 8]).unwrap();
        assert_eq!((n.kind, n.level), (STREAM, (20 - x) as u8));
    }
    g.player.pos = [14.5, 81., 8.5];
    g.player.yaw = 1.16;
    g.player.pitch = -0.59;
    g
}

fn main() {
    use std::io::Write;
    let args: Vec<_> = std::env::args().collect();
    let mut g = channel();
    let initial = save::encode(&g, 1);
    if args[1] == "--current" {
        // Only the ordinary save goes in the four-second PRX. The PC keeps
        // the reference for every possible final tick between frames.
        std::fs::File::create_new(&args[2])
            .unwrap()
            .write_all(&initial)
            .unwrap();
        let mut loaded = Game::new(g.terrain);
        save::decode(&initial).unwrap().restore(&mut loaded);
        loaded.paused = false;
        for dt in 0..=240 {
            let bytes = save::encode(&loaded, 2);
            assert!(bytes == save::encode(&g, 2));
            let crc = u32::from_le_bytes(bytes[bytes.len() - 4..].try_into().unwrap());
            let [x, y, z] = g.player.xyz();
            println!(
                "CURRENT {dt} {} {x} {y} {z} {} {} {crc}",
                g.ticks,
                g.player.pos[0].to_bits(),
                bytes.len()
            );
            g.tick(Input::default());
            loaded.tick(Input::default());
        }
        return;
    }
    let Some(path) = args.get(2) else {
        std::fs::File::create_new(&args[1])
            .unwrap()
            .write_all(&initial)
            .unwrap();
        return;
    };
    assert_eq!(std::fs::read(&args[1]).unwrap(), initial);
    let bytes = std::fs::read(path).unwrap();
    let state = save::decode(&bytes).unwrap();
    let dt = state.ticks - g.ticks;
    assert_eq!(state.sequence, 2);
    assert!((260..=290).contains(&dt));
    save::decode(&initial).unwrap().restore(&mut g);
    g.paused = false;
    for _ in 0..dt {
        g.tick(Input::default());
    }
    let p = g.player;
    println!(
        "current dt={dt} base={:?} pos={:?} hp={} bytes={}",
        p.base,
        p.pos,
        g.life.hp,
        bytes.len()
    );
    assert_eq!(p.xyz(), [19, 81, 8]);
    assert_eq!((g.life.hp, g.life.breath, g.life.deaths), (20, 100, 0));
    assert!(save::encode(&g, 2) == bytes, "complete save differs");
}

#[cfg(test)]
mod tests {
    use super::*;
    use farcraft::input::{L, R};

    #[test]
    fn hands_off_crosses_the_seam_and_stops() {
        let mut g = channel();
        for _ in 0..100 {
            g.tick(Input::default());
        }
        assert_eq!(g.player.base, [1, 0]);
        let mut restored = channel();
        save::decode(&save::encode(&g, 1))
            .unwrap()
            .restore(&mut restored);
        restored.paused = false;
        for _ in 0..175 {
            g.tick(Input::default());
            restored.tick(Input::default());
        }
        assert!(save::encode(&g, 2) == save::encode(&restored, 2));
        assert_eq!(g.player.xyz(), [19, 81, 8]);
        assert_eq!(g.player.velocity, [0.; 3]);
    }

    #[test]
    fn swim_against_the_flow_while_building() {
        let mut g = channel();
        g.building = true;
        g.player.yaw = 0.;
        let edits = g.edits.clone();
        for _ in 0..60 {
            g.tick(Input {
                keys: L | R,
                ..Input::default()
            });
        }
        assert!(g.player.xyz()[0] >= 16);
        for _ in 0..110 {
            g.tick(Input {
                keys: L | R,
                x: -127,
                y: 0,
            });
        }
        assert!(g.player.xyz()[0] < 15);
        assert_eq!(g.player.xyz()[1], 81);
        assert_eq!(g.edit_count, 0);
        assert!(g.edits == edits);
    }

    #[test]
    fn frame_pacing_does_not_change_drift() {
        let mut a = channel();
        let mut b = channel();
        for _ in 0..40 {
            for us in [16666, 16667, 16667, 16666, 16667, 16667] {
                a.advance(us, |_| Input::default());
            }
            for us in [33333, 33334, 33333] {
                b.advance(us, |_| Input::default());
            }
        }
        assert_eq!(a.player.xyz(), [19, 81, 8]);
        assert!(save::encode(&a, 2) == save::encode(&b, 2));
    }

    #[test]
    fn momentum_cannot_step_up_the_bank() {
        for keys in [0, R] {
            let mut g = channel();
            g.player.pos = [15.5, 81., 8.71];
            g.player.velocity[2] = 3.;
            g.player.yaw = 0.;
            g.tick(Input {
                keys,
                ..Input::default()
            });
            assert_eq!(g.player.pos[1], 81.);
            assert_eq!(g.player.velocity[2], 0.);
            g.tick(Input { keys, y: 127, x: 0 });
            assert_eq!(g.player.pos[1], 82.);
        }
    }

    #[test]
    fn upstream_removal_stops_drift_across_negative_coordinates() {
        let mut g = Game::new(Terrain::islands(7));
        for x in -5..=3 {
            for z in 7..=9 {
                assert!(g.modify([x, 80, z], 3));
                if z != 8 || x == -5 || x == 3 {
                    assert!(g.modify([x, 81, z], 3));
                }
            }
        }
        assert!(g.modify([2, 81, 8], WATER));
        for _ in 0..16 {
            g.dynamics();
        }
        g.player.base = [0, 0];
        g.player.pos = [1.5, 81., 8.5];
        for _ in 0..60 {
            g.tick(Input::default());
        }
        assert_eq!(g.player.base, [-1, 0]);
        assert!(g.modify([2, 81, 8], 0));
        for _ in 0..120 {
            g.tick(Input::default());
        }
        assert_eq!(g.block(g.player.xyz()), 0);
        assert_eq!(g.player.velocity, [0.; 3]);
        assert!(g.player.xyz()[0] > -4);
    }

    #[test]
    fn a_falling_column_pulls_down_but_is_climbable() {
        let mut g = Game::new(Terrain::islands(7));
        assert!(g.modify([8, 90, 8], WATER));
        for _ in 0..9 {
            g.dynamics();
        }
        g.player.base = [0, 0];
        g.player.pos = [8.5, 87., 8.5];
        g.player.grounded = false;
        for _ in 0..22 {
            g.tick(Input::default());
        }
        assert!(g.player.velocity[1] < -2.);
        g.tick(Input {
            keys: R,
            ..Input::default()
        });
        assert!((2.0..3.).contains(&g.player.velocity[1]));
        for _ in 0..128 {
            g.tick(Input {
                keys: R,
                ..Input::default()
            });
        }
        assert_eq!(g.player.pos, [8.5, 90., 8.5]);
    }

    #[test]
    fn still_water_slows_and_releases_without_affecting_flight() {
        use farcraft::simulation::Mode;
        for (keys, speed) in [(0, 2.7), (L, 3.5)] {
            let mut g = Game::new(Terrain::islands(7));
            for x in 2..11 {
                assert!(g.modify([x, 80, 8], 3));
                assert!(g.modify([x, 81, 8], WATER));
            }
            g.player.base = [0, 0];
            g.player.pos = [3.5, 81., 8.5];
            g.player.yaw = 0.;
            let pad = Input { keys, x: 127, y: 0 };
            g.tick(pad);
            assert_eq!(g.player.velocity[0], 0.25 * speed);
            for _ in 0..36 {
                g.tick(pad);
            }
            assert_eq!(g.player.velocity[0], speed);
            g.tick(Input::default());
            assert_eq!(g.player.velocity[0], 0.75 * speed);
            for _ in 0..36 {
                g.tick(Input::default());
            }
            assert_eq!(g.player.velocity, [0.; 3]);
            g.player.switch(Mode::Fly);
            g.tick(Input { keys: 0, ..pad });
            assert_eq!(g.player.velocity, [14., 0., 0.]);
        }
    }

    #[test]
    fn a_team_guest_uses_the_host_current() {
        use farcraft::crew::{Client, Host};
        let mut g = channel();
        g.player.yaw = 0.;
        let mut h = Host::team();
        let mut c = Client::team();
        let mut view = Game::new(g.terrain);
        // Spawn on the upstream ledge, walk off it, then release the stick.
        for t in 0..300 {
            let input = Input {
                x: if t < 24 { 127 } else { 0 },
                ..Input::default()
            };
            let reply = h.reply(&mut g, 0, &c.request(input)).unwrap();
            c.accept(&mut view, &reply).unwrap();
            h.tick(&mut g, Input::default());
            if t == 50 {
                assert_eq!(view.player.xyz(), [15, 81, 8]);
            }
        }
        assert_eq!(g.ticks, 390);
        assert_eq!(view.player.xyz(), [19, 81, 8]);
        assert_eq!(h.poses().next().unwrap().xyz(), view.player.xyz());
        assert_eq!(g.player.xyz(), view.player.xyz());
    }
}
