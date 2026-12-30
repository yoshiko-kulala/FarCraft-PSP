//! Change a jammed filter through normal survival controls. Background lines
//! are full and do not share any source or destination with this route.
use farcraft::{
    depot::{CHEST, FILTER, INTAKE, PIPE},
    edit::Cell,
    input::{Input, UP},
    inventory::MAX_STACK,
    play::Game,
    save,
    terrain::Terrain,
};
const FILTER_POS: Cell = [0, 80, 8];
const FRONT: Cell = [1, 80, 8];
const SIDE: Cell = [0, 80, 9];
const PRODUCT: u8 = 12;
const BACKLOG: u8 = 13;

fn yard(lines: i32) -> Game {
    let mut g = Game::new(Terrain::islands(7));
    g.player.pos = [0.5, 81., 8.5];
    g.player.pitch = -1.5;
    g.player.grounded = true;
    g.building = true;
    g.bag.creative = false;
    g.bag.facing = 1;
    g.bag.bar[0] = BACKLOG;
    for i in 0..lines {
        let x = -16 + (i % 16) * 2;
        let y = 76 + i / 512;
        let z = -24 + (i / 16) % 32;
        let p = [x, y, z];
        let q = [x + 1, y, z];
        let machine = [PIPE, FILTER, INTAKE][(i % 3) as usize];
        assert!(g.modify(p, machine));
        assert!(g.modify(q, CHEST));
        if machine == FILTER {
            assert!(g.interact(p));
        }
        assert!(g.deposit(q, BACKLOG, MAX_STACK));
        assert!(g.deposit(p, BACKLOG, 1));
    }
    g.bag.bar[0] = PRODUCT;
    assert!(g.bag.add(PRODUCT, 1));
    for (p, block) in [
        ([-2, 80, 8], CHEST),
        ([-1, 80, 8], PIPE),
        (FILTER_POS, FILTER),
        (FRONT, CHEST),
        (SIDE, CHEST),
    ] {
        assert!(g.modify(p, block));
    }
    assert!(g.deposit(SIDE, PRODUCT, MAX_STACK));
    assert!(g.deposit([-2, 80, 8], PRODUCT, 121));
    g.pending.clear();
    g
}

fn play(g: &mut Game, until: u32, switch: u32) {
    while g.ticks < until {
        let keys = if g.ticks == switch {
            assert_eq!(g.hit.unwrap().cell, FILTER_POS);
            UP
        } else {
            0
        };
        g.tick(Input {
            keys,
            ..Input::default()
        });
    }
}
fn check(g: &Game, lines: i32) {
    assert_eq!(g.total(BACKLOG), 1000 * lines as usize);
    assert_eq!(g.total(PRODUCT), 1121);
    assert_eq!(g.sim.node(SIDE).unwrap().count, MAX_STACK);
    assert_eq!(g.bag.count(PRODUCT), 1);
    assert!(!g.sim.blocked);
}

fn stress(lines: i32) {
    let mut g = yard(lines);
    play(&mut g, 300, u32::MAX);
    let snapshot = save::encode(&g, 1);
    let first = (g.sim.deferred, g.sim.sequence);
    play(&mut g, 1200, 600);
    check(&g, lines);
    let count = g.sim.node(FRONT).unwrap().count;
    let deferred = g.sim.deferred - first.0;
    let added = g.sim.sequence - first.1;
    if !cfg!(feature = "poll-depots") {
        assert_eq!((count, deferred), (100, 0));
    }
    let expected = save::encode(&g, 2);
    save::decode(&snapshot).unwrap().restore(&mut g);
    g.paused = false;
    play(&mut g, 1200, 600);
    assert!(save::encode(&g, 2) == expected);
    println!("{lines} blocked, ticks 300..1200, {added} new events, {deferred} over budget, {count} routed, {} bytes replayed",expected.len());
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args.len() == 1 {
        for lines in [0, 128, 512, 1024, 2045] {
            stress(lines);
        }
        return;
    }
    let mut g = yard(1024);
    let original = save::encode(&g, 1);
    if args.len() == 2 {
        std::fs::write(&args[1], original).unwrap();
        return;
    }
    assert!(std::fs::read(&args[1]).unwrap() == original);
    let saved = std::fs::read(&args[2]).unwrap();
    let ticks = save::decode(&saved).unwrap().ticks;
    let switch = if let Some(time) = args.get(3) {
        let control = std::fs::read(time).unwrap();
        let tick = save::decode(&control).unwrap().ticks;
        assert!((115..=125).contains(&tick));
        assert!((580..=620).contains(&ticks));
        play(&mut g, tick, u32::MAX);
        assert!(save::encode(&g, 2) == control);
        tick
    } else {
        assert!((115..=125).contains(&ticks));
        u32::MAX
    };
    play(&mut g, ticks, switch);
    check(&g, 1024);
    let n = g.sim.node(FILTER_POS).unwrap();
    let count = g.sim.node(FRONT).unwrap().count;
    println!(
        "{ticks} ticks setting={} holding={} routed={count} deferred={} scheduled={} bytes={}",
        n.setting,
        n.count,
        g.sim.deferred,
        g.sim.sequence,
        saved.len()
    );
    assert_eq!(n.setting, if ticks > switch { PRODUCT } else { 0 });
    if ticks > switch && !cfg!(feature = "poll-depots") {
        assert_eq!(u32::from(count), ticks / 6 - switch / 6);
    }
    assert!(save::encode(&g, 2) == saved);
}
