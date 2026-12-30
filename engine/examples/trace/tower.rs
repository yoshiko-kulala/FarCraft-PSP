//! Emit the independent PC reference. Never embed the expected results.
use farcraft::{
    input::Input,
    life::{GRAIN, PLUME},
    play::Game,
    save,
};

// Host-only comparison output. Never overwrite an existing save.
pub fn write_hour(path: impl AsRef<std::path::Path>, bytes: &[u8]) {
    use std::io::Write;
    std::fs::File::create_new(path)
        .unwrap()
        .write_all(bytes)
        .unwrap();
}

pub fn reference(
    path: &str,
    mut continuous: Game,
    view: &str,
    chests: impl Fn(&Game) -> [usize; 2],
) {
    let input = save::encode(&continuous, 1);
    std::fs::write(path, &input).unwrap();
    let mut loaded = Game::new(continuous.terrain);
    save::decode(&input).unwrap().restore(&mut loaded);
    loaded.paused = false;
    for dt in 0..=300 {
        let bytes = save::encode(&loaded, 2);
        assert_eq!(bytes, save::encode(&continuous, 2));
        let crc = u32::from_le_bytes(bytes[bytes.len() - 4..].try_into().unwrap());
        let [upper, lower] = chests(&loaded);
        println!(
            "TOWER {dt} {} {upper} {lower} {} {} {} {} {} {} {} {} {crc}",
            loaded.ticks,
            loaded.total(PLUME),
            loaded.total(GRAIN),
            loaded.total(12),
            loaded.sim.nodes,
            loaded.sim.bodies,
            loaded.sim.blocked as u8,
            loaded.sim.deferred,
            bytes.len()
        );
        if view == "--tower-unload" && (2..=240).contains(&dt) && dt % 2 == 0 {
            // The fixed 30 Hz replay displays one frame after each pair of ticks.
            let id = loaded.block([20, 82, 10]);
            assert!(matches!(id, 0 | 12));
            println!("BASALT {dt} {id}");
        }
        let pad = match view {
            "--tower-pass" => farcraft::benchmark::tower_pass(dt),
            "--tower-unload" => farcraft::benchmark::tower_unload(dt),
            _ => Input::default(),
        };
        loaded.tick(pad);
        continuous.tick(pad);
        if view == "--tower-pass" {
            assert_eq!(continuous.player.base, [1, 1]);
            if dt == 240 {
                assert_eq!(continuous.player.xyz(), [17, 60, 17]);
                assert_eq!(chests(&continuous), [7, 7]);
            }
        }
    }
}
