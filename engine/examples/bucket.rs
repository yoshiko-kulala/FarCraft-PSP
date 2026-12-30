//! Two ordinary launches per channel. Only the preparation grants alloy.
//! Crafting, filling, saving, loading and pouring use the normal controls.
use farcraft::{
    fluid::{LAVA, MOLTEN, STREAM, WATER},
    input::{Input, CROSS, R, SELECT, START, UP},
    inventory::{BUCKET, LAVA_BUCKET, WATER_BUCKET},
    life::ALLOY,
    play::Game,
    save,
    terrain::Terrain,
};

const SOURCE: [i32; 3] = [13, 81, 8];

fn channel(liquid: u8) -> Game {
    let mut g = Game::new(Terrain::islands(7));
    for x in 12..=20 {
        for z in 7..=9 {
            assert!(g.modify([x, 80, z], 3));
            if z != 8 || x == 12 || x == 20 {
                assert!(g.modify([x, 81, z], if x % 2 == 0 { 3 } else { 9 }));
            }
        }
    }
    g.player.base = [0, 0];
    g.player.pos = [13.5, 82., 9.5];
    g.player.grounded = true;
    g.player.yaw = 0.;
    g.player.pitch = -1.14;
    g.building = true;
    g.bag.creative = false;
    g.bag.bar[g.material] = 1;
    assert!(g.bag.add(ALLOY, 3));
    assert!(g.modify(SOURCE, liquid));
    for _ in 0..180 {
        g.tick(Input::default());
    }
    assert_eq!(g.hit.unwrap().cell, SOURCE);
    check_flow(&g, liquid);
    g
}

fn check_flow(g: &Game, liquid: u8) {
    let (flow, end) = match liquid {
        WATER => (STREAM, 19),
        LAVA => (MOLTEN, 16),
        0 => (0, 13),
        _ => unreachable!(),
    };
    assert_eq!(g.block(SOURCE), liquid);
    for x in 14..=19 {
        let p = [x, 81, 8];
        if x <= end {
            let n = g.sim.node(p).unwrap();
            assert_eq!((n.kind, n.level), (flow, (end + 1 - x) as u8));
        } else {
            assert_eq!(g.block(p), 0);
            assert!(g.sim.node(p).is_none());
        }
    }
}

fn replay(input: &[u8], liquid: u8, pour: bool, dt: u32, start: u32) -> Vec<u8> {
    let mut g = Game::new(Terrain::islands(7));
    save::decode(input).unwrap().restore(&mut g);
    g.paused = false;
    for tick in 0..dt {
        if !pour && tick == 32 {
            // A solo menu stops the world. CROSS closes it without advancing
            // time, and the next simulated tick releases that button.
            for key in [SELECT, 0, UP, 0, START, 0, CROSS] {
                g.tick(Input {
                    keys: key,
                    ..Input::default()
                });
            }
            assert!(!g.panel);
            assert_eq!(g.bag.count(BUCKET), 1);
        }
        let keys = if (start..start + 36).contains(&tick) {
            R
        } else {
            0
        };
        g.tick(Input {
            keys,
            ..Input::default()
        });
    }
    let filled = if liquid == WATER {
        WATER_BUCKET
    } else {
        LAVA_BUCKET
    };
    assert_eq!(g.bag.count(ALLOY), 0);
    assert_eq!(g.bag.count(liquid), 0);
    assert_eq!(g.bag.count(BUCKET), u16::from(pour));
    assert_eq!(g.bag.count(filled), u16::from(!pour));
    assert_eq!(g.bag.bar[g.material], if pour { BUCKET } else { filled });
    assert_eq!(g.edit_count, 1);
    assert_eq!(g.life.hp, 20);
    check_flow(&g, if pour { liquid } else { 0 });
    save::encode(&g, if pour { 3 } else { 2 })
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let liquid = match args[0].as_str() {
        "water" => WATER,
        "lava" => LAVA,
        _ => panic!("select water or lava"),
    };
    let original = save::encode(&channel(liquid), 1);
    assert_eq!(original[4], 2);
    if args.len() == 4 && args[1] == "--backup" {
        let filled = replay(&original, liquid, false, 204, 75);
        assert_eq!(filled[4], 3);
        for (path, bytes) in [(&args[2], original), (&args[3], filled)] {
            let mut file = std::fs::File::create_new(path).unwrap();
            std::io::Write::write_all(&mut file, &bytes).unwrap();
        }
        return;
    }
    if args.len() == 2 {
        let mut file = std::fs::File::create_new(&args[1]).unwrap();
        std::io::Write::write_all(&mut file, &original).unwrap();
        return;
    }
    assert_eq!(std::fs::read(&args[1]).unwrap(), original);
    let mut input = original;
    for (i, path) in args[2..].iter().enumerate() {
        assert!(i < 2);
        let output = std::fs::read(path).unwrap();
        assert_eq!(output[4], 3);
        let dt = save::decode(&output).unwrap().ticks - save::decode(&input).unwrap().ticks;
        let (ticks, press) = if i == 0 { (204, 75) } else { (276, 51) };
        assert!(dt.abs_diff(ticks) <= 6, "unexpected tick count {dt}");
        let matches = (press - 6..=press + 6)
            .filter(|&start| replay(&input, liquid, i == 1, dt, start) == output)
            .count();
        assert!(
            matches > 0,
            "complete save differs for {} stage {i}",
            args[0]
        );
        println!(
            "{} sequence={} ticks={dt} bytes={} matching starts={matches}",
            args[0],
            i + 2,
            output.len()
        );
        input = output;
    }
}
#[test]
fn two_channels_round_trip_across_a_held_shoulder_and_reload() {
    for liquid in [WATER, LAVA] {
        let original = save::encode(&channel(liquid), 1);
        let full = replay(&original, liquid, false, 204, 75);
        let empty = replay(&full, liquid, true, 276, 51);
        assert_eq!([original[4], full[4], empty[4]], [2, 3, 3]);
        assert_eq!(save::decode(&empty).unwrap().sequence, 3);
    }
}
