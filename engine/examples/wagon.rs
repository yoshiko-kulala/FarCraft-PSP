//! A stationary siding, a feeding chest and a survival player.
//! Use normal controls to unload, recover and replace a cargo cart.
use farcraft::{
    depot::CHEST,
    edit::Hit,
    input::{Input, L, R, UP},
    inventory::{MAX_STACK, WATER_BUCKET},
    play::Game,
    rail::{CARGO, RAIL},
    save,
    terrain::Terrain,
};
const TRACK: [i32; 3] = [14, 80, 4];
const CEDAR: u8 = 6;

fn siding(item: u8, load: u16, stock: u16) -> Game {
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
    assert!(g.deposit([13, 80, 4], item, load));
    assert!(g.bag.add(item, stock));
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
    assert_eq!(g.total(item), usize::from(load + stock));
    let cart = g.cart_on(TRACK).unwrap();
    assert_eq!((cart.item, cart.count), (item, load));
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
    let cart = g.cart_on(TRACK).unwrap();
    let total = g.total(cart.item);
    let fits = total <= usize::from(MAX_STACK);
    operate(g, L);
    assert_eq!(g.sim.bodies, 1);
    operate(g, 0);
    operate(g, UP);
    assert_eq!(
        g.bag.count(cart.item),
        if fits {
            total as u16
        } else {
            total as u16 - cart.count
        }
    );
    operate(g, 0);
    for _ in 0..40 {
        operate(g, L);
    }
    assert_eq!(g.sim.bodies, usize::from(!fits));
    assert_eq!(g.bag.count(CARGO), u16::from(fits));
    assert_eq!(g.block(TRACK), RAIL);
    assert_eq!(g.total(cart.item), total);
    operate(g, 0);
    operate(g, R);
    assert_eq!(g.bag.count(CARGO), 0);
    assert_eq!(g.sim.bodies, 1);
    let end = g.cart_on(TRACK).unwrap();
    if fits {
        assert_eq!((end.item, end.count), (0, 0));
        assert_ne!(end.id, cart.id);
    } else {
        assert_eq!(
            (end.id, end.item, end.count),
            (cart.id, cart.item, cart.count)
        );
    }
    assert_eq!(g.total(cart.item), total);
}

fn main() {
    let mut args = std::env::args().skip(1).peekable();
    let mut g = match args.peek().map(String::as_str) {
        Some("--backup") => {
            args.next();
            // The wagon alone selects v3. Alter its count before encoding
            // so the second generation has a correct outer checksum.
            let mut v = siding(WATER_BUCKET, 64, 0);
            let first = save::encode(&v, 1);
            assert_eq!(first[4], 3);
            let repaired = save::encode(&v, 2);
            v.sim
                .regions
                .get_mut(&[0, 0])
                .unwrap()
                .bodies
                .values_mut()
                .next()
                .unwrap()
                .count = 65;
            let bad = save::encode(&v, 2);
            assert_eq!(save::decode(&bad).unwrap_err(), save::Error::Invalid);
            for bytes in [first, bad, repaired] {
                std::fs::write(args.next().unwrap(), bytes).unwrap();
            }
            return;
        }
        Some("--pail" | "--full") => {
            let full = args.next().unwrap() == "--full";
            siding(WATER_BUCKET, 64, MAX_STACK - 64 + u16::from(full))
        }
        _ => siding(CEDAR, 8, 0),
    };
    let start = save::encode(&g, 1);
    let Some(first) = args.next() else {
        recover(&mut g);
        return;
    };
    let Some(second) = args.next() else {
        std::fs::write(first, start).unwrap();
        return;
    };
    recover(&mut g);
    assert_eq!(start, std::fs::read(first).unwrap());
    let data = std::fs::read(second).unwrap();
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
        "wagon tick {}, cart load {}, water pails in pack {}, track intact, exact {} bytes",
        state.ticks,
        g.cart_on(TRACK).unwrap().count,
        g.bag.count(WATER_BUCKET),
        data.len()
    );
}

#[test]
fn hold_l_does_not_mine_the_track_under_a_recovered_cart() {
    recover(&mut siding(CEDAR, 8, 0));
}

#[test]
fn full_wagon_respects_the_last_inventory_slot_on_both_sides_of_a_reload() {
    use farcraft::inventory::{BUCKET, LAVA_BUCKET};
    for item in [BUCKET, WATER_BUCKET, LAVA_BUCKET] {
        for stock in [0, MAX_STACK - 64, MAX_STACK - 63] {
            let mut g = siding(item, 64, stock);
            let data = save::encode(&g, 1);
            assert_eq!(data[4], 3);
            let mut resumed = Game::new(g.terrain);
            save::decode(&data).unwrap().restore(&mut resumed);
            assert_eq!(data, save::encode(&resumed, 1));
            resumed.paused = false;
            operate(&mut resumed, 0);
            operate(&mut g, 0);
            recover(&mut resumed);
            recover(&mut g);
            assert_eq!(save::encode(&resumed, 2), save::encode(&g, 2));
        }
    }
}

#[test]
fn full_inventory_and_guests_cannot_remove_cargo_or_cart() {
    let mut g = siding(CEDAR, 8, 0);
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
