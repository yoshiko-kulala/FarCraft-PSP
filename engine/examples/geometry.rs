use farcraft::benchmark::*;
use std::{hint::black_box, time::Instant};
fn main() {
    println!("scene,mode,faces,vertices,vertex_B,index_B,calls,build_us_median");
    for scene in SCENES {
        for mode in ["baseline", "i8", "i16", "indexed", "strip", "small"] {
            let b = encode(scene, mode);
            let mut samples = [0; 11];
            for us in &mut samples {
                let now = Instant::now();
                black_box(encode(black_box(scene), mode));
                *us = now.elapsed().as_micros();
            }
            samples.sort();
            println!(
                "{scene},{mode},{},{},{},{},{},{}",
                b.faces,
                b.vertices(),
                b.words.len() * 4,
                b.indices.len() * 2,
                b.calls(mode),
                samples[5]
            );
        }
    }
}
