//! Drive the same survival controls as the PBP and check the entire saved world.
use farcraft::{
    depot::CHEST,
    input::*,
    life::{ALLOY, KILN},
    play::Game,
    save,
    terrain::Terrain,
};
const INPUT: [i32; 3] = [8, 80, 8];
const FURNACE: [i32; 3] = [9, 80, 8];
const OUTPUT: [i32; 3] = [10, 80, 8];
const ROCK: u8 = 12;

fn start(kiln: bool) -> Game {
    let mut g = Game::new(Terrain::islands(7));
    g.player.pos = [8.5, 81., 8.5];
    g.player.pitch = -1.5;
    g.player.grounded = true;
    g.building = true;
    g.bag.creative = false;
    g.bag.bar[0] = ROCK;
    g.bag.facing = 1;
    assert!(g.modify(INPUT, CHEST));
    if kiln {
        assert!(g.modify(FURNACE, KILN));
        assert!(g.modify(OUTPUT, CHEST));
        assert!(g.bag.add(ROCK, 4));
    } else {
        assert!(g.deposit(INPUT, ROCK, 40));
        assert!(g.bag.add(ROCK, 995));
    }
    g
}
fn press(g: &mut Game, keys: u16) {
    g.tick(Input {
        keys,
        ..Input::default()
    });
    g.tick(Input::default());
}

fn replay(kiln: bool, open: u32, ticks: u32) -> Game {
    let mut g = start(kiln);
    while g.ticks < open {
        g.tick(Input::default());
    }
    assert_eq!(g.hit.unwrap().cell, INPUT);
    press(&mut g, SELECT);
    press(&mut g, TRIANGLE);
    assert_eq!(g.chest().unwrap().amount, 4);
    press(&mut g, CROSS);
    if !kiln {
        assert_eq!(g.bag.count(ROCK), 999);
        for k in [CROSS, UP, R, RIGHT, CROSS, SQUARE] {
            press(&mut g, k);
        }
        assert_eq!(g.bag.count(ROCK), 987);
        assert_eq!(g.sim.node(INPUT).unwrap().count, 48);
    }
    press(&mut g, CIRCLE);
    assert!(!g.panel);
    while g.ticks < ticks {
        g.tick(Input::default());
    }
    g
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    let kiln = match args[1].as_str() {
        "kiln" => true,
        "stock" => false,
        _ => panic!("stock or kiln"),
    };
    if args.len() == 3 {
        std::fs::write(&args[2], save::encode(&start(kiln), 1)).unwrap();
        return;
    }
    let mid = std::fs::read(&args[3]).unwrap();
    let world = save::decode(&mid).unwrap();
    let ticks = world.ticks;
    assert!((90..=420).contains(&ticks));
    // START and SELECT both stop the clock before the input tick. Use the
    // independently saved START control for the transfer's exact clock.
    let open = if kiln {
        let bytes = std::fs::read(&args[4]).unwrap();
        let point = save::decode(&bytes).unwrap();
        assert!((55..=65).contains(&point.ticks));
        let mut control = start(true);
        while control.ticks < point.ticks {
            control.tick(Input::default());
        }
        assert!(save::encode(&control, 2) == bytes);
        println!("independent pre-transfer save at tick {}", point.ticks);
        point.ticks
    } else {
        60
    };
    let g = replay(kiln, open, ticks);
    let n = world.sim.node(INPUT).unwrap();
    println!(
        "{} ticks, bag {} chest {} signal {}, {} bytes",
        ticks,
        world.bag.count(ROCK),
        n.count,
        n.signal,
        mid.len()
    );
    if kiln {
        let oven = world.sim.node(FURNACE).unwrap();
        let age = g.sim.node(FURNACE).unwrap().age;
        println!(
            "kiln progress {} / 20, replay {}, output {}",
            oven.age,
            age,
            world.sim.node(OUTPUT).unwrap().count
        );
        assert_eq!(g.total(ALLOY), 2);
        assert_eq!(g.total(ROCK), 2);
    } else {
        assert_eq!(g.total(ROCK), 1035);
    }
    assert!(save::encode(&g, 2) == mid);
    if let Some(path) = args.get(5) {
        let final_bytes = std::fs::read(path).unwrap();
        let final_state = save::decode(&final_bytes).unwrap();
        assert!((ticks + 300..=ticks + 390).contains(&final_state.ticks));
        let uninterrupted = replay(kiln, open, final_state.ticks);
        assert_eq!(
            (uninterrupted.total(ROCK), uninterrupted.total(ALLOY)),
            (0, 4)
        );
        assert_eq!(uninterrupted.sim.node(OUTPUT).unwrap().count, 4);
        assert!(save::encode(&uninterrupted, 3) == final_bytes);
        println!(
            "{} ticks, four alloys in output, {} bytes match continuous play",
            final_state.ticks,
            final_bytes.len()
        );
    } else {
        assert!(save::encode(&start(kiln), 1) == std::fs::read(&args[2]).unwrap());
    }
}
