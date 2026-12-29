use farcraft::{camera, lod::*, stream::Stream, terrain::Terrain};
use std::{hint::black_box, time::Instant};
fn main() {
    for d in [256, 512, 1024] {
        let mut s = Stream::new(Terrain::classic(7), 6, 8 << 20);
        let mut h = Horizon::new(d);
        let mut us = Vec::new();
        let mut counts = [0; 2];
        for i in 0..1200 {
            let z = -(i / 32);
            s.focus([0, z], [0., -1.], [0., -1.]);
            for _ in 0..if i == 0 { 2000 } else { 6 } {
                if s.pending() == 0 {
                    break;
                }
                s.step();
            }
            let now = Instant::now();
            h.sync(&s, |v| {
                black_box(v);
            });
            let m = camera::view([8., 65., 8.], i as f32 * 0.01, -0.27);
            let frustum = Frustum::new(&m, d as f32);
            for p in &h.patches {
                let [x, v] = p.key.unwrap();
                counts[0] += 1;
                counts[1] += frustum.intersects(x * 64, v * 64 - z * 16, 64, [0, 96]) as usize;
            }
            if i > 0 {
                us.push(now.elapsed().as_micros());
            }
        }
        us.sort();
        println!(
            "{d}m p99_us={} patches={counts:?} bytes={}",
            us[1187],
            h.bytes()
        );
    }
}
