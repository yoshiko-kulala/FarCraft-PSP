//! Aim horizontally at a track. A block and a cart must have distinct previews.
use farcraft::{
    input::{Input, R, RIGHT},
    life::{Placement, BOOST, PICK, SEED},
    play::Game,
    rail::{CARGO, CART, RAIL},
    save,
    terrain::Terrain,
};
const TRACK: [i32; 3] = [15, 82, 3];

fn setup() -> Game {
    let mut g = Game::new(Terrain::islands(7));
    assert!(g.modify([15, 80, 6], 3));
    assert!(g.modify(TRACK, RAIL));
    g.player.pos = [15.5, 81., 6.5];
    g.player.yaw = 0.;
    g.player.pitch = 0.;
    g.player.grounded = true;
    g.bag.creative = false;
    g.building = true;
    g.bag.bar = [3, 7, SEED, BOOST, PICK, CART, CARGO, 8, 9];
    for id in [7, SEED, BOOST, PICK, CART, CARGO] {
        assert!(g.bag.add(id, 1));
    }
    g.pending.clear();
    g
}

fn select_and_place(g: &mut Game) {
    for (index, expected) in [
        Placement::Empty,
        Placement::Block([15, 82, 4]),
        Placement::NeedField,
        Placement::Supply,
        Placement::Personal,
        Placement::Vehicle([15, 83, 3]),
        Placement::Blocked,
    ]
    .into_iter()
    .enumerate()
    {
        g.tick(Input {
            keys: if index == 0 { 0 } else { RIGHT },
            ..Default::default()
        });
        g.tick(Input::default());
        let hit = g.hit.unwrap();
        assert_eq!(hit.cell, TRACK);
        assert_eq!(g.placement(hit, g.bag.bar[g.material]), expected);
        if !matches!(index, 1 | 4) {
            g.tick(Input {
                keys: R,
                ..Default::default()
            });
            g.tick(Input::default());
        }
    }
    assert_eq!(g.edit_count, 1);
    assert_eq!(g.cart_on(TRACK).unwrap().cell, [15, 83, 3]);
    assert_eq!(g.bag.count(CART), 0);
    for id in [7, SEED, BOOST, PICK, CARGO] {
        assert_eq!(g.bag.count(id), 1);
    }
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let mut g = setup();
    let initial = save::encode(&g, 1);
    if args.len() == 2 {
        std::fs::write(&args[1], initial).unwrap();
        return;
    }
    assert_eq!(std::fs::read(&args[1]).unwrap(), initial);
    let bytes = std::fs::read(&args[2]).unwrap();
    let state = save::decode(&bytes).unwrap();
    assert!((270..=400).contains(&state.ticks));
    select_and_place(&mut g);
    while g.ticks < state.ticks {
        g.tick(Input::default());
    }
    assert_eq!(save::encode(&g, 2), bytes);
    println!(
        "{} ticks, one cart above track, rejected actions consumed no stock",
        state.ticks
    );
}

#[test]
fn stock_and_side_aim_match_real_buttons() {
    select_and_place(&mut setup());
}
