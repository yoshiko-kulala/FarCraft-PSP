use farcraft::{
    depot::{CHEST, INTAKE},
    edit::Cell,
    fluid::{STREAM, WATER},
    input::Input,
    inventory::DIRECTIONS,
    play::Game,
    terrain::Terrain,
};

// A single source supplies an elbow, a two metre drop and a second
// elbow. The lip and the outlet cross different chunk boundaries.
const ROUTE: [Cell; 9] = [
    [13, 83, 14],
    [14, 83, 14],
    [15, 83, 14],
    [15, 83, 15],
    [15, 83, 16],
    [15, 82, 16],
    [15, 81, 16],
    [16, 81, 16],
    [17, 81, 16],
];

pub fn channel(swim: bool) -> Game {
    fixture(swim, false, false)
}

fn fixture(swim: bool, west: bool, north: bool) -> Game {
    let route = ROUTE.map(|[x, y, z]| {
        [
            if west { 15 - x } else { x },
            y,
            if north { 15 - z } else { z },
        ]
    });
    let mut g = Game::new(Terrain::islands(7));
    for &[x, y, z] in &route {
        if route.contains(&[x, y - 1, z]) {
            continue;
        }
        assert!(g.modify([x, y - 1, z], if x % 2 == 0 { 6 } else { 9 }));
        for [dx, _, dz] in DIRECTIONS {
            let wall = [x + dx, y, z + dz];
            if !route.contains(&wall) && g.block(wall) != 3 {
                assert!(g.modify(wall, 3));
            }
        }
    }
    let [x, _, z] = route[8];
    let face = if west { 3 } else { 1 };
    assert!(g.replace([x, 80, z], INTAKE, face));
    assert!(g.replace([x + DIRECTIONS[face as usize][0], 80, z], CHEST, face));
    g.player.base = [0, 0];
    g.player.pos = [
        if west { 0.5 } else { 15.5 },
        84.,
        if north { 2.5 } else { 13.5 },
    ];
    g.player.grounded = true;
    g.player.yaw = core::f32::consts::PI;
    g.player.pitch = -1.19;
    g.bag.creative = false;
    g.building = true;
    assert!(g.modify(route[0], WATER));
    for _ in 0..90 {
        g.tick(Input::default());
    }
    for (&p, level) in route[1..].iter().zip([6, 5, 4, 3, 3, 3, 2, 1]) {
        let n = g.sim.node(p).unwrap();
        assert_eq!((n.kind, n.level), (STREAM, level));
    }
    if swim {
        g.building = false;
        g.player.pos = [
            if west { 1.5 } else { 14.5 },
            83.,
            if north { 1.5 } else { 14.5 },
        ];
        g.player.yaw = 2.36;
        g.player.pitch = -0.77;
    }
    g
}

#[cfg(test)]
mod tests {
    use super::*;
    use farcraft::{
        dynamics::Body,
        life::ALLOY,
        wild::{species, KEEL, TUFT},
    };
    #[test]
    fn bend_swimmer() {
        let mut g = channel(true);
        let mut path = vec![g.player.xyz()];
        for _ in 0..270 {
            g.tick(Input::default());
            if path.last() != Some(&g.player.xyz()) {
                path.push(g.player.xyz());
            }
        }
        assert_eq!(g.player.impacts, 0);
        assert_eq!(path, ROUTE[1..], "{:?}", g.player);
    }

    #[test]
    fn bend_save_at_the_lip_and_underwater_in_all_directions() {
        use farcraft::save;
        for west in [false, true] {
            for north in [false, true] {
                let mut g = fixture(true, west, north);
                let mut reference = fixture(true, west, north);
                for t in 1..=270 {
                    g.tick(Input::default());
                    reference.tick(Input::default());
                    if matches!(t, 22 | 86 | 105 | 127 | 157) {
                        let bytes = save::encode(&g, 1);
                        save::decode(&bytes).unwrap().restore(&mut g);
                        g.paused = false;
                    }
                    assert_eq!(g.player.xyz(), reference.player.xyz());
                }
                assert_eq!(
                    g.player.xyz(),
                    [if west { -2 } else { 17 }, 81, if north { -1 } else { 16 }]
                );
                assert_eq!((g.life.hp, g.life.breath, g.player.impacts), (20, 100, 0));
                assert_eq!(save::encode(&g, 2), save::encode(&reference, 2));
            }
        }
    }

    #[test]
    fn bend_paddling_against_the_turn_can_return_to_the_source() {
        let mut g = channel(true);
        g.player.yaw = 0.;
        for _ in 0..23 {
            g.tick(Input::default());
        }
        assert_eq!(g.player.xyz(), ROUTE[2]);
        for _ in 0..75 {
            g.tick(Input {
                x: -127,
                ..Input::default()
            });
        }
        assert_eq!(g.player.xyz(), ROUTE[0]);
    }

    #[test]
    fn bend_transport() {
        for kind in [0, TUFT, KEEL] {
            let mob = kind != 0;
            let mut g = channel(false);
            if mob {
                assert!(g.sim.spawn(Body {
                    kind,
                    cell: ROUTE[1],
                    hp: species(kind).unwrap().hp,
                    wait: 60,
                    ..Default::default()
                }));
            } else {
                assert!(g.drop_stack(ROUTE[1], ALLOY, 3));
            }
            for &p in &ROUTE[2..] {
                for _ in 0..6 {
                    g.tick(Input::default());
                }
                assert_eq!(g.sim.active(g.player.base).next().unwrap().cell, p);
            }
            for _ in 0..60 {
                g.tick(Input::default());
            }
            let store = g.sim.node([18, 80, 16]).unwrap();
            if mob {
                assert_eq!(store.count, 0);
                assert_eq!(g.sim.active(g.player.base).next().unwrap().cell, ROUTE[8]);
            } else {
                assert_eq!((store.item, store.count), (ALLOY, 3));
                assert_eq!(g.sim.bodies, 0);
            }
        }
    }
}
