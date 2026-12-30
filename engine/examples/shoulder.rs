//! Temporary two-player save for a boundary placement check. Use the same
//! button sequence on a blocked corner and on a clear corner 45 cm away.
use farcraft::{
    crew::{Client, Host},
    input::{Input, DOWN, R},
    life::Placement,
    play::Game,
    save,
    simulation::Mode,
    terrain::Terrain,
};
use std::{env, fs, io::Write};

fn main() {
    let mut args = env::args_os().skip(1).peekable();
    let clear = args.next_if(|v| v == "--clear").is_some();
    let mut g = Game::new(Terrain::islands(7));
    g.player.switch(Mode::Fly);
    g.player.base = [-1, -1];
    g.player.pos = [if clear { 15.45 } else { 15.9 }, 81.52, 15.9];
    g.player.yaw = 1.75;
    g.player.pitch = -0.465;
    assert!(g.modify([1, 83, 0], 3));
    let bytes = save::encode(&g, 1);
    save::decode(&bytes).unwrap().restore(&mut g);
    let mut view = Game::new(g.terrain);
    let mut host = Host::default();
    let mut guest = Client::default().with_bounds();
    for t in 0..90 {
        let keys = match t {
            20..=24 => DOWN,
            60..=64 => R,
            _ => 0,
        };
        let pad = Input {
            keys,
            ..Default::default()
        };
        let reply = host.reply(&mut g, 0, &guest.request(pad)).unwrap();
        guest.accept(&mut view, &reply).unwrap();
        if t == 55 {
            let hit = view.hit.unwrap();
            assert_eq!(hit.cell, [1, 83, 0]);
            assert_eq!(hit.adjacent, [0, 83, 0]);
            let check = view.placement(hit, view.bag.bar[view.material]);
            if clear {
                assert!(matches!(check, Placement::Block([0, 83, 0])));
            } else {
                assert!(matches!(check, Placement::Blocked));
            }
        }
        host.tick(&mut g, Input::default());
    }
    assert_eq!(g.edits.0.len(), 1 + usize::from(clear));
    assert_eq!(g.edits.0, view.edits.0);
    fs::File::create_new(args.next().unwrap())
        .unwrap()
        .write_all(&bytes)
        .unwrap();
}
