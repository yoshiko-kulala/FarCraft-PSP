//! Reproduce headless PBP saves or measure contention with 1,024 blocked kilns.
use farcraft::{
    depot::CHEST,
    edit::Cell,
    input::Input,
    inventory::MAX_STACK,
    life::{ALLOY, KILN},
    play::Game,
    save,
    terrain::Terrain,
};
const SRC: Cell = [-1, 80, 8];
const K: Cell = [0, 80, 8];
const DST: Cell = [1, 80, 8];

fn start(case: &str) -> Game {
    let mut g = Game::new(Terrain::islands(7));
    g.player.pos = [0.5, 81., 8.5];
    g.player.pitch = -1.5;
    g.player.grounded = true;
    g.building = true;
    g.bag.creative = false;
    g.bag.bar[0] = 12;
    g.bag.facing = 1;
    for (p, kind) in [(SRC, CHEST), (K, KILN), (DST, CHEST)] {
        assert!(g.modify(p, kind));
    }
    if case != "empty" {
        assert!(g.deposit(SRC, 12, if case == "load" { 100 } else { 3 }));
    }
    match case {
        "full" => assert!(g.deposit(DST, ALLOY, MAX_STACK)),
        "load" => {
            for i in 0..1024 {
                let x = -14 + (i % 16) * 3;
                let y = 76 + i / 512;
                let z = -24 + (i / 16) % 32;
                assert!(g.modify([x, y, z], CHEST));
                assert!(g.modify([x + 1, y, z], KILN));
                assert!(g.modify([x + 2, y, z], CHEST));
                assert!(g.deposit([x, y, z], 13, 1));
                assert!(g.deposit([x + 2, y, z], ALLOY, MAX_STACK));
            }
        }
        "run" | "empty" => (),
        _ => panic!("expected run, full or empty"),
    }
    g.pending.clear();
    g
}

fn stress() {
    let mut g = start("load");
    let mut checkpoint = Vec::new();
    let mut stamp = (0, 0, 0);
    for i in 1..=1200 {
        g.dynamics();
        if i == 300 {
            checkpoint = save::encode(&g, 1);
            stamp = (
                g.sim.sequence,
                g.sim.deferred,
                g.sim.node(DST).unwrap().count,
            );
        }
    }
    let output = g.sim.node(DST).unwrap().count;
    let added = g.sim.sequence - stamp.0;
    let deferred = g.sim.deferred - stamp.1;
    assert_eq!((deferred, output - stamp.2), (0, 45));
    let reference = save::encode(&g, 2);
    save::decode(&checkpoint).unwrap().restore(&mut g);
    for _ in 300..1200 {
        g.dynamics();
    }
    assert!(reference == save::encode(&g, 2));
    assert_eq!(g.total(13), 1024);
    assert_eq!(g.total(12) + output as usize, 100);
    assert_eq!(g.total(ALLOY), 1024 * MAX_STACK as usize + output as usize);
    println!("1024 blocked + 1 open, steps 300..1200: {added} scheduled, {deferred} over budget, {} -> {output} alloy, {} bytes replayed", stamp.2, reference.len());
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args.len() == 1 {
        return stress();
    }
    let case = args[1].as_str();
    let mut g = start(case);
    let original = save::encode(&g, 1);
    if args.len() == 3 {
        std::fs::write(&args[2], original).unwrap();
        return;
    }
    assert!(original == std::fs::read(&args[2]).unwrap());
    let bytes = std::fs::read(&args[3]).unwrap();
    let world = save::decode(&bytes).unwrap();
    assert!((330..=370).contains(&world.ticks));
    while g.ticks < world.ticks {
        g.tick(Input::default());
    }
    assert_eq!(g.hit.unwrap().cell, K);
    let oven = world.sim.node(K).unwrap();
    let counts = (
        world.sim.node(SRC).unwrap().count,
        world.sim.node(DST).unwrap().count,
    );
    println!(
        "{case} {} ticks, input {} output {} heat {} queued {} sequence {} bytes {}",
        world.ticks,
        counts.0,
        counts.1,
        oven.age,
        oven.order != 0,
        world.sim.sequence,
        bytes.len()
    );
    assert_eq!(
        counts,
        match case {
            "full" => (3, MAX_STACK),
            "empty" => (0, 0),
            _ => (1, 2),
        }
    );
    assert_eq!(oven.order != 0, case == "run");
    assert!(bytes == save::encode(&g, 2));
}
