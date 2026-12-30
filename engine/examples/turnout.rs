//! A timed turnout under the crosshair, with the north exit one level
//! below the switch and the east exit one level above it.
use farcraft::{
    play::Game,
    pulse::CLOCK,
    rail::{CARGO, CART, RAIL, SWITCH},
    save,
    terrain::Terrain,
};

const FORK: [i32; 3] = [14, 80, 4];

fn turnout(passenger: bool) -> Game {
    let mut g = Game::new(Terrain::islands(7));
    for z in 5..=7 {
        assert!(g.modify([14, 80, z], 3));
    }
    g.player.pos = [14.5, 81., 6.5];
    g.player.pitch = -0.67;
    g.player.grounded = true;
    g.building = true;
    g.bag.facing = 1;
    assert!(g.modify(FORK, SWITCH));
    for p in [
        [15, 81, 4],
        [16, 81, 4],
        [14, 79, 3],
        [14, 79, 2],
        [13, 80, 4],
    ] {
        assert!(g.modify(p, RAIL));
    }
    let source = [14, 79, 4];
    assert!(g.modify(source, CLOCK));
    g.sim.change(source, |n| n.setting = 7);
    g.bag.facing = 0;
    g.bag.bar[0] = CARGO;
    if passenger {
        // Both selected exits have room for the cart but not the rider's head.
        // The clock switches direction while the passenger stays seated.
        assert!(g.modify([14, 81, 3], 3));
        assert!(g.modify([15, 83, 4], 3));
        assert!(g.launch_cart(FORK, CART));
        assert!(g.board(FORK));
        g.player.yaw = core::f32::consts::PI;
        g.player.pitch = 0.;
    }
    g.pending.clear();
    g
}

fn check(g: &mut Game, ticks: u32, passenger: bool) {
    let mut seen = [false; 2];
    for _ in 0..ticks {
        g.tick(Default::default());
        let preview = if passenger {
            assert_eq!(g.player.xyz(), [14, 81, 4]);
            g.rider_junction().unwrap()
        } else {
            assert_eq!(g.hit.unwrap().cell, FORK);
            g.junction(FORK).unwrap()
        };
        assert_eq!(preview.exits, [Some(-1), Some(1), None, Some(0)]);
        assert_eq!(preview.blocked, passenger);
        let d = u8::from(preview.power > 0);
        assert_eq!(preview.chosen, Some(d));
        seen[d as usize] = true;
    }
    assert_eq!(seen, [true, true]);
}

fn main() {
    let mut args = std::env::args().skip(1).peekable();
    let passenger = args.next_if(|a| a == "--passenger").is_some();
    let first = args.next().unwrap();
    let mut g = turnout(passenger);
    let bytes = save::encode(&g, 1);
    if let Some(path) = args.next() {
        assert!(std::fs::read(first).unwrap() == bytes);
        let next = std::fs::read(path).unwrap();
        let s = save::decode(&next).unwrap();
        assert!((240..=320).contains(&s.ticks));
        check(&mut g, s.ticks, passenger);
        assert!(save::encode(&g, 2) == next);
        println!(
            "{} ticks, turnout toggled, {} bytes exact",
            g.ticks,
            next.len()
        );
    } else {
        std::fs::write(first, bytes).unwrap();
    }
}

#[test]
fn two_periods_after_loading() {
    for passenger in [false, true] {
        let mut g = turnout(passenger);
        let bytes = save::encode(&g, 1);
        save::decode(&bytes).unwrap().restore(&mut g);
        g.paused = false;
        check(&mut g, 240, passenger);
    }
}
