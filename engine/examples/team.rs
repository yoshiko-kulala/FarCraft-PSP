//! Temporary host save for the shared-pack controller check. Never overwrites
//! a fixture. A second path compares the manual save after all seats have left.
use farcraft::{life::GRAIN, play::Game, save, simulation::Mode, terrain::Terrain};
use std::{env, fs, io::Write};

fn start() -> Game {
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
    assert!(g.bag.add(GRAIN, 2));
    g
}

fn main() {
    let mut args = env::args_os().skip(1);
    let source = args.next().unwrap();
    let mut g = start();
    let bytes = save::encode(&g, 1);
    if let Some(saved) = args.next() {
        assert_eq!(fs::read(source).unwrap(), bytes);
        let snap = save::decode(&fs::read(saved).unwrap()).unwrap();
        assert_eq!(snap.sequence, 2);
        assert!(snap.ticks > 600 && snap.ticks < 1800);
        // Replay the stationary host. Guests made one ration and ate it.
        assert!(g.bag.take(GRAIN, 2));
        while g.ticks < snap.ticks {
            g.tick(Default::default());
        }
        let mut restored = start();
        snap.restore(&mut restored);
        assert_eq!(save::encode(&g, 2), save::encode(&restored, 2));
        println!(
            "Team host save tick {} matches solo replay after one ration",
            g.ticks
        );
    } else {
        fs::File::create_new(source)
            .unwrap()
            .write_all(&bytes)
            .unwrap();
    }
}
