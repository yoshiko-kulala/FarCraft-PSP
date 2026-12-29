//! Replay a full simulation with stacks and unsupported sand and gravel.
use farcraft::{
    depot::{yard, DROP},
    dynamics::{FALL, GRAVEL, MAX_BODIES},
    play::Game,
    save,
    terrain::Terrain,
};

fn load() -> Game {
    let mut g = Game::new(Terrain::islands(7));
    yard(&mut g, 96, false);
    for x in 0..16 {
        for z in 2..8 {
            let id = if x % 2 == 0 { 4 } else { GRAVEL };
            assert!(g.modify([x, 90, z], id));
        }
    }
    for _ in 0..6 {
        g.tick(Default::default());
    }
    assert_eq!(g.sim.bodies, MAX_BODIES);
    assert_eq!(
        g.sim
            .active(g.player.base)
            .filter(|b| b.kind == FALL)
            .count(),
        96
    );
    g.pending.clear();
    g
}

fn verify(g: &Game) {
    assert_eq!(g.sim.bodies, 96);
    let mut stacks = 0;
    for b in g.sim.active(g.player.base) {
        assert_eq!(b.kind, DROP);
        assert_eq!(b.cell[1], 82);
        stacks += usize::from(b.count);
    }
    assert_eq!(stacks, 192);
    for x in 0..16 {
        for z in 2..8 {
            assert_eq!(g.block([x, 82, z]), if x % 2 == 0 { 4 } else { GRAVEL });
            assert_eq!(g.block([x, 90, z]), 0);
        }
    }
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let mut g = load();
    let initial = save::encode(&g, 1);
    if args.len() == 2 {
        std::fs::write(&args[1], initial).unwrap();
        return;
    }
    let mut replay = Game::new(g.terrain);
    save::decode(&initial).unwrap().restore(&mut replay);
    assert!(replay.paused);
    replay.paused = false;
    let end = if args.len() == 3 {
        assert_eq!(initial, std::fs::read(&args[1]).unwrap());
        let bytes = std::fs::read(&args[2]).unwrap();
        let state = save::decode(&bytes).unwrap();
        assert!((210..=340).contains(&state.ticks));
        assert_eq!(state.sequence, 2);
        state.ticks
    } else {
        280
    };
    let totals: Vec<_> = (1..16).map(|m| g.total(m)).collect();
    while g.ticks < end {
        g.tick(Default::default());
        replay.tick(Default::default());
        if g.ticks % 6 == 0 {
            assert!((1..16).map(|m| g.total(m)).eq(totals.iter().copied()));
        }
    }
    verify(&g);
    let data = save::encode(&g, 2);
    assert_eq!(data, save::encode(&replay, 2));
    if args.len() == 3 {
        assert_eq!(data, std::fs::read(&args[2]).unwrap());
    }
    println!(
        "{} ticks, 192 items in 96 stacks, 96 settled blocks, {} bytes exact",
        g.ticks,
        data.len()
    );
}

#[test]
fn full_yard_survives_save_while_falling() {
    let mut g = load();
    let mut snapshot = Game::new(g.terrain);
    save::decode(&save::encode(&g, 1))
        .unwrap()
        .restore(&mut snapshot);
    assert!(snapshot.paused);
    snapshot.paused = false;
    for _ in 0..90 {
        g.tick(Default::default());
        snapshot.tick(Default::default());
        assert!(g.sim == snapshot.sim);
        assert_eq!(g.edits, snapshot.edits);
    }
    verify(&g);
}
