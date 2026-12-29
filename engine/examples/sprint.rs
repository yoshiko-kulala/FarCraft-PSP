//! Restore a survival sprint during the first charge and compare the
//! result to the same uninterrupted 60 Hz flight.
use farcraft::{
    input::{Input, R, TRIANGLE},
    life::{BOOST, SAIL},
    play::Game,
    save,
    terrain::Terrain,
};

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("mid-flight output path");
    if path == "--finish" || path == "--impact" {
        let bytes = std::fs::read(args.next().expect("creative save")).unwrap();
        let saved = save::decode(&bytes).unwrap();
        assert!(saved.bag.creative);
        assert_eq!(saved.sprint.burn, 0);
        if path == "--finish" {
            assert_eq!(saved.player.mode, farcraft::simulation::Mode::Glide);
            assert_eq!(saved.sprint.metres, 100);
            assert!((150..=300).contains(&saved.sprint.best));
            assert_eq!(saved.sprint.best, saved.sprint.elapsed);
        } else {
            assert_eq!(saved.player.mode, farcraft::simulation::Mode::Walk);
            assert_eq!(saved.sprint.elapsed, 0);
            assert_eq!(saved.sprint.best, 0);
            let initial = Game::new(saved.terrain).player;
            let [x, _, z] = saved.player.xyz();
            let [x0, _, z0] = initial.xyz();
            let distance2 = (x - x0).pow(2) + (z - z0).pow(2);
            assert!((10 * 10..100 * 100).contains(&distance2));
            println!("ground run stopped at ({x}, {z}), squared distance {distance2}");
        }
        println!(
            "{} at tick {}, {} m, {} ticks",
            path, saved.ticks, saved.sprint.metres, saved.sprint.best
        );
        return;
    }
    let mut g = Game::new(Terrain::islands(7));
    g.bag.creative = false;
    assert!(g.bag.add(SAIL, 1) && g.bag.add(BOOST, 2));
    g.player.pos[1] = 130.;
    g.player.yaw = 0.;
    g.player.pitch = 0.;
    g.paused = true;
    g.selected = 5;
    g.tick(Input {
        keys: TRIANGLE,
        ..Default::default()
    });
    for tick in 0..18 {
        g.tick(Input {
            keys: if tick == 0 { R } else { 0 },
            ..Default::default()
        });
    }
    assert_eq!(g.sprint.burn, 27);
    let mid = save::encode(&g, 1);
    let Some(finish) = args.next() else {
        std::fs::write(path, mid).unwrap();
        return;
    };
    assert_eq!(std::fs::read(path).unwrap(), mid);
    let bytes = std::fs::read(finish).unwrap();
    let result = save::decode(&bytes).unwrap();
    assert!((360..=540).contains(&result.ticks));
    for _ in g.ticks..result.ticks {
        g.tick(Input::default());
    }
    assert_eq!(g.sprint.metres, 100);
    assert_eq!(g.bag.count(BOOST), 1);
    assert_eq!(result.sprint, g.sprint);
    assert_eq!(result.player, g.player);
    assert_eq!(bytes, save::encode(&g, 2));
    println!(
        "{} ticks, best {} ticks, {} bytes exact",
        g.ticks,
        g.sprint.best,
        bytes.len()
    );
}
