use farcraft::{render::Work, stream::*, terrain::Terrain};
use std::{hint::black_box, time::Instant};
fn main() {
    for route in [
        "straight", "reverse", "turn", "diagonal", "revisit", "long", "remote",
    ] {
        let mut stream = Stream::new(Terrain::classic(7), 6, 8 << 20);
        let n = if route == "long" { 7200 } else { 600 };
        let mut times = Vec::new();
        let mut missing = 0;
        let mut max_pending = 0;
        let mut last = [0, 0];
        let mut initial = 0;
        for f in 0..n {
            let p = f / 2;
            let (x, z) = match route {
                "reverse" => (0, ((p % 64) - 32i32).abs()),
                "turn" => (p.min(150), -(p - 150).max(0)),
                "diagonal" => (p, -p),
                "revisit" => ((p - 150i32).abs(), 0),
                "remote" => (99996000 + p, -99996000 + p),
                _ => (0, -p),
            };
            let k = key(x, z);
            let dir = [(x - last[0]).signum() as f32, (z - last[1]).signum() as f32];
            if f == 0 {
                stream.focus(k, [0., -1.], [0.; 2]);
                while stream.pending() > 0 {
                    stream.step();
                }
                initial = stream.stats.generated;
            }
            let timer = Instant::now();
            if k != stream.center {
                stream.focus(k, dir, dir);
            }
            for _ in 0..6 {
                if stream.pending() == 0 {
                    break;
                }
                stream.step();
            }
            times.push(timer.elapsed().as_micros());
            if !stream.has(k) {
                missing += 1;
            }
            max_pending = max_pending.max(stream.pending());
            last = [x, z];
        }
        times.sort();
        println!("{route} n={n} new={} discarded={} pending_max={} missed={missing} rejected={} peak={} p99_us={} max_us={}",stream.stats.generated-initial,stream.stats.discarded,max_pending,stream.stats.rejected,stream.stats.peak,times[times.len()*99/100],times.last().unwrap());
    }
    for workers in [1, 2] {
        let mut samples = Vec::new();
        for _ in 0..7 {
            let start = Instant::now();
            std::thread::scope(|s| {
                for id in 0..workers {
                    s.spawn(move || {
                        let mut w = Work::default();
                        for x in (id..128).step_by(workers as usize) {
                            assert!(w.generate(Terrain::classic(7), x * 16, 0));
                            black_box(&w.mesh);
                        }
                    });
                }
            });
            samples.push(start.elapsed().as_micros());
        }
        samples.sort();
        println!("host workers={workers} batch128_us={}", samples[3]);
    }
}
