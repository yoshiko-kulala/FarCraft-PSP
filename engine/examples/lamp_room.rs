//! Compare the normal PBP's two floor removals with the host simulation.
use farcraft::{
    benchmark,
    input::{Input, L},
    light::PEARL,
    play::Game,
    save,
    terrain::Terrain,
};

fn room() -> Game {
    let mut g = Game::new(Terrain::islands(7));
    benchmark::workshop(&mut g);
    g.building = true;
    g
}

fn replay(g: &mut Game, ticks: u32) {
    assert!((60..=300).contains(&ticks));
    for tick in 0..ticks {
        g.tick(Input {
            keys: if matches!(tick, 20 | 50) { L } else { 0 },
            ..Default::default()
        });
    }
    assert_eq!(g.edit_count, 2);
    assert_eq!(g.edits.0.len(), 638);
    assert_eq!(g.edits.0.iter().filter(|c| c.material == PEARL).count(), 32);
}

fn main() {
    let mut args = std::env::args().skip(1);
    let original = args.next().unwrap();
    let mut game = room();
    let first = save::encode(&game, 1);
    if let Some(next) = args.next() {
        assert!(
            std::fs::read(original).unwrap() == first,
            "initial room changed"
        );
        let actual = std::fs::read(next).unwrap();
        let loaded = save::decode(&actual).unwrap();
        replay(&mut game, loaded.ticks);
        assert!(save::encode(&game, 2) == actual, "workshop differs");
        println!(
            "{} ticks, 32 lamps, {} bytes exact",
            game.ticks,
            actual.len()
        );
    } else {
        std::fs::write(original, first).unwrap();
    }
}

#[test]
fn same_workshop_after_loading() {
    let mut g = room();
    let data = save::encode(&g, 1);
    let mut loaded = Game::new(Terrain::classic(7));
    save::decode(&data).unwrap().restore(&mut loaded);
    assert!(loaded.paused);
    loaded.paused = false;
    replay(&mut g, 119);
    replay(&mut loaded, 119);
    assert_eq!(save::encode(&g, 2), save::encode(&loaded, 2));
}
