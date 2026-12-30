use farcraft::{camera, lod::*, stream::Stream, terrain::Terrain};
use std::{hint::black_box, time::Instant};
// Isolate the 64 m outer strip. Leave the near stream empty so terrain
// preparation, culling and drawing cannot dominate the patch measurement.
fn border_pass(d: i32, reuse: bool) -> (u32, u32, usize, u128) {
    let terrain = Terrain::classic(7);
    let mut stream = Stream::new(terrain, 6, 8 << 20);
    let mut h = if reuse {
        Horizon::border(d, terrain)
    } else {
        Horizon::rolling(d)
    };
    stream.focus([0, 0], [0., -1.], [0., -1.]);
    h.sync(&stream, |_| {});
    let start = (h.updates, h.shared_samples);
    let mut bytes = 0;
    let mut elapsed = 0;
    for z in 1..=256 {
        stream.focus([0, -z], [0., -1.], [0., -1.]);
        let now = Instant::now();
        loop {
            h.sync(&stream, |v| bytes += core::mem::size_of_val(black_box(v)));
            if h.deferred == 0 {
                break;
            }
        }
        elapsed += now.elapsed().as_nanos();
    }
    (
        h.updates - start.0,
        h.shared_samples - start.1,
        bytes,
        elapsed,
    )
}

fn border_benchmark() {
    for d in [512, 1024] {
        let mut times = [[0; 7]; 2];
        let mut totals = [(0, 0, 0); 2];
        for i in 0..8 {
            for j in 0..2 {
                let k = j ^ (i & 1);
                let (n, shared, bytes, ns) = border_pass(d, k != 0);
                assert!(n > 0 && (k != 0) == (shared > 0));
                totals[k] = (n, shared, bytes);
                if i > 0 {
                    times[k][i - 1] = ns;
                }
            }
            assert_eq!(totals[0].0, totals[1].0);
            assert_eq!(totals[0].2, totals[1].2);
        }
        for (k, row) in times.iter_mut().enumerate() {
            row.sort_unstable();
            let (n, shared, bytes) = totals[k];
            let samples = n * if d == 512 { 81 } else { 25 };
            println!("{d}m border={k} patches={n} bytes={bytes} shared={shared}/{samples} median_ns_per_patch={} passes_ns={row:?}", row[3]/n as u128);
        }
    }
}

// Re-publish a completed perimeter to isolate the cost of generating the
// seams, without including terrain generation or a moving camera.
fn edge_benchmark() {
    let terrain = Terrain::islands(7);
    let mut s = Stream::new(terrain, 6, 8 << 20);
    s.focus([-4, 3], [0., -1.], [0., -1.]);
    while s.pending() > 0 {
        s.step();
    }
    let perimeter: Vec<_> = s
        .slots
        .iter()
        .enumerate()
        .filter_map(|(i, slot)| {
            let [x, z] = slot.key.unwrap();
            ((x + 4).abs().max((z - 3).abs()) == 6).then_some(i)
        })
        .collect();
    assert_eq!(perimeter.len(), 48);
    for d in [512, 1024] {
        let mut versions = [Horizon::border(d, terrain), Horizon::tile_edges(d, terrain)];
        let mut times = [[0; 7]; 2];
        for pass in 0..8 {
            let mut totals = [0usize; 2];
            for j in 0..2 {
                let k = j ^ (pass & 1);
                let h = &mut versions[k];
                h.sync(&s, |_| {});
                let start = Instant::now();
                for _ in 0..512 {
                    for &i in &perimeter {
                        s.last_slot = i;
                        s.stats.generated += 1;
                        h.sync(&s, |v| totals[k] += core::mem::size_of_val(black_box(v)));
                    }
                }
                if pass != 0 {
                    times[k][pass - 1] = start.elapsed().as_nanos();
                }
            }
            assert!(totals[0] > 0);
            assert_eq!(totals[0], totals[1]);
            if pass == 7 {
                println!("{d}m bytes={} perimeters=512", totals[0]);
            }
        }
        for (k, row) in times.iter_mut().enumerate() {
            row.sort_unstable();
            println!(
                "{d}m tile_edges={k} median_ns_per_perimeter={} passes_ns={row:?}",
                row[3] / 512
            );
        }
    }
}

// Compare the normal scan with its ordered queue, including the first
// sync after every crossing. Exclude near chunk generation and drawing.
#[cfg(feature = "fringe")]
fn fringe_benchmark() {
    for distance in [512, 1024] {
        let mut elapsed = [[0; 7]; 2];
        let mut peaks = [[0; 7]; 2];
        let mut extra = 0;
        let mut reference = None;
        for pass in 0..8 {
            for version in 0..2 {
                let mode = version ^ (pass & 1);
                let mut s = Stream::new(Terrain::classic(7), 6, 8 << 20);
                let mut h = Horizon::new(distance);
                if mode == 1 {
                    let original = h.bytes();
                    h.enable_fringe();
                    extra = h.bytes() - original;
                }
                s.focus([0, 0], [0., -1.], [0., -1.]);
                h.sync(&s, |_| {});
                let initial = h.updates;
                let mut times = Vec::new();
                let mut bytes = 0;
                for z in 1..=64 {
                    s.focus([0, -4 * z], [0., -1.], [0., -1.]);
                    loop {
                        let now = Instant::now();
                        h.sync(&s, |v| bytes += core::mem::size_of_val(black_box(v)));
                        times.push(now.elapsed().as_nanos());
                        if h.deferred == 0 {
                            break;
                        }
                    }
                }
                let counters = (h.updates - initial, bytes);
                assert_eq!(*reference.get_or_insert(counters), counters);
                assert_eq!(times.len(), counters.0 as usize);
                if pass > 0 {
                    elapsed[mode][pass - 1] = times.iter().sum::<u128>() / times.len() as u128;
                    times.sort_unstable();
                    peaks[mode][pass - 1] = times[(times.len() * 99).div_ceil(100) - 1];
                }
            }
        }
        let (count, bytes) = reference.unwrap();
        for mode in 0..2 {
            elapsed[mode].sort_unstable();
            peaks[mode].sort_unstable();
            println!("{distance}m fringe={mode} patches={count} bytes={bytes} extra_B={} avg_ns={} p99_ns={} runs_ns={:?}",mode*extra,elapsed[mode][3],peaks[mode][3],elapsed[mode]);
        }
    }
}

// Re-publish a filled 13x13 square in ring order. Include the normal
// stitching and buffer upload callback in both measurements.
#[cfg(feature = "footprint")]
fn footprint_benchmark() {
    let mut s = Stream::new(Terrain::classic(7), 6, 8 << 20);
    s.focus([-3, 5], [0., -1.], [0., -1.]);
    while s.pending() != 0 {
        s.step();
    }
    for d in [512, 1024] {
        let mut variants = [Horizon::new(d), Horizon::new(d)];
        variants[1].enable_footprint();
        for h in &mut variants {
            h.sync(&s, |_| {});
        }
        let mut cost = [[0; 7]; 2];
        for pass in 0..8 {
            let mut totals = [0usize; 2];
            for turn in 0..2 {
                let k = turn ^ (pass & 1);
                let h = &mut variants[k];
                let start = Instant::now();
                for _ in 0..8 {
                    for i in 0..s.slots.len() {
                        s.last_slot = i;
                        s.stats.generated += 1;
                        h.sync(&s, |v| totals[k] += core::mem::size_of_val(black_box(v)));
                    }
                }
                if pass != 0 {
                    cost[k][pass - 1] = start.elapsed().as_nanos() / (8 * s.slots.len()) as u128;
                }
            }
            assert_eq!(totals[0], totals[1]);
            assert!(totals[0] > 0);
            if pass == 7 {
                for (k, ns) in cost.iter_mut().enumerate() {
                    ns.sort_unstable();
                    println!(
                        "{d}m footprint={k} updates={} bytes={} median_ns={} runs_ns={ns:?}",
                        8 * s.slots.len(),
                        totals[k],
                        ns[3]
                    );
                }
            }
        }
    }
}

// Run the same resident stream through both seam renderers. Separate the
// centre changes and grouped publications from the single-slot fast path.
#[cfg(all(
    feature = "splice",
    any(feature = "footprint", feature = "splice-rows")
))]
fn splice_benchmark(enable: fn(&mut Horizon)) {
    let edits = farcraft::edit::Edits::default();
    for d in [512, 1024] {
        let mut stream = Stream::new(Terrain::islands(7), 6, 8 << 20);
        let mut versions = [Horizon::new(d), Horizon::new(d)];
        for h in &mut versions {
            h.enable_splice();
        }
        enable(&mut versions[1]);
        stream.focus([0, 0], [0., -1.], [0.; 2]);
        stream.preload_batch(&edits, 169, |_, _| {});
        for h in &mut versions {
            h.sync(&stream, |_| {});
        }
        let mut times: [[Vec<u128>; 2]; 3] = Default::default();
        let mut written = [0usize; 3];
        let mut order = 0;
        for z in (1..=64).chain((0..64).rev()) {
            stream.focus([z / 5 - 3, -z], [0., -1.], [0.; 2]);
            let mut moved = true;
            while stream.pending() != 0 {
                let batch = if moved || order % 3 != 0 { 1 } else { 3 };
                let before = stream.stats.generated;
                stream.preload_batch(&edits, batch, |_, _| {});
                let delta = stream.stats.generated - before;
                assert!(delta > 0);
                let stage = if moved {
                    0
                } else if delta > 1 {
                    1
                } else {
                    2
                };
                let mut spans = [Vec::with_capacity(128), Vec::with_capacity(128)];
                for turn in 0..2 {
                    let k = (order + turn) % 2;
                    let start = Instant::now();
                    versions[k].sync(&stream, |v| {
                        spans[k].push(core::mem::size_of_val(black_box(v)));
                    });
                    times[stage][k].push(start.elapsed().as_nanos());
                }
                assert_eq!(spans[0], spans[1]);
                written[stage] += spans[0].iter().sum::<usize>();
                let [a, b] = &versions;
                assert!(a.skirts == b.skirts);
                assert_eq!(
                    (a.fallback, a.changes, a.deferred),
                    (b.fallback, b.changes, b.deferred)
                );
                assert!(a
                    .patches
                    .iter()
                    .zip(&b.patches)
                    .all(|(p, q)| (p.key, p.mask, p.heights) == (q.key, q.mask, q.heights)));
                moved = false;
                order += 1;
            }
            assert_eq!(versions[0].fallback, 0);
        }
        for (stage, pair) in times.iter_mut().enumerate() {
            for (local, values) in pair.iter_mut().enumerate() {
                values.sort_unstable();
                let n = values.len();
                let name = ["move", "batch", "single"][stage];
                let bytes = written[stage];
                let median = values[n / 2];
                let p95 = values[(n * 95).div_ceil(100) - 1];
                println!(
                    "{d}m {name} local={local} n={n} bytes={bytes} p50_ns={median} p95_ns={p95}"
                );
            }
        }
    }
}

fn main() {
    #[cfg(all(feature = "splice", feature = "footprint"))]
    if std::env::args().nth(1).as_deref() == Some("--splice-mask") {
        return splice_benchmark(Horizon::enable_footprint);
    }
    #[cfg(feature = "splice-rows")]
    if std::env::args().nth(1).as_deref() == Some("--splice-rows") {
        return splice_benchmark(Horizon::enable_seam_rows);
    }
    #[cfg(feature = "footprint")]
    if std::env::args().nth(1).as_deref() == Some("--footprint") {
        return footprint_benchmark();
    }
    #[cfg(feature = "fringe")]
    if std::env::args().nth(1).as_deref() == Some("--fringe") {
        return fringe_benchmark();
    }
    if std::env::args().nth(1).as_deref() == Some("--edges") {
        return edge_benchmark();
    }
    if std::env::args().nth(1).as_deref() == Some("--border") {
        return border_benchmark();
    }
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
