//! Independent empty stores around one working conveyor and a kiln.
//! Both working routes cross x=16. All production is normal game logic.
use farcraft::{
    depot::{CHEST, EJECT, PIPE},
    dynamics::MAX_NODES,
    input::Input,
    life::{ALLOY, KILN},
    play::Game,
    save,
    terrain::Terrain,
};
use std::time::Instant;
const ROCK: u8 = 12;
const WOOD: u8 = 6;
const LOAD: u16 = 512;
const OUT: [i32; 3] = [16, 80, 8];

fn store(idle: usize) -> Game {
    assert!(idle + 6 <= MAX_NODES);
    let mut g = Game::new(Terrain::islands(7));
    g.player.base = [1, 0];
    g.player.pos = [0.8, 81., 8.5];
    g.player.pitch = -1.16;
    g.player.yaw = -std::f32::consts::FRAC_PI_2;
    g.player.grounded = true;
    g.building = true;
    g.bag.creative = false;
    g.bag.facing = 1;
    for k in 0..idle as i32 {
        let cell = [k % 32, 76 + k / 1024, k / 32 % 32 - 24];
        assert!(g.modify(cell, if k % 2 == 0 { PIPE } else { EJECT }));
    }
    for (z, id, stock) in [(8, PIPE, WOOD), (9, KILN, ROCK)] {
        for (x, device) in [(14, CHEST), (15, id), (16, CHEST)] {
            assert!(g.modify([x, 80, z], device));
        }
        assert!(g.deposit([14, 80, z], stock, LOAD));
    }
    g.pending.clear();
    assert_eq!(g.sim.nodes, idle + 6);
    g
}

fn counts(g: &Game) -> [u16; 2] {
    [
        g.sim.node(OUT).unwrap().count,
        g.sim.node([16, 80, 9]).unwrap().count,
    ]
}
fn check(g: &Game) {
    assert_eq!(g.total(WOOD), LOAD as usize);
    assert_eq!(g.total(ROCK) + g.total(ALLOY), LOAD as usize);
    assert!(!g.sim.blocked);
    assert_eq!(g.hit.unwrap().cell, OUT);
}

fn measure(idle: usize) {
    let mut g = store(idle);
    let mut times = Vec::with_capacity(1200);
    let mut first = [0; 2];
    let mut on = [0; 2];
    for step in 1..=1200 {
        let now = Instant::now();
        for _ in 0..6 {
            g.tick(Input::default());
        }
        times.push(now.elapsed().as_nanos());
        let passed = counts(&g);
        for i in 0..2 {
            if first[i] == 0 && passed[i] > 0 {
                first[i] = step;
            }
        }
        if step == 100 {
            on = passed;
        }
        if step % 100 == 0 {
            check(&g);
        }
        if step == 300 {
            let buf = save::encode(&g, 2);
            save::decode(&buf).unwrap().restore(&mut g);
            g.paused = false;
        }
    }
    let queued = g
        .sim
        .regions
        .values()
        .flat_map(|r| r.nodes.values())
        .filter(|n| n.order != 0)
        .count();
    times.sort_unstable();
    println!("idle={idle} 10s={on:?} 120s={:?} first={first:?} deferred={} scheduled={} queued={queued} p50_ns={} p95_ns={} p99_ns={} max_ns={} save_B={}",counts(&g),g.sim.deferred,g.sim.sequence,times[599],times[1139],times[1187],times[1199],save::encode(&g,3).len());
}

fn check_delivery(g: &Game) {
    check(g);
    let steps = (g.ticks / 6) as u16;
    assert!((96..=103).contains(&steps));
    if cfg!(feature = "poll-depots") {
        assert!((11..=12).contains(&counts(g)[0]));
        assert_eq!(counts(g)[1], 0);
        assert_eq!(g.sim.deferred, u32::from(steps));
    } else {
        assert_eq!(counts(g), [steps - 8, 4]);
        assert_eq!(g.sim.deferred, 8);
    }
}

#[test]
fn delivery_after_restoring_the_initial_backlog() {
    let mut g = store(1024);
    for _ in 0..18 {
        g.tick(Input::default());
    }
    let mut loaded = Game::new(g.terrain);
    save::decode(&save::encode(&g, 1))
        .unwrap()
        .restore(&mut loaded);
    loaded.paused = false;
    for _ in 18..600 {
        g.tick(Input::default());
        loaded.tick(Input::default());
    }
    check_delivery(&loaded);
    assert!(save::encode(&g, 2) == save::encode(&loaded, 2));
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args.len() == 1 {
        for n in [0, 128, 256, 1024, 4090] {
            measure(n);
        }
        return;
    }
    let mut g = store(1024);
    let original = save::encode(&g, 1);
    if args.len() == 2 {
        std::fs::write(&args[1], original).unwrap();
        return;
    }
    assert!(std::fs::read(&args[1]).unwrap() == original);
    let saved = std::fs::read(&args[2]).unwrap();
    let after = save::decode(&saved).unwrap();
    assert!((580..=620).contains(&after.ticks));
    while g.ticks < after.ticks {
        g.tick(Input::default());
    }
    check_delivery(&g);
    assert!(save::encode(&g, 2) == saved);
    println!(
        "{} ticks, output {:?}, deferred {}, scheduled {}, {} bytes exact",
        g.ticks,
        counts(&g),
        g.sim.deferred,
        g.sim.sequence,
        saved.len()
    );
}
