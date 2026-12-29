//! PC-only nanoseconds. Separate the fused AO arithmetic from actual publication.
use farcraft::{
    edit::Edits,
    meshing::{self, Method},
    render::{rgb565, Mesh},
    stream::Stream,
    terrain::{Terrain, Tile},
    voxel::shade,
};
use farcraft_me::game::Fused;
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    hint::black_box,
    sync::OnceLock,
    time::Instant,
};
thread_local! {static COUNTS:Cell<[u64;4]>=const{Cell::new([0;4])};}
struct Measure;
#[global_allocator]
static M: Measure = Measure;
fn record(i: usize, t: Instant) {
    let ns = t.elapsed().as_nanos() as u64;
    COUNTS.with(|c| {
        let mut a = c.get();
        a[i] += 1;
        a[i + 2] += ns;
        c.set(a);
    });
}
// SAFETY: no allocation in the counter. Forward unchanged to System.
unsafe impl GlobalAlloc for Measure {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let t = Instant::now();
        let p = System.alloc(l);
        record(0, t);
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        let t = Instant::now();
        System.dealloc(p, l);
        record(1, t)
    }
}
fn ns() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_nanos() as u64
}
fn ao(a: &[u8], b: usize, color: u32) -> u16 {
    let n = [b, b - 1, b - 18, b - 19]
        .map(|i| u32::from(a[i] != 0))
        .iter()
        .sum::<u32>();
    let k = 255 - 15 * n;
    rgb565((((color & 0xff00ff) * k >> 8) & 0xff00ff) | (((color & 0xff00) * k >> 8) & 0xff00))
}
fn main() {
    println!("repeat,x,z,lit,vertices,ao_samples,ao_probe_ns,tile_probe_ns,capacity_ns,transfer_ns,light_ns,rim_ns,retire_ns,bytes,alloc_calls,free_calls,alloc_ns,free_ns");
    for rep in 0..3 {
        for lit in [false, true] {
            let t = Terrain::islands(7);
            let mut s = Stream::new(t, 6, 8 << 20);
            let mut f = Fused::new();
            let w = &mut f.work;
            let mut cloned = Tile::default();
            let mut spare: Vec<Mesh> = (0..4)
                .map(|_| {
                    let mut m = Mesh::default();
                    m.vertices.reserve_exact(8192);
                    m
                })
                .collect();
            let e = Edits::default();
            for a in 0..5 {
                s.focus([a, -a], [1., -1.], [1., -1.]);
                while let Some(&k) = s.candidates().last() {
                    let [x, z] = k;
                    w.tile.generate(t, 16 * x, 16 * z);
                    w.mesh.clear();
                    let top = w.tile.max_height();
                    let (mut samples, mut probe) = (0, 0);
                    for y in (0..=top).step_by(16) {
                        w.tile.fill(&mut w.section, y);
                        let mut j = w.mesh.vertices.len();
                        assert!(w.mesh.append_fixed(&w.section, y, 2048));
                        let mut points = Vec::new();
                        meshing::mesh(&w.section, Method::Binary, |q| {
                            if q.dir == 3 && q.material != 5 {
                                let color = shade(q.material, q.dir);
                                for (i, [x, dy, z]) in q.corners().into_iter().enumerate() {
                                    let b = x as usize
                                        + 1
                                        + (z as usize + 1) * 18
                                        + (dy as usize + 1) * 324;
                                    assert_eq!(
                                        ao(w.section.padded(), b, color),
                                        w.mesh.vertices[j + i].color
                                    );
                                    points.push((b, color));
                                }
                            }
                            j += 4;
                        });
                        if !points.is_empty() {
                            samples += points.len();
                            let begin = ns();
                            for _ in 0..16 {
                                for &(b, color) in black_box(&points) {
                                    black_box(ao(w.section.padded(), b, color));
                                }
                            }
                            probe += (ns() - begin) / 16;
                        }
                    }
                    let begin = ns();
                    for _ in 0..16 {
                        cloned.clone_from(black_box(&w.tile));
                        black_box(&cloned);
                    }
                    let tile = (ns() - begin) / 16;
                    if lit {
                        farcraft::light::skylight(&w.tile, &mut w.mesh.vertices);
                    }
                    let n = w.mesh.vertices.len();
                    let mut timing = [0; 5];
                    COUNTS.with(|c| c.set([0; 4]));
                    let (_, bytes, _) = s
                        .accept_owned(
                            k,
                            s.stamp(k),
                            &w.tile,
                            &mut w.mesh,
                            top,
                            &e,
                            &mut spare,
                            ns,
                            lit,
                            &mut timing,
                        )
                        .unwrap();
                    let [ac, fc, at, ft] = COUNTS.with(Cell::get);
                    let [cap, move_ns, sky, rim, retire] = timing;
                    println!("{rep},{x},{z},{lit},{n},{samples},{probe},{tile},{cap},{move_ns},{sky},{rim},{retire},{bytes},{ac},{fc},{at},{ft}");
                }
            }
        }
    }
}
