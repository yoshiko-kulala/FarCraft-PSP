//! Real controls in a small survival pool. The two shoulder buttons
//! are held together until the pause menu opens.
use farcraft::{
    fluid::WATER,
    input::{Input, L, R},
    play::Game,
    save,
    terrain::Terrain,
};
fn pool() -> Game {
    let mut g = Game::new(Terrain::islands(7));
    for x in 5..=11 {
        for z in 5..=11 {
            assert!(g.modify([x, 80, z], 3));
            for y in 81..=85 {
                let id = if x == 5 || x == 11 || z == 5 || z == 11 {
                    if y == 83 {
                        6
                    } else if x == 8 && z == 5 && y == 82 {
                        15
                    } else {
                        3
                    }
                } else {
                    WATER
                };
                assert!(g.modify([x, y, z], id));
            }
        }
    }
    g.player.pos = [8.5, 81., 8.5];
    g.player.yaw = 0.;
    g.player.pitch = 0.;
    g.player.grounded = true;
    g.building = true;
    g.bag.creative = false;
    g.life.breath = 35;
    assert!(g.bag.add(g.bag.bar[g.material], 4));
    g
}

fn play(g: &mut Game, ticks: u32, press: u32) {
    for t in 0..ticks {
        g.tick(Input {
            keys: if t >= press { L | R } else { 0 },
            ..Input::default()
        });
    }
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let g = pool();
    let initial = save::encode(&g, 1);
    let Some(path) = args.get(2) else {
        std::fs::write(&args[1], initial).unwrap();
        return;
    };
    assert_eq!(std::fs::read(&args[1]).unwrap(), initial);
    let bytes = std::fs::read(path).unwrap();
    let state = save::decode(&bytes).unwrap();
    let dt = state.ticks;
    assert_eq!(state.sequence, 2);
    assert!((260..=290).contains(&dt));
    let mut actual = Game::new(g.terrain);
    state.restore(&mut actual);
    println!(
        "swim dt={dt} eye_y={:.3} breath={} hp={} deaths={} building={}",
        actual.player.eye()[1],
        actual.life.breath,
        actual.life.hp,
        actual.life.deaths,
        actual.building
    );
    assert!((86.0..87.0).contains(&actual.player.eye()[1]));
    assert_eq!(
        (actual.life.breath, actual.life.hp, actual.life.deaths),
        (100, 20, 0)
    );
    assert!(actual.building && actual.edits == g.edits && actual.bag == g.bag);
    // Headless delivers button edges on a display boundary. Never vary
    // the end tick or accept a partial match of the serialized state.
    let mut hits = Vec::new();
    for press in 57..=63 {
        let mut sim = Game::new(g.terrain);
        save::decode(&initial).unwrap().restore(&mut sim);
        sim.paused = false;
        play(&mut sim, dt, press);
        if save::encode(&sim, 2) == bytes {
            hits.push(press);
        }
    }
    assert!(!hits.is_empty());
    println!(
        "swim full save match, {} bytes, compatible press ticks {hits:?}",
        bytes.len()
    );
}

#[test]
fn surface_then_resume_from_a_submerged_save() {
    let mut g = pool();
    let initial = g.bag.clone();
    let walls = g.edits.clone();
    play(&mut g, 75, 60);
    let bytes = save::encode(&g, 1);
    assert!(g.player.eye()[1] < 86.);
    save::decode(&bytes).unwrap().restore(&mut g);
    g.paused = false;
    play(&mut g, 190, 0);
    assert_eq!(g.life.breath, 100);
    assert_eq!(g.life.hp, 20);
    let surface = g.player.eye()[1];
    assert!((86.0..87.0).contains(&surface));
    for _ in 0..180 {
        play(&mut g, 1, 0);
        assert_eq!(g.player.eye()[1], surface);
        assert_eq!(g.life.breath, 100);
        assert!(!g.player.grounded);
    }
    play(&mut g, 45, 45);
    assert!(g.player.eye()[1] < 86.);
    assert!(g.life.breath < 100);
    assert_eq!(g.bag, initial);
    assert_eq!(g.edits, walls);
}
