//! A survival save where a delayed lava fall reaches the camp after respawn.
//! No controller automation is needed between loading the game and saving it.
use farcraft::{fluid::LAVA, input::Input, life::CAMP, play::Game, save, terrain::Terrain};
const HOME: [i32; 3] = [8, 80, 8];
fn island() -> Game {
    let mut g = Game::new(Terrain::islands(7));
    g.bag.creative = false;
    assert!(g.bag.add(6, 18));
    for z in 5..=11 {
        for x in 5..=11 {
            let p = [x, 80, z];
            assert!(g.modify(p, if p == HOME { CAMP } else { 3 }));
            if !matches!((x, z), (8, 8) | (9, 8)) {
                assert!(g.modify([x, 81, z], 3));
            }
        }
    }
    assert!(g.interact(HOME));
    assert!(g.modify([8, 95, 8], LAVA));
    g.player.pos = [9.5, 93., 8.5];
    g.player.grounded = false;
    g.player.pitch = -1.3;
    g.life.hp = 1;
    g
}
fn replay(ticks: u32) -> Game {
    let mut g = island();
    let mut recoveries = 0;
    for _ in 0..ticks {
        let before = g.bag.count(6);
        g.tick(Input::default());
        assert_eq!(g.total(6), 18);
        if before == 0 && g.bag.count(6) == 18 {
            recoveries += 1;
        }
    }
    println!(
        "{} ticks, deaths {}, recoveries {}, position {:?}, hp {}",
        g.ticks,
        g.life.deaths,
        recoveries,
        g.player.xyz(),
        g.life.hp
    );
    assert_eq!(g.life.deaths, 1);
    assert_eq!(recoveries, 1);
    assert_eq!(g.life.home, HOME);
    assert_eq!(g.life.hp, 20);
    assert_eq!(g.life.grave, [0; 3]);
    assert_eq!(g.life.lost, [0; farcraft::inventory::ITEMS]);
    assert_eq!(g.bag.count(6), 18);
    assert_eq!(g.player.xyz(), [8, 82, 7]);
    g
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    if let Some(path) = args.get(2) {
        let bytes = std::fs::read(path).unwrap();
        let mut g = island();
        save::decode(&bytes).unwrap().restore(&mut g);
        assert!((330..=600).contains(&g.ticks));
        assert_eq!(bytes, save::encode(&replay(g.ticks), 2));
    } else {
        replay(540);
        if let Some(path) = args.get(1) {
            std::fs::write(path, save::encode(&island(), 1)).unwrap();
        }
    }
}

#[test]
fn avoid_the_shaft_before_the_falling_lava_reaches_the_camp() {
    replay(900);
}

#[test]
fn a_solid_ceiling_stops_the_fall() {
    let mut g = island();
    assert!(g.modify([8, 83, 8], 3));
    // Enclose both the feet and the head. Flow on the roof could
    // otherwise drop over its edge and spread through the sides.
    assert!(g.modify([9, 81, 8], 3));
    for [x, z] in [[7, 8], [8, 7], [8, 9], [9, 8]] {
        assert!(g.modify([x, 82, z], 3));
    }
    for _ in 0..900 {
        g.tick(Input::default());
    }
    assert_eq!(g.life.deaths, 1);
    assert_eq!(g.player.xyz(), [8, 81, 8]);
    assert_eq!(g.life.hp, 20);
    assert!(farcraft::fluid::hot(g.block([8, 84, 8])));
}

#[test]
fn avoid_incoming_lava_before_the_remote_chunk_wakes() {
    for y in [81, 82] {
        let mut g = Game::new(Terrain::islands(7));
        g.bag.creative = false;
        let home = [-56, 80, 8];
        for z in 3..=13 {
            for x in -61..=-51 {
                let p = [x, 80, z];
                assert!(g.modify(p, if p == home { CAMP } else { 3 }));
            }
        }
        assert!(g.interact(home));
        if y == 82 {
            assert!(g.modify([-55, 81, 8], 3));
        }
        assert!(g.modify([-55, y, 8], LAVA));
        // The home chunk is asleep when damage occurs. The source has
        // not yet had a chance to spread to the feet or the head.
        g.hurt(20);
        for _ in 0..6 {
            g.tick(Input::default());
        }
        assert_eq!(g.life.deaths, 1);
        assert_eq!(g.block([-56, y, 8]), 0);
        let landing = g.player.xyz();
        assert_ne!(landing, [-56, 81, 8]);
        for _ in 0..900 {
            g.tick(Input::default());
        }
        assert!(farcraft::fluid::hot(g.block([-56, y, 8])));
        assert_eq!(g.player.xyz(), landing);
        assert_eq!(g.life.home, home);
        assert_eq!(g.life.deaths, 1);
        assert_eq!(g.life.hp, 20);
    }
}
