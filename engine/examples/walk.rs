use farcraft::{input::Input, play::Game, simulation::Player, terrain::Terrain};
use std::time::Instant;
fn main() {
    for seed in [7, 73, 971] {
        let t = Terrain::classic(seed);
        let (mut base, mut optimized) = (Vec::new(), Vec::new());
        for _ in 0..9 {
            let mut a = Player::spawn(&t, [0, 0]);
            let mut b = Game::new(t);
            let start = Instant::now();
            let mut old = 0;
            for i in 0..3600 {
                let pad = Input::demo(i);
                a.tick(&t, pad, pad.keys & !old);
                old = pad.keys;
            }
            base.push(start.elapsed().as_micros());
            let start = Instant::now();
            for i in 0..3600 {
                b.tick(Input::demo(i));
            }
            optimized.push(start.elapsed().as_micros());
            assert_eq!(a, b.player);
        }
        base.sort();
        optimized.sort();
        println!("{seed} reference_us={} local_us={}", base[4], optimized[4]);
    }
}
