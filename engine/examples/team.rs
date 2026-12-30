//! Temporary host save for the shared-pack controller check. Never overwrites
//! a fixture. A second path compares the manual save after all seats have left.
use farcraft::{life::GRAIN, play::Game, save, simulation::Mode, terrain::Terrain};
use std::{env, fs, io::Write};

#[derive(Clone, Copy, PartialEq)]
enum Trial {
    Meal,
    Rescue,
    Mining,
}

fn start(trial: Trial) -> Game {
    let mut g = Game::new(Terrain::islands(7));
    g.bag.creative = false;
    g.player.switch(Mode::Walk);
    g.player.pos = [8.5, 81., 8.5];
    g.player.velocity = [0.; 3];
    g.player.grounded = true;
    g.player.yaw = 0.;
    g.player.pitch = -0.1;
    for z in 5..12 {
        for x in 5..12 {
            assert!(g.modify([x, 80, z], 3));
        }
    }
    if trial == Trial::Mining {
        // The host and the first guest can each reach two blocks, but
        // there is room for only one more in the shared pack.
        g.building = true;
        g.material = 8;
        assert_eq!(g.bag.bar[g.material], 12);
        for x in [8, 10] {
            for z in [5, 6] {
                assert!(g.modify([x, 82, z], 12));
            }
        }
        assert!(g.bag.add(12, 998));
    } else if trial == Trial::Rescue {
        // Two sources inside a watertight column. The host runs out of
        // breath during the session, well after the initial terrain load.
        for y in [81, 82] {
            for [dx, _, dz] in farcraft::inventory::DIRECTIONS {
                assert!(g.modify([8 + dx, y, 8 + dz], 3));
            }
            assert!(g.replace([8, y, 8], farcraft::fluid::WATER, 0));
        }
        let home = [5, 80, 5];
        assert!(g.modify(home, farcraft::life::CAMP));
        assert!(g.interact(home));
        g.life.food = 6;
        g.life.breath = 65;
        g.life.hp = 1;
        assert!(g.bag.add(6, 18));
    } else {
        assert!(g.bag.add(GRAIN, 2));
    }
    g
}

fn main() {
    let mut args = env::args_os().skip(1).peekable();
    let trial = if args.next_if(|arg| arg == "--rescue").is_some() {
        Trial::Rescue
    } else if args.next_if(|arg| arg == "--mining").is_some() {
        Trial::Mining
    } else {
        Trial::Meal
    };
    let contact = trial == Trial::Rescue && args.next_if(|arg| arg == "--wall").is_some();
    let source = args.next().unwrap();
    let mut g = start(trial);
    if contact {
        g.player.pos[2] = 8.29;
    }
    let bytes = save::encode(&g, 1);
    if let Some(saved) = args.next() {
        assert_eq!(fs::read(source).unwrap(), bytes);
        let snap = save::decode(&fs::read(saved).unwrap()).unwrap();
        assert_eq!(snap.sequence, 2);
        assert!(snap.ticks > 600 && snap.ticks < 1800);
        let action = match trial {
            Trial::Meal => {
                assert!(g.bag.take(GRAIN, 2));
                "one ration"
            }
            Trial::Rescue => "one rescue",
            Trial::Mining => {
                // The guest reinstalls their block. Only the host's
                // front block should be missing at the manual save.
                assert!(g.modify([8, 82, 6], 0));
                assert!(g.bag.add(12, 1));
                assert_eq!(snap.bag.count(12), 999);
                "two miners sharing one free slot"
            }
        };
        while g.ticks < snap.ticks {
            g.tick(Default::default());
        }
        if trial == Trial::Rescue {
            assert_eq!(g.life.deaths, 1);
            assert_eq!(g.life.lost[6], 18);
            assert_eq!(g.life.grave, [8, 81, 8]);
            assert_eq!(g.player.xyz(), [5, 81, 5]);
        }
        let mut restored = start(trial);
        snap.restore(&mut restored);
        assert_eq!(save::encode(&g, 2), save::encode(&restored, 2));
        println!(
            "Team host save tick {} matches solo replay after {}",
            g.ticks, action
        );
    } else {
        fs::File::create_new(source)
            .unwrap()
            .write_all(&bytes)
            .unwrap();
    }
}
