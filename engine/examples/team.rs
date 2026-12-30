//! Temporary host save for the shared-pack controller check. Never overwrites
//! a fixture. A second path compares the manual save after all seats have left.
use farcraft::{life::GRAIN, play::Game, save, simulation::Mode, terrain::Terrain};
use std::{env, fs, io::Write};

fn start(rescue: bool) -> Game {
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
    if rescue {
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
    let rescue = args.next_if(|arg| arg == "--rescue").is_some();
    let contact = rescue && args.next_if(|arg| arg == "--wall").is_some();
    let source = args.next().unwrap();
    let mut g = start(rescue);
    if contact {
        g.player.pos[2] = 8.29;
    }
    let bytes = save::encode(&g, 1);
    if let Some(saved) = args.next() {
        assert_eq!(fs::read(source).unwrap(), bytes);
        let snap = save::decode(&fs::read(saved).unwrap()).unwrap();
        assert_eq!(snap.sequence, 2);
        assert!(snap.ticks > 600 && snap.ticks < 1800);
        if !rescue {
            assert!(g.bag.take(GRAIN, 2));
        }
        while g.ticks < snap.ticks {
            g.tick(Default::default());
        }
        if rescue {
            assert_eq!(g.life.deaths, 1);
            assert_eq!(g.life.lost[6], 18);
            assert_eq!(g.life.grave, [8, 81, 8]);
            assert_eq!(g.player.xyz(), [5, 81, 5]);
        }
        let mut restored = start(rescue);
        snap.restore(&mut restored);
        assert_eq!(save::encode(&g, 2), save::encode(&restored, 2));
        println!(
            "Team host save tick {} matches solo replay after {}",
            g.ticks,
            if rescue { "one rescue" } else { "one ration" }
        );
    } else {
        fs::File::create_new(source)
            .unwrap()
            .write_all(&bytes)
            .unwrap();
    }
}
