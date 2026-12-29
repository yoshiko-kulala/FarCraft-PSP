//! A stationary siding, a feeding chest and a survival player.
//! Use normal controls to unload, recover and replace a cargo cart.
use farcraft::{
    depot::CHEST,
    edit::Hit,
    input::{Input, L, R, UP},
    play::Game,
    rail::{CARGO, RAIL},
    save,
    terrain::Terrain,
};
const TRACK: [i32; 3] = [14, 80, 4];
const CEDAR: u8 = 6;

fn siding() -> Game {
    let mut g = Game::new(Terrain::islands(7));
    for z in 5..=7 {
        assert!(g.modify([14, 80, z], 3));
    }
    g.player.pos = [14.5, 81., 6.5];
    g.player.pitch = -0.67;
    g.player.grounded = true;
    g.building = true;
    g.bag.creative = false;
    g.bag.facing = 1;
    g.bag.bar[0] = CARGO;
    assert!(g.modify(TRACK, RAIL));
    assert!(g.modify([13, 80, 4], CHEST));
    assert!(g.deposit([13, 80, 4], CEDAR, 8));
    assert!(g.bag.add(CARGO, 1));
    assert!(g.build_action(
        Hit {
            cell: TRACK,
            adjacent: [14, 81, 4]
        },
        CARGO
    ));
    for _ in 0..6 {
        g.tick(Default::default());
    }
    assert_eq!(g.hit.unwrap().cell, TRACK);
    assert_eq!(g.bag.count(CARGO), 0);
    assert_eq!(g.total(CEDAR), 8);
    assert_eq!(g.sim.active([0, 0]).next().unwrap().count, 8);
    g.pending.clear();
    g
}
fn operate(g: &mut Game, keys: u16) {
    g.tick(Input {
        keys,
        ..Default::default()
    });
}

fn recover(g: &mut Game) {
    operate(g, L);
    assert_eq!(g.sim.bodies, 1);
    operate(g, 0);
    operate(g, UP);
    assert_eq!(g.bag.count(CEDAR), 8);
    operate(g, 0);
    for _ in 0..40 {
        operate(g, L);
    }
    assert_eq!(g.sim.bodies, 0);
    assert_eq!(g.bag.count(CARGO), 1);
    assert_eq!(g.block(TRACK), RAIL);
    assert_eq!(g.total(CEDAR), 8);
    operate(g, 0);
    operate(g, R);
    assert_eq!(g.bag.count(CARGO), 0);
    assert_eq!(g.sim.bodies, 1);
    assert_eq!(g.sim.active([0, 0]).next().unwrap().count, 0);
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let mut g = siding();
    let start = save::encode(&g, 1);
    if args.len() == 2 {
        std::fs::write(&args[1], start).unwrap();
        return;
    }
    recover(&mut g);
    if args.len() == 3 {
        assert_eq!(start, std::fs::read(&args[1]).unwrap());
        let data = std::fs::read(&args[2]).unwrap();
        let state = save::decode(&data).unwrap();
        assert_eq!(state.sequence, 2);
        assert!((210..=340).contains(&state.ticks));
        while g.ticks < state.ticks {
            g.tick(Default::default());
        }
        let expected = save::encode(&g, 2);
        assert_eq!(expected.len(), data.len());
        assert_eq!(expected.iter().zip(&data).position(|(x, y)| x != y), None);
        println!(
            "Cargo recovered, track intact and wagon replaced at tick {}",
            state.ticks
        );
    }
}

#[test]
fn hold_l_does_not_mine_the_track_under_a_recovered_cart() {
    recover(&mut siding());
}

#[test]
fn full_inventory_and_guests_cannot_remove_cargo_or_cart() {
    use farcraft::inventory::MAX_STACK;
    let mut g = siding();
    assert!(g.bag.add(CEDAR, MAX_STACK - 7));
    let before = g.sim.clone();
    operate(&mut g, UP);
    assert!(g.sim == before);
    assert_eq!(g.bag.count(CEDAR), MAX_STACK - 7);
    operate(&mut g, 0);
    assert!(g.bag.take(CEDAR, 1));
    g.visitor = true;
    assert!(!g.interact(TRACK));
    assert_eq!(g.bag.count(CEDAR), MAX_STACK - 8);
    g.visitor = false;
    assert!(g.interact(TRACK));
    assert_eq!(g.bag.count(CEDAR), MAX_STACK);
    assert!(g.bag.add(CARGO, MAX_STACK));
    operate(&mut g, L);
    assert_eq!(g.sim.bodies, 1);
    assert_eq!(g.bag.count(CARGO), MAX_STACK);
    operate(&mut g, 0);
    assert!(g.bag.take(CARGO, 1));
    g.visitor = true;
    operate(&mut g, L);
    assert_eq!(g.sim.bodies, 1);
    g.visitor = false;
    operate(&mut g, 0);
    operate(&mut g, L);
    assert_eq!(g.sim.bodies, 0);
    assert_eq!(g.bag.count(CARGO), MAX_STACK);
}
