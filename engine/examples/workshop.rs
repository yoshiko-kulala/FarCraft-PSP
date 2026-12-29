//! Make a standard manual save for controller tests, then inspect the next generation.
use farcraft::{dynamics::GRAVEL, play::Game, save, simulation::Mode, terrain::Terrain};
fn main() {
    let mut g = Game::new(Terrain::islands(7));
    let args: Vec<_> = std::env::args().collect();
    if let Some(path) = args.get(2) {
        let bytes = std::fs::read(path).unwrap();
        save::decode(&bytes).unwrap().restore(&mut g);
        assert_eq!(bytes, save::encode(&g, 2));
        assert!(g.sim.node([8, 82, 7]).unwrap().level > 0);
        assert_eq!(g.sim.bodies, 3);
        assert_eq!(
            g.sim
                .active(g.player.base)
                .filter(|b| farcraft::wild::creature(b))
                .count(),
            2
        );
        let vehicle = g.sim.active(g.player.base).next().unwrap();
        assert_eq!(vehicle.kind, farcraft::rail::HAUL);
        assert!(vehicle.cell[0] > 2 && vehicle.cell[0] <= 14);
        for x in 4..13 {
            // The last two supports in the fall path are the lever and grip.
            let height = if matches!(x, 10 | 11) { 83 } else { 81 };
            assert_eq!(g.block([x, height, 1]), if x % 2 == 0 { GRAVEL } else { 4 });
        }
        assert!((4..=12).any(|x| g.block([x, 81, 4]) == 12));
        assert_eq!(g.block([5, 81, 4]), 62);
        assert!(g.sim.node([3, 82, 0]).unwrap().signal == 14);
        assert!(g.sim.node([13, 82, 0]).unwrap().age <= 2);
        assert_eq!(g.block([4, 82, 0]), farcraft::motion::OPEN);
        assert_eq!(g.block([11, 82, 0]), farcraft::motion::HEAD);
        assert_eq!(g.block([11, 82, -1]), 10);
        assert_eq!(g.total(6), 28);
        assert_eq!(g.sim.node([12, 81, -3]).unwrap().count, 25);
        assert_eq!(g.sim.node([8, 81, 0]).unwrap().count, 3);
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
    assert!(g.modify([4, 82, 0], farcraft::motion::GATE));
    assert!(g.modify([11, 82, 1], farcraft::motion::GRIP));
    assert!(g.modify([10, 82, 1], farcraft::pulse::LEVER));
    assert!(g.interact([10, 82, 1]));
    assert!(g.modify([11, 82, 0], 10));
    for x in 2..=14 {
        g.modify(
            [x, 81, -2],
            if x == 6 {
                farcraft::rail::DETECT
            } else {
                farcraft::rail::RAIL
            },
        );
    }
    g.bag.facing = 1;
    assert!(g.launch_cart([2, 81, -2], farcraft::rail::CARGO));
    use farcraft::depot::*;
    assert!(g.modify([1, 81, -2], CHEST));
    assert!(g.modify([12, 81, -3], CHEST));
    assert!(g.deposit([1, 81, -2], 6, 25));
    for (x, id) in [(6, INTAKE), (7, PIPE), (8, CHEST)] {
        assert!(g.modify([x, 81, 0], id));
    }
    assert!(g.drop_stack([6, 85, 0], 6, 3));
    for x in [6, 10] {
        assert!(g.modify([x, 82, 7], 3));
        assert!(g.wild(
            [x, 83, 7],
            if x == 6 {
                farcraft::wild::TUFT
            } else {
                farcraft::wild::KEEL
            }
        ));
    }
    for p in [[7, 81, 8], [9, 81, 8], [8, 81, 9], [8, 80, 8]] {
        assert!(g.modify(p, 3));
    }
    assert!(g.modify([8, 81, 7], farcraft::life::FIELD));
    assert!(g.modify([8, 81, 8], 5));
    assert!(g.modify([8, 82, 7], farcraft::life::SEED));
    std::fs::write(&args[1], save::encode(&g, 1)).unwrap();
}
