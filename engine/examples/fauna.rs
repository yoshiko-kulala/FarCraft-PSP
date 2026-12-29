use farcraft::{
    dynamics::Body,
    play::Game,
    save,
    terrain::Terrain,
    wild::{KEEL, TUFT},
};
use std::time::Instant;
fn main() {
    for count in [8, 24, 48] {
        let mut g = Game::new(Terrain::islands(73));
        for x in -4..20 {
            for z in -4..20 {
                g.modify([x, 81, z], 3);
            }
        }
        g.player.pos = [8.5, 82., 8.5];
        for i in 0..count {
            assert!(g.wild(
                [2 + i % 8, 82, 1 + i / 8],
                if i % 2 == 0 { KEEL } else { TUFT }
            ));
        }
        let mut times = Vec::new();
        let start = Instant::now();
        for _ in 0..1800 {
            let t = Instant::now();
            g.dynamics();
            times.push(t.elapsed().as_micros());
        }
        let elapsed = start.elapsed().as_micros();
        times.sort_unstable();
        assert_eq!(g.sim.bodies, count as usize);
        println!(
            "count={count} ticks=1800 mean_us={} p99_us={} max_us={} bodies_B={} save_B={}",
            elapsed / 1800,
            times[1781],
            times.last().unwrap(),
            size_of::<Body>() * g.sim.bodies,
            save::encode(&g, 1).len()
        );
    }
}
