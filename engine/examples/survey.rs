use farcraft::{terrain::*, voxel::PALETTE};
use std::{
    fs::File,
    hint::black_box,
    io::{BufWriter, Write},
    time::Instant,
};
fn main() {
    std::fs::create_dir_all("results").unwrap();
    for seed in [7, 73, 971] {
        let t = Terrain::classic(seed);
        let mut img = BufWriter::new(File::create(format!("results/seed-{seed}.ppm")).unwrap());
        write!(img, "P6\n768 768\n255\n").unwrap();
        let (mut water, mut trees, mut cave, mut river, mut peaks, mut slope, mut steep, mut peak) =
            (0, 0, 0, 0, 0, 0, 0, (0, 0, 0));
        let mut prev = [0i32; 768];
        for z in -384..384 {
            let mut left = 0;
            for x in -384..384 {
                let c = t.column(x, z);
                let h = c.crest();
                water += (c.visible() == WATER) as i32;
                trees += (c.trunk != 0) as i32;
                river += c.river as i32;
                cave += (c.cave[0] <= c.cave[1]) as i32;
                peaks += (h > 56) as i32;
                peak = peak.max((h, x, z));
                let dh = (c.ground as i32 - t.ground(x - 1, z).ground as i32)
                    .abs()
                    .max((c.ground as i32 - t.ground(x, z - 1).ground as i32).abs());
                steep += (dh > 2) as i32;
                slope = slope.max(dh);
                let i = (x + 384) as usize;
                let shade = if c.visible() == WATER {
                    160 + c.ground as i32 * 4
                } else {
                    (214 + (h - left) * 30 + (h - prev[i]) * 22).clamp(110, 285)
                };
                prev[i] = h;
                left = h;
                let rgb = PALETTE[c.visible() as usize];
                for v in &rgb.to_le_bytes()[..3] {
                    img.write_all(&[(*v as i32 * shade / 256).min(255) as u8])
                        .unwrap();
                }
            }
        }
        println!("seed={seed} wet={water} trees={trees} rivers={river} caves={cave} high={peaks} steep={steep} maxstep={slope} peak={peak:?} origin={:?}",t.column(0,0));
        for cached in [false, true] {
            let mut samples = [0; 11];
            let mut section = farcraft::chunk::Section::default();
            let mut tile = Tile::default();
            for ns in &mut samples {
                let now = Instant::now();
                for x in [0, 16, 32, 48, 64, 80] {
                    if cached {
                        tile.generate(t, x, 0);
                    }
                    for y in [0, 16, 32, 48] {
                        if cached {
                            tile.fill(&mut section, y);
                        } else {
                            section.fill(|i, j, k| t.block(x + i, y + j, k));
                        }
                        black_box(&section);
                    }
                }
                *ns = now.elapsed().as_micros();
            }
            samples.sort();
            println!("cached={cached} us={}", samples[5]);
        }
    }
}
