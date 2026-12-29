//! Verify the inventory, gear and one-press food in an ordinary saved game.
use farcraft::{
    life::{ALLOY, GUARD, PICK, RATION},
    play::Game,
    save,
    terrain::Terrain,
};
fn main() {
    let args: Vec<_> = std::env::args().collect();
    let mut g = Game::new(Terrain::islands(7));
    if let Some(path) = args.get(2) {
        let bytes = std::fs::read(path).unwrap();
        save::decode(&bytes).unwrap().restore(&mut g);
        assert_eq!(bytes, save::encode(&g, 2));
        assert!(g.building && !g.bag.creative);
        assert_eq!(g.player.pitch, 1.3);
        assert_eq!((g.life.wear, g.life.armor, g.life.food), (64, 80, 7));
        assert_eq!(g.bag.count(RATION), 1);
        for id in [3, 6, ALLOY, PICK, GUARD] {
            assert_eq!(g.bag.count(id), 0);
        }
        println!(
            "Equipped pick and guard, used one ration, restored at {} ticks",
            g.ticks
        );
        return;
    }
    g.bag.creative = false;
    g.building = true;
    g.bag.bar[..3].copy_from_slice(&[PICK, GUARD, RATION]);
    g.material = 0;
    for (m, n) in [(3, 2), (6, 3), (ALLOY, 2), (RATION, 2)] {
        assert!(g.bag.add(m, n));
    }
    assert!(g.modify([8, 80, 8], 3));
    g.player.pos = [8.5, 81., 8.5];
    g.player.pitch = 1.3;
    g.player.grounded = true;
    g.life.food = 1;
    std::fs::write(&args[1], save::encode(&g, 1)).unwrap();
}
