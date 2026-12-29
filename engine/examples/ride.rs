//! Ordinary island save. Board at the platform, look around on a moving
//! cart, then verify the saved seat and the camera after reloading.
use farcraft::{
    input::{Input, CIRCLE, TRIANGLE, UP},
    play::Game,
    rail::{CARGO, CART, RAIL},
    save,
    terrain::Terrain,
};

fn check_freight(g: &Game) {
    for (x, expected) in [(12, (6, 8)), (16, (0, 0))] {
        let wagon = g
            .sim
            .active(g.player.base)
            .find(|b| b.cell == [x, 81, 2])
            .unwrap();
        assert_eq!(wagon.kind, farcraft::rail::HAUL);
        assert_eq!((wagon.item, wagon.count), expected);
    }
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let mut g = Game::new(Terrain::islands(7));
    if let Some(file) = args.get(2) {
        let data = std::fs::read(file).unwrap();
        save::decode(&data).unwrap().restore(&mut g);
        check_freight(&g);
        let seated = g.rider().unwrap();
        assert_eq!(g.player.xyz(), seated.cell);
        assert_eq!(g.player.base[0], 1);
        assert_eq!(seated.cell[1..], [81, 4]);
        assert!(g.player.yaw > 0.45 && g.player.pitch > -0.45);
        assert_eq!(data, save::encode(&g, 2));
        if let Some(path) = args.get(3) {
            let old = g.player;
            let data = std::fs::read(path).unwrap();
            save::decode(&data).unwrap().restore(&mut g);
            assert!(g.rider().is_none());
            assert_eq!(g.player.yaw, old.yaw);
            assert_eq!(g.player.pitch, old.pitch);
            assert_eq!(g.player.pos[1], 81.);
            assert_eq!(g.sim.bodies, 3);
            check_freight(&g);
            assert_eq!(data, save::encode(&g, 3));
            println!(
                "Dismounted at {:?} after restoring the ride",
                g.player.xyz()
            );
        } else {
            println!(
                "Seated at {:?} yaw {:.2} pitch {:.2} tick {}",
                seated.cell, g.player.yaw, g.player.pitch, g.ticks
            );
        }
        return;
    }
    for x in 14..=47 {
        assert!(g.modify([x, 80, 4], RAIL));
    }
    for z in [5, 6, 7] {
        assert!(g.modify([14, 80, z], 3));
    }
    g.player.pos = [14.5, 81., 6.5];
    g.player.pitch = -0.67;
    g.player.grounded = true;
    g.bag.facing = 1;
    g.building = true;
    assert!(g.launch_cart([14, 80, 4], CART));
    // A stationary first second gives the player time to board.
    g.sim
        .regions
        .get_mut(&[0, 0])
        .unwrap()
        .bodies
        .values_mut()
        .next()
        .unwrap()
        .wait = 10;
    for (x, count) in [(12, 8), (16, 0)] {
        let siding = [x, 80, 2];
        assert!(g.modify(siding, RAIL));
        assert!(g.launch_cart(siding, CARGO));
        if count != 0 {
            let b = g
                .sim
                .regions
                .get_mut(&[0, 0])
                .unwrap()
                .bodies
                .values_mut()
                .find(|v| v.cell == [x, 81, 2])
                .unwrap();
            b.count = count;
            b.item = 6;
        }
    }
    let data = save::encode(&g, 1);
    for tick in 0..190 {
        let keys = match tick {
            24 => UP,
            48..=73 => CIRCLE | TRIANGLE,
            _ => 0,
        };
        g.tick(Input {
            keys,
            ..Default::default()
        });
    }
    assert_eq!(g.rider().unwrap().cell, g.player.xyz());
    assert_eq!(g.player.base[0], 1);
    assert!(g.player.yaw > 0.45);
    std::fs::write(&args[1], data).unwrap();
}
