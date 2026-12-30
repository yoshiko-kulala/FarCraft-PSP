//! Resume a survival camp under a contained 18 x 18 pool. The whole
//! local collision tile including its one-cell border is under lava.
use farcraft::{
    fluid::{hot, LAVA},
    input::{Input, START},
    life::CAMP,
    play::Game,
    save,
    terrain::Terrain,
};
use std::{fs, io::Write};

const HOME: [i32; 3] = [8, 80, 8];

fn basin() -> Game {
    let mut g = Game::new(Terrain::islands(7));
    g.bag.creative = false;
    assert!(g.bag.add(6, 18));
    for z in -5..=20 {
        for x in -5..=20 {
            let p = [x, 80, z];
            assert!(g.modify(p, if p == HOME { CAMP } else { 3 }));
        }
    }
    assert!(g.interact(HOME));
    for z in -2..=17 {
        for x in -2..=17 {
            let wall = x == -2 || x == 17 || z == -2 || z == 17;
            assert!(g.modify([x, 81, z], if wall { 3 } else { LAVA }));
        }
    }
    g.player.pos = [8.5, 81., 8.5];
    g.player.grounded = true;
    g.life.hp = 1;
    g
}

fn replay(ticks: u32) -> Game {
    let data = save::encode(&basin(), 1);
    let mut g = Game::new(Terrain::classic(0));
    save::decode(&data).unwrap().restore(&mut g);
    assert_eq!(data, save::encode(&g, 1));
    g.tick(Input {
        keys: START,
        ..Input::default()
    });
    while g.ticks < ticks {
        g.tick(Input::default());
        if g.life.deaths > 0 {
            let [x, y, z] = g.player.xyz();
            assert!(
                !hot(g.block([x, y - 1, z])) && !hot(g.block([x, y, z])),
                "respawned into lava at {:?}",
                g.player.xyz()
            );
        }
    }
    check(&g);
    g
}

fn check(g: &Game) {
    assert_eq!(g.life.deaths, 1);
    assert_eq!(g.life.hp, 20);
    assert_eq!(g.life.home, HOME);
    assert_eq!(g.life.grave, [8, 81, 8]);
    assert_eq!(g.life.lost[6], 18);
    assert_eq!(g.bag.count(6), 0);
    assert_eq!(g.total(6), 18);
    assert_eq!(g.player.xyz(), [20, 81, 8]);
    assert!(g.player.grounded);
}

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if let Some(path) = args.get(1) {
        let bytes = fs::read(path).unwrap();
        let mut g = Game::new(Terrain::classic(0));
        save::decode(&bytes).unwrap().restore(&mut g);
        println!(
            "{} ticks, deaths {}, position {:?}, HP {}, lost {}",
            g.ticks,
            g.life.deaths,
            g.player.xyz(),
            g.life.hp,
            g.life.lost[6]
        );
        assert!((230..=360).contains(&g.ticks));
        check(&g);
        assert_eq!(bytes, save::encode(&replay(g.ticks), 2));
    } else if let Some(path) = args.first() {
        fs::File::create_new(path)
            .unwrap()
            .write_all(&save::encode(&basin(), 1))
            .unwrap();
    } else {
        replay(900);
    }
}

#[test]
fn leave_a_completely_flooded_tile_without_duplicating_lost_items() {
    replay(900);
}

#[test]
fn recover_the_grave_once_after_clearing_the_basin() {
    let mut g = replay(300);
    // Clear the test basin, including a gap in the east wall, then
    // return to the original grave using the normal movement controls.
    for z in -1..=16 {
        for x in -1..=16 {
            assert!(g.modify([x, 81, z], 0));
        }
    }
    assert!(g.modify([17, 81, 8], 0));
    for _ in 0..150 {
        g.tick(Input {
            x: -127,
            ..Input::default()
        });
        assert_eq!(g.total(6), 18);
    }
    for _ in 0..60 {
        g.tick(Input::default());
    }
    assert_eq!(g.player.xyz(), [8, 81, 8]);
    assert_eq!(g.bag.count(6), 18);
    assert_eq!(g.life.lost[6], 0);
    assert_eq!(g.life.grave, [0; 3]);
    assert_eq!(g.life.deaths, 1);
    let bytes = save::encode(&g, 3);
    save::decode(&bytes).unwrap().restore(&mut g);
    assert_eq!(g.bag.count(6), 18);
    assert_eq!(g.total(6), 18);
    assert_eq!(save::encode(&g, 3), bytes);
}
