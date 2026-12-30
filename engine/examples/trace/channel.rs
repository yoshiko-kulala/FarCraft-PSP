use farcraft::{
    fluid::{STREAM, WATER},
    input::Input,
    play::Game,
    terrain::Terrain,
};

pub fn channel(west: bool) -> Game {
    let mut g = Game::new(Terrain::islands(7));
    for x in 12..=20 {
        for z in 7..=9 {
            assert!(g.modify([x, 80, z], 3));
            if z != 8 || x == 12 || x == 20 {
                assert!(g.modify([x, 81, z], if x % 2 == 0 { 6 } else { 9 }));
                if x % 2 == 0 {
                    assert!(g.modify([x, 82, z], 3));
                }
            }
        }
    }
    g.player.base = [0, 0];
    g.player.pos = [12.5, 83., 8.5];
    g.player.grounded = true;
    g.bag.creative = false;
    g.building = false;
    let along = |x| if west { 32 - x } else { x };
    assert!(g.modify([along(13), 81, 8], WATER));
    for _ in 0..90 {
        g.tick(Input::default());
    }
    for x in 14..=19 {
        let n = g.sim.node([along(x), 81, 8]).unwrap();
        assert_eq!((n.kind, n.level), (STREAM, (20 - x) as u8));
    }
    g.player.pos = [14.5, 81., 8.5];
    g.player.yaw = 1.16;
    g.player.pitch = -0.59;
    g
}
