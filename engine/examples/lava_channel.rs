//! Wake a dormant lava source across a chunk boundary on return to camp.
use farcraft::{
    fluid::{hot, LAVA},
    input::{Input, START},
    life::CAMP,
    play::Game,
    save,
    terrain::Terrain,
};
use std::{fs, io::Write};
const HOME: [i32; 3] = [-49, 80, 8];
const FEET: [i32; 3] = [-49, 81, 8];
fn channel(dx: i32, dz: i32, h: i32) -> Game {
    let mut g = Game::new(Terrain::islands(7));
    g.bag.creative = false;
    assert!(g.bag.add(6, 18));
    for z in 1..=15 {
        for x in -56..=-42 {
            let p = [x, 80, z];
            assert!(g.modify(p, if p == HOME { CAMP } else { 3 }));
            if h == 82 && p != HOME {
                assert!(g.modify([x, 81, z], 3));
            }
        }
    }
    assert!(g.interact(HOME));
    assert!(g.modify([HOME[0] + dx, h, HOME[2] + dz], LAVA));
    // The player will die in a separate pool four chunks away.
    assert!(g.modify([8, 80, 8], 3));
    assert!(g.modify([8, 81, 8], LAVA));
    g.player.pos = [8.5, 81., 8.5];
    g.player.grounded = true;
    g.life.hp = 1;
    g
}
fn replay(initial: Game, ticks: u32, flood: bool) -> Game {
    let bytes = save::encode(&initial, 1);
    let mut g = Game::new(Terrain::classic(0));
    save::decode(&bytes).unwrap().restore(&mut g);
    assert_eq!(bytes, save::encode(&g, 1));
    let mut first = None;
    let mut hit = None;
    g.tick(Input {
        keys: START,
        ..Input::default()
    });
    for _ in g.ticks..ticks {
        g.tick(Input::default());
        if g.life.deaths > 0 {
            first.get_or_insert(g.player.xyz());
        }
        if hot(g.block(FEET)) {
            hit.get_or_insert(g.ticks);
        }
        assert_eq!(g.total(6), 18);
    }
    assert_eq!(g.ticks, ticks);
    println!(
        "{} ticks, deaths {}, first {:?}, final {:?}, flow {:?}, HP {}, lost {}",
        g.ticks,
        g.life.deaths,
        first,
        g.player.xyz(),
        hit,
        g.life.hp,
        g.life.lost[6]
    );
    assert_eq!(g.life.deaths, 1);
    assert_eq!(g.life.home, HOME);
    assert_eq!(g.life.grave, [8, 81, 8]);
    assert_eq!(g.life.lost[6], 18);
    assert_eq!(g.life.hp, 20);
    assert_eq!(hit.is_some(), flood);
    let landing = first.unwrap();
    assert_eq!(landing == FEET, !flood);
    assert_eq!(g.player.xyz(), landing);
    g
}
fn main() {
    let mut options = std::env::args_os().skip(1).peekable();
    let stairs = options.next_if(|arg| arg == "--stairs").is_some();
    let args: Vec<_> = options.collect();
    let island = if stairs {
        cascade(3, 0, 3)
    } else {
        channel(2, 1, 81)
    };
    if let Some(path) = args.get(1) {
        let bytes = fs::read(path).unwrap();
        let mut g = Game::new(Terrain::classic(0));
        save::decode(&bytes).unwrap().restore(&mut g);
        assert!((230..=360).contains(&g.ticks));
        println!(
            "saved {} ticks, deaths {}, position {:?}, HP {}, lost {}",
            g.ticks,
            g.life.deaths,
            g.player.xyz(),
            g.life.hp,
            g.life.lost[6]
        );
        let expected = replay(island, g.ticks, true);
        assert_eq!(bytes, save::encode(&expected, 2));
    } else if let Some(path) = args.first() {
        fs::File::create_new(path)
            .unwrap()
            .write_all(&save::encode(&island, 1))
            .unwrap();
    } else {
        replay(island, 900, true);
    }
}
#[test]
fn sleeping_flow_can_reach_feet_or_head_in_three_steps() {
    for h in [81, 82] {
        for (dx, dz) in [(2, 0), (1, 1), (2, 1), (3, 0), (-2, -1), (0, -3), (4, 0)] {
            replay(channel(dx, dz, h), 900, dx.abs() + dz.abs() <= 3);
        }
    }
}
#[test]
fn an_open_path_matters_more_than_proximity() {
    let mut blocked = channel(2, 0, 81);
    assert!(blocked.modify([-48, 81, 8], 3));
    replay(blocked, 900, false);
    let mut pit = channel(2, 0, 81);
    assert!(pit.modify([-48, 80, 8], 0));
    replay(pit, 900, false);
    let mut turn = channel(2, 1, 81);
    assert!(turn.modify([-48, 81, 8], 3));
    replay(turn, 900, true);
}

fn cascade(dx: i32, dz: i32, layers: i32) -> Game {
    let mut g = channel(dx, dz, 84);
    let [x, _, z] = HOME;
    if layers > 0 {
        assert!(g.modify([x + dx, 83, z + dz], 3));
    }
    if layers > 1 {
        assert!(g.modify([x + 2, 82, z], 3));
    }
    if layers > 2 {
        assert!(g.modify([x + 1, 81, z], 3));
    }
    g
}
#[test]
fn molten_stream_can_turn_back_under_a_short_overhang() {
    replay(cascade(0, 0, 1), 900, true);
    let mut roof = cascade(0, 0, 1);
    for d in farcraft::inventory::DIRECTIONS {
        assert!(roof.modify([HOME[0] + d[0], 83, HOME[2] + d[2]], 3));
    }
    replay(roof, 900, false);
}

#[test]
fn lava_spreads_again_after_falling() {
    for steps in 0..=3 {
        replay(cascade(3, 0, steps), 900, true);
    }
    replay(cascade(2, 1, 1), 900, true);
    replay(cascade(4, 0, 1), 900, false);
    let mut wall = cascade(3, 0, 1);
    for h in 81..=84 {
        assert!(wall.modify([-47, h, 8], 3));
    }
    replay(wall, 900, false);
}
