//! A fresh survival island. Only controller input changes the game.
//! --route emits the same presses for the ordinary PBP in check_demo.py.
use farcraft::{
    depot::{CHEST, PIPE},
    input::*,
    life::{ALLOY, KILN},
    play::Game,
    save,
    terrain::Terrain,
};

struct Run {
    game: Game,
    emit: bool,
}

impl Run {
    fn hold(&mut self, keys: u16, ticks: u16, shot: &str) {
        if self.emit {
            println!("{keys} {ticks} {shot}");
        }
        for _ in 0..ticks {
            self.game.tick(Input {
                keys,
                ..Input::default()
            });
        }
        for _ in 0..7 {
            self.game.tick(Input::default());
        }
    }

    fn press(&mut self, buttons: &[u16]) {
        for &key in buttons {
            self.hold(key, 5, "");
        }
    }

    fn climb(&mut self, steps: i32) {
        for _ in 0..steps {
            let start = self.game.player.xyz()[1];
            self.hold(L | R, 10, "");
            self.hold(R, 5, if start == 20 { "step" } else { "" });
            self.hold(0, 9, "");
            assert!(self.game.player.grounded);
            assert_eq!(self.game.player.xyz()[1], start + 1);
        }
    }
}

fn workshop(g: &Game) {
    assert_eq!(g.terrain, Terrain::islands(8111));
    assert!(g.building && !g.bag.creative);
    assert_eq!(g.life.deaths, 0);
    for (z, kind, item, count) in [
        (4, CHEST, 0, 0),
        (5, KILN, 0, 0),
        (6, CHEST, 0, 0),
        (7, PIPE, ALLOY, 1),
    ] {
        let cell = [8, 21, z];
        let node = g.sim.node(cell).unwrap();
        assert_eq!(g.block(cell), kind);
        assert_eq!(
            (node.kind, node.face, node.item, node.count),
            (kind, 2, item, count)
        );
    }
}

fn play(emit: bool, checkpoint: Option<&str>) -> Game {
    let mut r = Run {
        game: Game::new(Terrain::islands(8111)),
        emit,
    };
    r.press(&[START, DOWN, TRIANGLE, START, DOWN]);
    assert!(r.game.building && !r.game.bag.creative);
    assert_eq!(r.game.bag.counts, [0; farcraft::inventory::ITEMS]);
    assert!(r.game.edits.0.is_empty());

    // Clear the trunk and part of the crown to the southwest.
    r.hold(SQUARE, 54, "");
    for (up, mine) in [(9, 30), (5, 30), (5, 55), (4, 60), (3, 80)] {
        r.hold(TRIANGLE, up, if up == 9 { "tree" } else { "" });
        r.hold(L, mine, "");
    }
    assert_eq!((r.game.bag.count(6), r.game.bag.count(7)), (5, 4));
    r.hold(CIRCLE, 54, "");
    r.hold(CROSS, 90, "");
    r.hold(L, 360, "");
    r.hold(0, 20, "");
    r.hold(TRIANGLE, 50, "");
    r.hold(L, 192, "tunnel");
    assert_eq!(r.game.player.xyz(), [8, 20, 8]);
    assert_eq!((r.game.bag.count(3), r.game.bag.count(12)), (9, 2));

    if checkpoint == Some("--tunnel") {
        return r.game;
    }

    // Build facing south so the far chest feeds the kiln towards us.
    r.press(&[SELECT, R, R, TRIANGLE, TRIANGLE]);
    r.hold(START, 5, "chests");
    r.press(&[START, CROSS, R, LEFT, SELECT, TRIANGLE]);
    r.hold(CROSS, 5, "basalt");
    r.press(&[
        CIRCLE, RIGHT, RIGHT, SELECT, SQUARE, R, R, R, LEFT, START, CROSS,
    ]);
    r.hold(R, 5, "kiln");
    r.press(&[LEFT, R]);
    r.hold(0, 136, "alloy");
    if checkpoint == Some("--alloy") {
        return r.game;
    }
    r.press(&[UP, SELECT, SQUARE, RIGHT, RIGHT]);
    assert_eq!(r.game.bag.count(ALLOY), 1);
    r.hold(START, 5, "craft");
    r.press(&[CROSS, R]);
    r.hold(0, 124, "pipe");
    workshop(&r.game);

    // Fill the shaft with the remaining slate, foliage, wood and earth.
    r.hold(CROSS, 65, "");
    r.press(&[RIGHT, RIGHT]);
    r.climb(3);
    r.press(&[RIGHT, RIGHT, RIGHT]);
    r.climb(4);
    r.press(&[LEFT]);
    r.climb(1);
    r.press(&[SELECT, UP, LEFT, CROSS]);
    r.climb(2);
    r.hold(TRIANGLE, 48, "");
    r.hold(0, 15, "surface");
    assert_eq!(r.game.edit_count, 37);
    assert_eq!(r.game.player.xyz(), [8, 30, 8]);
    assert_eq!(r.game.bag.count(1), 1);
    assert_eq!(r.game.bag.counts.iter().copied().sum::<u16>(), 1);
    workshop(&r.game);
    r.game
}

fn check(bytes: &[u8], expected: &Game) {
    let mut g = Game::new(Terrain::islands(7));
    save::decode(bytes).unwrap().restore(&mut g);
    assert_eq!(save::encode(&g, 1), bytes);
    workshop(&g);
    assert_eq!(g.player.xyz(), expected.player.xyz());
    assert!(g.player.grounded);
    assert_eq!(g.bag, expected.bag);
    assert_eq!(g.edits, expected.edits);
}

fn main() {
    let arg = std::env::args().nth(1);
    if matches!(arg.as_deref(), Some("--tunnel" | "--alloy")) {
        use std::io::Write;
        let game = play(false, arg.as_deref());
        let bytes = save::encode(&game, 1);
        let mut loaded = Game::new(Terrain::islands(7));
        save::decode(&bytes).unwrap().restore(&mut loaded);
        assert_eq!(save::encode(&loaded, 1), bytes);
        let mut out = std::fs::File::create_new(std::env::args().nth(2).unwrap()).unwrap();
        out.write_all(&bytes).unwrap();
        println!(
            "{} {:?} {} {}",
            game.ticks,
            game.player.eye(),
            game.player.yaw,
            game.player.pitch
        );
        return;
    }
    let expected = play(arg.as_deref() == Some("--route"), None);
    check(&save::encode(&expected, 1), &expected);
    if let Some(path) = arg.filter(|s| s != "--route") {
        check(&std::fs::read(path).unwrap(), &expected);
        println!(
            "Restored matching island, pack, two chests, kiln, loaded pipe and surface position"
        );
    }
}

#[test]
fn harvest_refine_transport_and_return() {
    let g = play(false, None);
    check(&save::encode(&g, 1), &g);
}
