//! Each visiting builder faces a stocked chest. A failed withdrawal must
//! preserve all three inventories and the simulator's pending events.
mod trace;
use farcraft::{depot::CHEST, play::Game, save, simulation::Mode, terrain::Terrain};

fn store() -> Game {
    let mut g = Game::new(Terrain::classic(7));
    g.player.switch(Mode::Fly);
    g.player.pos = [6.5, 80., 9.5];
    g.player.yaw = 0.;
    g.player.pitch = 0.;
    for (x, amount) in [(8, 24), (10, 48), (12, 96)] {
        let p = [x, 83, 4];
        assert!(g.modify(p, CHEST));
        assert!(g.deposit(p, 6, amount));
    }
    g
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut g = store();
    match args.next().as_deref() {
        Some("--world-trace") => {
            for time in args {
                let tick: u32 = time.parse().unwrap();
                assert!((g.ticks..=5400).contains(&tick));
                while g.ticks < tick {
                    g.tick(Default::default());
                }
                assert_eq!(g.total(6), 168);
                trace::print_world(&g);
            }
        }
        Some(path) => std::fs::write(path, save::encode(&g, 1)).unwrap(),
        None => panic!("supply a fixture path or --world-trace"),
    }
}
