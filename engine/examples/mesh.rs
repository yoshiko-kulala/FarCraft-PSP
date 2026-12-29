use farcraft::{chunk::*, meshing::*, world};
use std::{hint::black_box, time::Instant};
fn median(mut f: impl FnMut() -> usize) -> u128 {
    let mut times = [0; 21];
    for t in &mut times {
        let start = Instant::now();
        for _ in 0..16 {
            black_box(f());
        }
        *t = start.elapsed().as_nanos() / 16;
    }
    times.sort();
    times[10]
}
fn main() {
    for scene in ["empty", "solid", "arch", "checker", "noise"] {
        let mut s = world::fixed();
        if scene != "arch" {
            s.fill(|x, y, z| {
                if [x, y, z].iter().any(|v| !(0..16).contains(v)) {
                    return 0;
                }
                match scene {
                    "empty" => 0,
                    "solid" => 3,
                    "checker" => ((x + y + z) & 1) as u8,
                    _ => ((x * 71 ^ y * 37 ^ z * 19) % 7) as u8,
                }
            });
        }
        let a = s.dense();
        let v = a.to_vec();
        let p = Packed::new(&a);
        let mut pool = Section::default();
        println!("{scene} dense_B={} packed_B={} scan_ns fixed={} vec={} packed={} allocate_ns={} reset_ns={}",
            a.len(),p.bytes(),median(||black_box(&a).iter().map(|&v|v as usize).sum()),
            median(||black_box(&v).iter().map(|&v|v as usize).sum()),
            median(||{let q=black_box(&p); (0..VOLUME).map(|i|q.get(i) as usize).sum()}),
            median(||black_box(Section::default()).get([1,1,1]) as usize),
            median(||{pool.fill(|_,_,_|0);black_box(&pool).get([1,1,1]) as usize}));
        for method in [Method::All, Method::Visible, Method::Greedy, Method::Binary] {
            let mut n = 0;
            let ns = median(|| {
                n = 0;
                mesh(black_box(&s), method, |q| {
                    black_box(q);
                    n += 1;
                });
                n
            });
            println!("{scene} {method:?} {n} quads {ns} ns");
        }
    }
}
