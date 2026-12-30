//! Empty one of the three full outputs using the same UP press as in the game.
use super::*;
use farcraft::{input::UP, inventory::MAX_STACK};

const BINS: [[i32; 3]; 3] = [[5, 82, 12], [21, 82, 12], [37, 82, 12]];

fn stock(g: &Game) -> [u16; 3] {
    BINS.map(|p| {
        let n = g.sim.node(p).unwrap();
        assert_eq!(n.kind, CHEST);
        assert!(n.count == 0 || n.item == 12);
        n.count
    })
}

fn full(i: usize) -> Game {
    let mut g = start_lines(&[0, 16, 32]);
    // No stock injection. All three producers have to stop on their own.
    advance(&mut g, 4 * 3600);
    g.player.base = [i as i32, 0];
    g.player.pos = [5.5, 82., 15.5];
    g.player.yaw = 0.;
    g.player.pitch = -0.35;
    g.building = true;
    advance(&mut g, 6);
    assert_eq!(g.hit.map(|h| h.cell), Some(BINS[i]));
    assert_eq!(stock(&g), [MAX_STACK; 3]);
    assert_eq!(g.bag.count(12), 0);
    assert_eq!(g.total(12), 3000);
    g
}

fn operate(g: &mut Game, i: usize, ticks: u32) {
    assert!((690..=750).contains(&ticks));
    let start = chests(g);
    let mut middle = 0;
    let [x, y, z] = BINS[i];
    let rock = [x - 1, y, z - 2];
    let mut harvested = 0;
    for t in 0..ticks {
        if t == 63 {
            assert_eq!(g.hit.map(|h| h.cell), Some(BINS[i]));
            assert_eq!(stock(g), [MAX_STACK; 3]);
        }
        // Hold UP for several simulation steps, then try again with the bag full.
        let keys = if (63..81).contains(&t) || (303..309).contains(&t) {
            UP
        } else {
            0
        };
        let stone = g.block(rock) == 12;
        g.tick(Input {
            keys,
            ..Input::default()
        });
        if t == 63 {
            assert_eq!(stock(g)[i], 0);
            assert_eq!(g.total(12), 3000);
        }
        if t >= 63 {
            assert_eq!(g.bag.count(12), MAX_STACK);
        }
        if t == 303 {
            assert_eq!(stock(g)[i], middle);
        }
        if t == 302 {
            middle = stock(g)[i];
            assert!(middle > 0 && middle < MAX_STACK);
        }
        if t % 6 == 5 {
            harvested += usize::from(stone && g.block(rock) == 0);
            assert_eq!(g.total(12), 3000 + harvested);
            for (j, [x, y, z]) in BINS.into_iter().enumerate() {
                if j == i {
                    continue;
                }
                let port = g.sim.node([x - 1, y, z]).unwrap();
                assert_eq!((port.kind, port.item, port.count), (INTAKE, 12, 1));
                assert_eq!(g.sim.node([x, y, z]).unwrap().count, MAX_STACK);
            }
        }
    }
    let after = stock(g);
    assert!(after[i] > middle && after[i] < MAX_STACK);
    assert!(harvested > 0);
    let port = g.sim.node([x - 1, y, z]).unwrap();
    let stored = usize::from(MAX_STACK) * 3 + 2 + usize::from(after[i]) + usize::from(port.count);
    let travelling = g
        .sim
        .active(g.player.base)
        .filter(|n| n.kind == DROP && n.item == 12)
        .map(|n| n.count as usize)
        .sum::<usize>();
    assert_eq!(g.total(12), stored + travelling);
    assert_eq!(g.total(7), 240);
    let end = chests(g);
    assert!(end.iter().zip(start).all(|(&a, b)| a > b));
    assert!(!g.sim.blocked && g.sim.deferred == 0);
    println!(
        "bin {i} at {ticks} ticks, 999 -> 0 -> {middle} -> {}, bins {after:?}, basalt {} (+{harvested}), plume {start:?} -> {end:?}",
        after[i], g.total(12)
    );
}

pub(super) fn replay(args: &[String]) {
    let i = args[0].parse().unwrap();
    let mut g = full(i);
    let bytes = save::encode(&g, 1);
    if let Some(out) = args.get(2) {
        assert_eq!(std::fs::read(&args[1]).unwrap(), bytes);
        let saved = std::fs::read(out).unwrap();
        let state = save::decode(&saved).unwrap();
        assert_eq!(state.sequence, 2);
        let dt = state.ticks - g.ticks;
        operate(&mut g, i, dt);
        assert!(save::encode(&g, 2) == saved);
        println!("unload {i} {dt} ticks exact, {} bytes", saved.len());
    } else {
        std::fs::write(&args[1], bytes).unwrap();
    }
}

#[test]
fn resume_only_the_aimed_line_with_the_up_button() {
    for i in 0..3 {
        let mut g = full(i);
        let data = save::encode(&g, 1);
        save::decode(&data).unwrap().restore(&mut g);
        g.paused = false;
        operate(&mut g, i, 720);
    }
}
