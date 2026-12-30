//! Prepare an ordinary survival save and check recovery after normal controller playback.
use farcraft::{life::CAMP, play::Game, save, terrain::Terrain};
fn main() {
    let args: Vec<_> = std::env::args().collect();
    let mut g = Game::new(Terrain::islands(7));
    let home = [8, 80, 7];
    if let Some(path) = args.get(2) {
        let bytes = std::fs::read(path).unwrap();
        save::decode(&bytes).unwrap().restore(&mut g);
        assert_eq!(g.life.deaths, 1);
        assert_eq!(g.life.home, home);
        assert_eq!(g.player.xyz(), [8, 81, 7]);
        assert_eq!(g.life.hp, 20);
        assert_eq!(g.bag.count(6), 18);
        assert_eq!(g.life.lost, [0; farcraft::inventory::ITEMS]);
        assert_eq!(g.life.grave, [0; 3]);
        assert_eq!(bytes, save::encode(&g, 2));
        println!("survival recovery verified at {} ticks", g.ticks);
        return;
    }
    g.bag.creative = false;
    assert!(g.bag.add(6, 18));
    for z in 5..10 {
        for x in 6..11 {
            let p = [x, 80, z];
            assert!(g.modify(p, if p == home { CAMP } else { 3 }));
        }
    }
    assert!(g.interact(home));
    g.player.pos = [9.5, 94., 7.5];
    g.player.grounded = false;
    g.player.pitch = -1.3;
    g.life.hp = 1;
    std::fs::write(&args[1], save::encode(&g, 1)).unwrap();
}
