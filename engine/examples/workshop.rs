//! Make a standard manual save for controller tests, then inspect the next generation.
use farcraft::{dynamics::GRAVEL, play::Game, save, simulation::Mode, terrain::Terrain};
fn main() {
    let mut g = Game::new(Terrain::islands(7));
    let args: Vec<_> = std::env::args().collect();
    if let Some(path) = args.get(2) {
        let bytes = std::fs::read(path).unwrap();
        save::decode(&bytes).unwrap().restore(&mut g);
        assert_eq!(bytes, save::encode(&g, 2));
        assert_eq!(g.sim.bodies, 0);
        for x in 4..13 {
            assert_eq!(g.block([x, 81, 1]), if x % 2 == 0 { GRAVEL } else { 4 });
        }
        assert!((4..=12).any(|x| g.block([x, 81, 4]) == 12));
        assert_eq!(g.block([5, 81, 4]), 62);
        assert!(g.sim.node([3, 82, 0]).unwrap().signal == 14);
        assert!(g.sim.node([13, 82, 0]).unwrap().age <= 2);
        println!("verified {} ticks and {} edits", g.ticks, g.edits.0.len());
        return;
    }
    g.player.switch(Mode::Fly);
    g.player.pos = [8.5, 84., 12.];
    g.player.pitch = -0.19;
    for x in 2..15 {
        for z in -2..6 {
            assert!(g.modify([x, 80, z], 3));
        }
    }
    for x in 4..13 {
        assert!(g.modify([x, 93, 1], if x % 2 == 0 { GRAVEL } else { 4 }));
    }
    for x in 2..15 {
        for z in [3, 5] {
            assert!(g.modify([x, 81, z], 6));
        }
    }
    for x in [2, 14] {
        assert!(g.modify([x, 81, 4], 3));
    }
    assert!(g.modify([4, 81, 4], 5));
    assert!(g.modify([12, 81, 4], 17));
    assert!(g.modify([2, 82, 0], farcraft::pulse::LEVER));
    assert!(g.interact([2, 82, 0]));
    assert!(g.modify([3, 82, 0], farcraft::pulse::WIRE));
    assert!(g.modify([13, 82, 0], farcraft::pulse::CLOCK));
    std::fs::write(&args[1], save::encode(&g, 1)).unwrap();
}
