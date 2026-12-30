//! Two identical drops on an isolated survival save, with and without a spare.
use farcraft::{
    input::{Input, L, R, START},
    life::GUARD,
    play::Game,
    save,
    terrain::Terrain,
};
use std::{fs, io::Write};

fn fixture(spare: bool) -> Game {
    let mut g = Game::new(Terrain::islands(7));
    g.bag.creative = false;
    g.building = true;
    g.bag.bar[0] = GUARD;
    g.material = 0;
    g.life.food = 1; // Keep automatic healing out of the comparison.
    g.life.armor = 1;
    if spare {
        assert!(g.bag.add(GUARD, 1));
    }
    for y in [72, 82, 92] {
        assert!(g.modify([8, y, 8], 3));
    }
    g.player.pos = [8.5, 93., 8.5];
    g.player.pitch = -1.5;
    g.player.grounded = true;
    g
}

fn hold(g: &mut Game, keys: u16, ticks: usize) {
    for _ in 0..ticks {
        g.tick(Input {
            keys,
            ..Input::default()
        });
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Replay {
    Continuous,
    Checkpoint,
    Resume,
}

fn route(spare: bool, replay: Replay) -> Game {
    let initial = save::encode(&fixture(spare), 1);
    let mut g = Game::new(Terrain::classic(0));
    save::decode(&initial).unwrap().restore(&mut g);
    assert_eq!(save::encode(&g, 1), initial);
    hold(&mut g, START, 1);
    hold(&mut g, 0, 20);
    hold(&mut g, R, 6);
    hold(&mut g, 0, 24);
    assert_eq!(g.life.armor, 1);
    assert_eq!(g.bag.count(GUARD), u16::from(spare));
    for (index, y) in [82, 72].into_iter().enumerate() {
        assert_eq!(g.hit.unwrap().cell, [8, y + 10, 8]);
        hold(&mut g, L, 50);
        hold(&mut g, 0, 104);
        assert!(g.player.grounded);
        assert_eq!(g.player.xyz(), [8, y + 1, 8]);
        assert_eq!(g.bag.count(3), index as u16 + 1);
        assert_eq!(g.life.cooldown, 0);
        if index == 0 {
            assert_eq!((g.life.hp, g.life.armor), (16, 0));
            assert!(!g.life.equipped(GUARD));
            assert_eq!(g.bag.count(GUARD), u16::from(spare));
            if replay == Replay::Checkpoint {
                return g;
            }
            if replay == Replay::Resume {
                let bytes = save::encode(&g, 2);
                g = Game::new(Terrain::classic(0));
                save::decode(&bytes).unwrap().restore(&mut g);
                assert_eq!(save::encode(&g, 2), bytes);
                assert_eq!(g.life.armor, 0);
                assert_eq!(g.bag.count(GUARD), u16::from(spare));
                hold(&mut g, START, 1);
            }
            hold(&mut g, R, 6);
            hold(&mut g, 0, 30);
            assert_eq!(g.life.armor, if spare { 80 } else { 0 });
            assert_eq!(g.bag.count(GUARD), 0);
        }
    }
    assert_eq!(
        (g.life.hp, g.life.armor),
        if spare { (12, 73) } else { (9, 0) }
    );
    assert_eq!(g.life.equipped(GUARD), spare);
    g
}

fn main() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let [mode, stock, path] = args.as_slice() else {
        panic!("expected a replay mode, spare or empty, and an isolated save path")
    };
    let spare = match stock.as_str() {
        "spare" => true,
        "empty" => false,
        _ => panic!("invalid stock"),
    };
    match mode.as_str() {
        "--write" => fs::File::create_new(path)
            .unwrap()
            .write_all(&save::encode(&fixture(spare), 1))
            .unwrap(),
        "--check" | "--checkpoint" | "--resume" => {
            let (replay, sequence) = match mode.as_str() {
                "--checkpoint" => (Replay::Checkpoint, 2),
                "--resume" => (Replay::Resume, 3),
                _ => (Replay::Continuous, 2),
            };
            let bytes = fs::read(path).unwrap();
            let saved = save::decode(&bytes).unwrap();
            let mut g = route(spare, replay);
            assert_eq!(saved.sequence, sequence);
            assert_eq!(saved.terrain, g.terrain);
            assert!(saved.building && !saved.bag.creative && saved.player.grounded);
            assert_eq!(saved.player.xyz(), g.player.xyz());
            assert_eq!(saved.life, g.life);
            assert_eq!(saved.material, g.material);
            assert_eq!(saved.bag, g.bag);
            assert_eq!(saved.edits, g.edits);
            saved.restore(&mut g);
            assert_eq!(save::encode(&g, sequence), bytes);
            println!(
                "guard {stock} HP {} DEF {} ticks {}",
                g.life.hp, g.life.armor, g.ticks
            );
        }
        _ => panic!("invalid operation"),
    }
}

#[test]
fn the_last_point_protects_one_landing_and_the_spare_requires_a_press() {
    let spare = route(true, Replay::Continuous);
    let empty = route(false, Replay::Continuous);
    assert_eq!(spare.player.pos, empty.player.pos);
    assert_eq!(spare.edits, empty.edits);
    assert_eq!(spare.bag, empty.bag);
}

#[test]
fn resuming_after_the_guard_breaks_preserves_the_next_landing() {
    for spare in [false, true] {
        let one = route(spare, Replay::Continuous);
        let two = route(spare, Replay::Resume);
        assert_eq!(one.life, two.life);
        assert_eq!(one.bag, two.bag);
        assert_eq!(one.edits, two.edits);
        assert_eq!(one.player.pos, two.player.pos);
    }
}
