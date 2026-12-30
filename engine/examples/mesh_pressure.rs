//! Stress the normal 13 x 13 stream with isolated blocks at altitude.
use farcraft::{
    play::Game,
    save,
    simulation::Mode,
    stream::{Allocation, Stream, DETAIL_LIMIT},
    terrain::Terrain,
};

use Allocation::{Grow, Pack, Plan};

fn world(n: usize) -> Game {
    let mut g = Game::new(Terrain::islands(7));
    g.player.switch(Mode::Fly);
    g.player.pos = [8.5, 91., 8.5];
    g.player.pitch = -0.14;
    g.player.yaw = 3. * std::f32::consts::FRAC_PI_4;
    for x in -6..=6 {
        for z in -6..=6 {
            for i in 0..n as i32 {
                let row = (i / 8) % 16;
                let u = 2 * (i % 8) + row % 2;
                assert!(g.edits.set(
                    g.terrain,
                    [x * 16 + u, 80 + 2 * (i / 128), z * 16 + row],
                    10
                ));
            }
        }
    }
    g
}

// Same number and position of faces, one different material in
// each chunk. This must not be mistaken for reusable geometry.
fn vary(g: &mut Game) {
    for (i, [x, z]) in (-6..=6)
        .flat_map(|x| (-6..=6).map(move |z| [x, z]))
        .enumerate()
    {
        let cell = g.edits.region([x, z])[i].cell;
        assert!(g.edits.set(g.terrain, cell, 11));
    }
}

// Distribute differences throughout each group of faces. A matching
// silhouette alone must never suppress a capacity warning.
fn scatter(g: &mut Game) {
    for (tag, [x, z]) in (-6..=6)
        .flat_map(|x| (-6..=6).map(move |z| [x, z]))
        .enumerate()
    {
        for i in 0..224 {
            if tag & (1 << (i % 8)) != 0 {
                let cell = g.edits.region([x, z])[i].cell;
                assert!(g.edits.set(g.terrain, cell, 11));
            }
        }
    }
}

// Only the last +Z quad changes. Cover the other five faces and the
// +Z face of its upper neighbor using cells in adjacent chunks.
fn prefix(g: &mut Game) {
    for x in -7..=7 {
        for z in -7..=7 {
            let p = [16 * x + 15, 92, 16 * z + 15];
            let material = if (x + z) & 1 == 0 { 10 } else { 11 };
            assert!(g.edits.set(g.terrain, p, material));
            for [dx, dy, dz] in [
                [-1, 0, 0],
                [1, 0, 0],
                [0, -1, 0],
                [0, 1, 0],
                [0, 0, -1],
                [0, 1, 1],
            ] {
                assert!(g.edits.set(g.terrain, [p[0] + dx, p[1] + dy, p[2] + dz], 3));
            }
        }
    }
}

fn generate(g: &Game, budget: usize, pack: Allocation) -> Stream {
    let mut s = Stream::new(g.terrain, 6, budget);
    s.allocation = pack;
    s.focus([0, 0], [0., -1.], [0.; 2]);
    assert_eq!(s.preload_batch(&g.edits, usize::MAX, |_, _| {}), 0);
    s
}

fn reserved(g: &Game) -> Stream {
    balanced(g, Allocation::Defer)
}

fn balanced(g: &Game, mode: Allocation) -> Stream {
    let mut s = Stream::new(g.terrain, 6, DETAIL_LIMIT);
    s.allocation = mode;
    s.focus([0, 0], [0., -1.], [0.; 2]);
    s.preload_balanced(&g.edits, |_, _| {});
    s
}

fn build_fixture(path: &str, saved: Option<&str>, pattern: &str) {
    use farcraft::input::{Input, L, R};
    let mut g = world(224);
    match pattern {
        "--build-varied" => vary(&mut g),
        "--build-scatter" => scatter(&mut g),
        "--build" => (),
        _ => unreachable!(),
    }
    g.player.pos = [8.5, 84.5, 8.5];
    g.player.yaw = 0.;
    g.player.pitch = -1.5;
    g.building = true;
    let original = save::encode(&g, 1);
    let Some(second) = saved else {
        std::fs::write(path, original).unwrap();
        return;
    };
    assert_eq!(std::fs::read(path).unwrap(), original);
    let data = std::fs::read(second).unwrap();
    let after = save::decode(&data).unwrap();
    assert!((110..=240).contains(&after.ticks));
    for keys in [R, L, R] {
        g.tick(Input::default());
        g.tick(Input {
            keys,
            ..Default::default()
        });
        assert_eq!(g.edits.get([8, 83, 8]), (keys == R).then_some(10));
    }
    assert_eq!(g.edit_count, 3);
    while g.ticks < after.ticks {
        g.tick(Input::default());
    }
    let expected = save::encode(&g, 2);
    assert!(data == expected);
    println!(
        "{} ticks, {} edits, {} bytes exact",
        g.ticks,
        g.edits.0.len(),
        data.len()
    );
}

fn main() {
    if let Some(output) = std::env::args().nth(1) {
        if matches!(
            output.as_str(),
            "--build" | "--build-varied" | "--build-scatter"
        ) {
            build_fixture(
                &std::env::args().nth(2).unwrap(),
                std::env::args().nth(3).as_deref(),
                &output,
            );
            return;
        }
        let n = std::env::args().nth(2).unwrap().parse().unwrap();
        assert!(matches!(n, 96 | 128 | 175 | 192 | 224 | 256 | 350));
        let mut g = world(n);
        if std::env::args().nth(4).as_deref() == Some("--vary") {
            assert_eq!(n, 224);
            vary(&mut g);
        } else if std::env::args().nth(4).as_deref() == Some("--scatter") {
            assert!(matches!(n, 224 | 256));
            scatter(&mut g);
        } else if std::env::args().nth(4).as_deref() == Some("--prefix") {
            assert_eq!(n, 224);
            prefix(&mut g);
        }
        let compare_reserve = std::env::args().nth(3).as_deref() == Some("--reserve");
        #[cfg(feature = "spans")]
        let compare_spans = matches!(
            std::env::args().nth(3).as_deref(),
            Some("--spans" | "--early" | "--five")
        );
        #[cfg(not(feature = "spans"))]
        let compare_spans = false;
        if compare_spans || std::env::args().nth(3).as_deref() == Some("--shared") {
            let modes = [Allocation::Defer, Allocation::Shared];
            #[cfg(feature = "spans")]
            let modes = if std::env::args().nth(3).as_deref() == Some("--early") {
                [Allocation::Spans, Allocation::EarlySpans]
            } else if compare_spans {
                [Allocation::Shared, Allocation::Spans]
            } else {
                modes
            };
            #[cfg(feature = "span-five")]
            let modes = if std::env::args().nth(3).as_deref() == Some("--five") {
                [Allocation::EarlySpans, Allocation::FiveSpans]
            } else {
                modes
            };
            #[cfg(not(feature = "span-five"))]
            assert_ne!(std::env::args().nth(3).as_deref(), Some("--five"));
            for mode in modes.into_iter().chain(compare_spans.then_some(Plan)) {
                let s = if mode == Plan {
                    generate(&g, 32 << 20, mode)
                } else {
                    balanced(&g, mode)
                };
                let quads: usize = s.slots.iter().map(|slot| slot.quads()).sum();
                print!(
                    "{} {} {} {} {} {} {} {}",
                    s.stats.generated,
                    s.stats.rejected,
                    s.stats.peak,
                    s.stats.packed,
                    s.stats.planned,
                    quads,
                    s.slots.iter().filter(|k| k.upper().is_some()).count(),
                    s.shared_bytes()
                );
                #[cfg(feature = "spans")]
                if mode.run_limit() != 0 {
                    let parts = s
                        .slots
                        .iter()
                        .filter_map(|k| k.upper())
                        .filter(|u| u.private_bytes() != 0)
                        .count();
                    print!(" {} {}", parts, s.local_upper_bytes());
                }
                println!();
            }
            std::fs::write(output, save::encode(&g, 1)).unwrap();
            return;
        }
        let cases = if compare_reserve {
            &[Some(Plan), None][..]
        } else {
            &[Some(Grow), Some(Pack), Some(Plan)][..]
        };
        for &pack in cases {
            let s = pack.map_or_else(|| reserved(&g), |a| generate(&g, DETAIL_LIMIT, a));
            let quads: usize = s.slots.iter().map(|slot| slot.mesh.quads()).sum();
            println!(
                "{} {} {} {} {} {}",
                s.stats.generated,
                s.stats.rejected,
                s.stats.peak,
                s.stats.packed,
                s.stats.planned,
                quads
            );
        }
        let data = save::encode(&g, 1);
        assert!(save::decode(&data).is_ok());
        std::fs::write(output, data).unwrap();
        return;
    }
    for n in [0, 96, 110, 120, 128, 136, 142, 150, 160, 175, 192] {
        let g = world(n);
        let full = generate(&g, 32 << 20, Grow);
        let intended: usize = full
            .slots
            .iter()
            .map(|s| std::mem::size_of_val(s.mesh.vertices.as_slice()))
            .sum();
        for pack in [Grow, Pack, Plan] {
            let test = generate(&g, 8 << 20, pack);
            println!(
                "n={n} edits={} vertices_B={intended} packed={} planned={} bytes={} generated={} rejected={}",
                g.edits.0.len(),
                test.stats.packed,
                test.stats.planned,
                test.bytes(),
                test.stats.generated,
                test.stats.rejected
            );
        }
    }
}

#[test]
fn dense_candidates_fit_without_changing_any_resident_geometry() {
    for n in [0, 96, 128, 175, 192] {
        let g = world(n);
        let full = generate(&g, 32 << 20, Grow);
        let normal = generate(&g, 8 << 20, Grow);
        for variant in [Pack, Plan] {
            let test = generate(&g, 8 << 20, variant);
            let needed: usize = full
                .slots
                .iter()
                .map(|s| std::mem::size_of_val(s.mesh.vertices.as_slice()))
                .sum();
            assert_eq!(full.stats.generated, 169);
            assert_eq!(normal.stats.rejected != 0, n >= 128);
            assert_eq!(test.stats.rejected != 0, needed > (8 << 20));
            assert_eq!(test.detail_limited, test.stats.rejected != 0);
            assert_eq!(test.stats.generated + test.stats.rejected, 169);
            assert_eq!(test.stats.packed + test.stats.planned != 0, n != 0);
            assert_eq!(test.stats.planned != 0, variant == Plan && n > 0);
            assert!(test.stats.peak <= 8 << 20 && test.bytes() <= 8 << 20);
            if n >= 128 {
                assert!(test.stats.rejected < normal.stats.rejected);
            }
            for (a, b) in test.slots.iter().zip(&full.slots) {
                if a.key.is_none() {
                    assert!(needed > 8 << 20 && a.mesh.vertices.is_empty());
                    continue;
                }
                assert_eq!(a.key, b.key);
                assert!(a.mesh.vertices == b.mesh.vertices);
                assert_eq!(a.mesh.height, b.mesh.height);
                assert_eq!(a.rim, b.rim);
            }
        }
    }
}

#[test]
fn moving_back_into_a_dense_island_reuses_only_valid_chunks() {
    let mut g = world(175);
    let mut s = generate(&g, 8 << 20, Plan);
    for center in [[-2, 1], [8, -4], [0, 0], [0, 0], [0, 0]] {
        if center == [0, 0] {
            let cell = [14, 95, 14];
            let id = if g.edits.get(cell).is_some() { 0 } else { 10 };
            assert!(g.edits.set(g.terrain, cell, id));
            s.dirty_sections([0, 0], 1 << 5);
        }
        let mut full = Stream::new(g.terrain, 6, 32 << 20);
        for target in [&mut s, &mut full] {
            target.focus(center, [0., -1.], [0.; 2]);
            assert_eq!(target.preload_batch(&g.edits, usize::MAX, |_, _| {}), 0);
            assert_eq!(target.stats.rejected, 0, "at {center:?}");
        }
        assert!(s.stats.peak <= 8 << 20 && s.bytes() <= 8 << 20);
        for (a, b) in s.slots.iter().zip(&full.slots) {
            assert_eq!(a.key, b.key);
            assert_eq!(a.rim, b.rim);
            assert!(a.mesh.vertices == b.mesh.vertices);
        }
    }
}

#[test]
fn dense_grid_reserve_stays_within_the_combined_budget() {
    use farcraft::{lod::Horizon, stream::GRID_RESERVE};
    let original = Horizon::new(512).bytes();
    let shared = Horizon::shared_grid(512).bytes();
    assert!(shared + GRID_RESERVE < original);
    for n in [0, 175, 192, 224] {
        let g = world(n);
        let mut s = reserved(&g);
        assert_eq!(s.uses_grid_reserve(), n >= 192);
        let far = if s.uses_grid_reserve() {
            shared
        } else {
            original
        };
        assert!(s.stats.peak + far <= DETAIL_LIMIT + original);
        assert_eq!(s.stats.rejected != 0, n == 224);
        assert_eq!(s.detail_limited, n == 224);
        assert!(s.stats.peak <= DETAIL_LIMIT + GRID_RESERVE);
        let reference = generate(&g, 32 << 20, Grow);
        for (a, b) in s.slots.iter().zip(&reference.slots) {
            if a.key.is_none() {
                assert_eq!(n, 224);
                continue;
            }
            assert_eq!(a.key, b.key);
            assert_eq!(a.rim, b.rim);
            assert!(a.mesh.vertices == b.mesh.vertices);
        }
        if n == 192 {
            assert!(s
                .retain_natural(g.terrain, [0, 0], &g.edits, &g.edits)
                .is_none());
            for center in [[1, 0], [-2, -1], [0, 0]] {
                s.focus(center, [0., -1.], [0.; 2]);
                s.preload_batch(&g.edits, usize::MAX, |_, _| {});
                assert_eq!(s.stats.rejected, 0);
                assert!(s.bytes() + shared <= DETAIL_LIMIT + original);
            }
            for (a, b) in s.slots.iter().zip(&reference.slots) {
                assert_eq!(a.key, b.key);
                assert!(a.mesh.vertices == b.mesh.vertices);
            }
        }
    }
}

#[test]
fn turns_do_not_retry_missing_chunks_until_space_or_terrain_changes() {
    use farcraft::{
        lod::Horizon,
        stream::{key, GRID_RESERVE},
    };
    let mut g = world(224);
    let mut s = reserved(&g);
    let mut h = Horizon::shared_grid(512);
    let cover = |h: &mut Horizon, s: &Stream| {
        h.sync(s, |_| {});
        let missing = s.slots.iter().filter(|v| v.key.is_none()).count();
        assert_eq!(h.fallback, missing);
        assert_eq!(s.detail_limited, missing > 0);
        assert!(s.has(s.center));
        assert!(s.stats.peak <= DETAIL_LIMIT + GRID_RESERVE);
        for p in &h.patches {
            let [x, z] = p.key.unwrap().map(|a| a * 4);
            for i in 0..16 {
                assert_eq!(p.mask & (1 << i) != 0, s.has([x + i % 4, z + i / 4]));
            }
        }
    };
    cover(&mut h, &s);
    let missing = s.stats.rejected;
    assert!(missing > 0);
    let k = (-6..=6)
        .flat_map(|x| (-6..=6).map(move |z| [x, z]))
        .find(|&k| !s.has(k))
        .unwrap();
    s.dirty([k[0] + 13, k[1]]);
    for n in 0..360 {
        let (x, z) = (n as f32).to_radians().sin_cos();
        s.focus([0, 0], [x, z], [0.; 2]);
        assert_eq!(s.pending(), 0);
    }
    s.dirty(k);
    s.focus([0, 0], [0., -1.], [0.; 2]);
    assert_eq!(s.pending(), 1);
    s.preload_batch(&g.edits, usize::MAX, |_, _| {});
    assert_eq!(s.stats.rejected, missing + 1);

    // Reuse the same ring positions in both directions. Detailed geometry
    // must return over sparse terrain, including west of the origin.
    for center in [[-5, -4], [0, 0], [13, -1], [0, 0]] {
        s.focus(center, [0., -1.], [0.; 2]);
        s.preload_batch(&g.edits, usize::MAX, |_, _| {});
        cover(&mut h, &s);
        assert_eq!(s.detail_limited, center == [0, 0]);
    }

    // A local demolition frees space. No further motion or turns should
    // be needed to recover all distant chunks from the unchanged ring.
    g.edits.0.retain(|e| {
        let [x, _, z] = e.cell;
        let [a, b] = key(x, z);
        a.abs() > 2 || b.abs() > 2
    });
    for x in -3..=3 {
        for z in -3..=3 {
            s.dirty([x, z]);
        }
    }
    for _ in 0..2 {
        s.focus([0, 0], [0., -1.], [0.; 2]);
        s.preload_batch(&g.edits, usize::MAX, |_, _| {});
    }
    cover(&mut h, &s);
    assert!(!s.detail_limited);
    let reference = generate(&g, 32 << 20, Grow);
    for (a, b) in s.slots.iter().zip(&reference.slots) {
        assert_eq!(a.key, b.key);
        assert_eq!(a.rim, b.rim);
        assert!(a.mesh.vertices == b.mesh.vertices);
    }
}

#[cfg(test)]
fn match_geometry(s: &Stream, g: &Game) {
    let mut full = Stream::new(g.terrain, 6, 32 << 20);
    full.focus(s.center, [0., -1.], [0.; 2]);
    full.preload_batch(&g.edits, usize::MAX, |_, _| {});
    let mut unique = std::collections::BTreeMap::new();
    for (a, b) in s.slots.iter().zip(&full.slots) {
        assert_eq!(a.key, b.key);
        assert_eq!(a.rim, b.rim);
        assert_eq!(a.mesh.height, b.mesh.height);
        assert_eq!(a.quads(), b.quads());
        let mut physical = a.mesh.vertices.clone();
        if let Some(u) = a.upper() {
            u.all(|v| physical.extend_from_slice(v));
        }
        assert!(physical == b.mesh.vertices);
        for eye in [[8., 81., 8.], [-16., 17., 19.], [99., 145., -31.]] {
            let mut actual = Vec::new();
            let mut expected = Vec::new();
            a.mesh.facing(eye, |v| actual.extend_from_slice(v));
            if let Some(u) = a.upper() {
                u.visible(
                    eye,
                    63,
                    false,
                    |_| [[0.; 2]; 3],
                    |v| actual.extend_from_slice(v),
                );
            }
            b.mesh.facing(eye, |v| expected.extend_from_slice(v));
            assert!(actual == expected);
            for mask in [0b101101, 63] {
                actual.clear();
                expected.clear();
                let limits = |row: usize| {
                    [
                        [1., 14.],
                        [row as f32 * 16., row as f32 * 16. + 9.],
                        [3., 11.],
                    ]
                };
                a.mesh
                    .cropped(eye, mask, limits, |v| actual.extend_from_slice(v));
                if let Some(u) = a.upper() {
                    u.visible(eye, mask, true, limits, |v| actual.extend_from_slice(v));
                }
                b.mesh
                    .cropped(eye, mask, limits, |v| expected.extend_from_slice(v));
                assert!(actual == expected);
            }
        }
        if let Some(part) = a.upper() {
            unique.insert(part.template().vertices.as_ptr(), part.template().bytes());
        }
    }
    assert_eq!(s.shared_bytes(), unique.values().sum());
    let budget = DETAIL_LIMIT
        + if s.uses_grid_reserve() {
            farcraft::stream::GRID_RESERVE
        } else {
            0
        };
    assert!(s.bytes() <= budget && s.stats.peak <= budget);
    assert!(!s.detail_limited);
}

#[test]
fn repeated_sections_preserve_every_face_and_release_their_last_reference() {
    for n in [175, 192, 224, 350] {
        let g = world(n);
        let mut s = Stream::new(g.terrain, 6, DETAIL_LIMIT);
        s.allocation = Allocation::Shared;
        s.focus([0; 2], [0., -1.], [0.; 2]);
        let mut uploads = 0;
        s.preload_balanced(&g.edits, |s, i| {
            uploads += usize::from(s.slots[i].upload_upper().is_some());
        });
        assert_eq!(uploads, usize::from(n >= 224));
        assert_eq!(s.stats.rejected, 0);
        assert_eq!(s.uses_grid_reserve(), n == 192);
        assert_eq!(s.shared_bytes() > 0, n >= 224);
        match_geometry(&s, &g);
        if n != 224 {
            continue;
        }
        for center in [[-2, 1], [13, -1], [0, 0]] {
            s.focus(center, [0., 1.], [0.; 2]);
            if center == [13, -1] {
                assert_eq!(s.shared_bytes(), 0);
            }
            s.preload_batch(&g.edits, usize::MAX, |_, _| {});
            match_geometry(&s, &g);
        }
    }
}

#[test]
fn changing_one_copy_detaches_only_that_chunk_after_the_fence() {
    let mut g = world(224);
    let mut s = balanced(&g, Allocation::Shared);
    let i = s.slots.iter().position(|a| a.upper().is_some()).unwrap();
    let k = s.slots[i].key.unwrap();
    let first = s.slots[i].upper().unwrap().template().vertices.as_ptr();
    let others: Vec<_> = s
        .slots
        .iter()
        .enumerate()
        .filter(|(j, a)| i != *j && a.upper().is_some())
        .map(|(j, _)| j)
        .collect();
    assert!(others.len() > 1);
    for (y, id, same) in [
        (71, 11, true),
        (80, 11, false),
        (80, 10, true),
        (80, 0, false),
        (80, 10, true),
    ] {
        assert!(g
            .edits
            .set(g.terrain, [16 * k[0] + 8, y, 16 * k[1] + 8], id));
        s.dirty_sections(k, 1 << (y / 16));
        s.focus([0; 2], [0., -1.], [0.; 2]);
        let ptr = s.slots[i].upper().map(|m| m.template().vertices.as_ptr());
        for _ in 0..8 {
            s.prepare(&g.edits, None);
            assert_eq!(
                s.slots[i].upper().map(|m| m.template().vertices.as_ptr()),
                ptr
            );
        }
        assert!(s.ready());
        assert_eq!(s.publish(&g.edits), Some(i));
        assert_eq!(
            s.slots[i].upper().map(|m| m.template().vertices.as_ptr()),
            same.then_some(first)
        );
        for &j in &others {
            assert_eq!(
                s.slots[j].upper().unwrap().template().vertices.as_ptr(),
                first
            );
        }
        match_geometry(&s, &g);
    }
}

#[test]
fn shape_alone_never_shares_a_different_material() {
    let mut g = world(224);
    vary(&mut g);
    let plain = reserved(&g);
    let shared = balanced(&g, Allocation::Shared);
    assert_eq!(shared.shared_bytes(), 0);
    assert!(shared.detail_limited);
    assert_eq!(plain.stats.rejected, shared.stats.rejected);
    assert_eq!(plain.bytes(), shared.bytes());
    for (a, b) in plain.slots.iter().zip(&shared.slots) {
        assert_eq!(a.key, b.key);
        assert!(a.mesh.vertices == b.mesh.vertices);
    }
}

#[cfg(feature = "spans")]
#[test]
fn material_spans_preserve_filtered_geometry_through_edits_and_eviction() {
    let mut g = world(224);
    vary(&mut g);
    let mut s = balanced(&g, Allocation::Spans);
    assert!(s.stats.peak < DETAIL_LIMIT && !s.uses_grid_reserve());
    assert_eq!(s.stats.generated, 169);
    assert!(s.local_upper_bytes() > 0 && s.shared_bytes() > 0);
    match_geometry(&s, &g);
    let i = s
        .slots
        .iter()
        .position(|s| s.upper().is_some_and(|l| l.private_bytes() > 0))
        .unwrap();
    let key = s.slots[i].key.unwrap();
    let terrain = g.terrain;
    for (y, id) in [(72, 10), (80, 12), (80, 0), (80, 10)] {
        let pos = [key[0] * 16 + 8, y, key[1] * 16 + 8];
        g.edits.set(terrain, pos, id);
        s.dirty_sections(key, 1 << (y / 16));
        s.focus([0; 2], [0., -1.], [0.; 2]);
        let old = s.slots[i].upper().map(|l| l.private_vertices().to_vec());
        for _ in 0..8 {
            s.prepare(&g.edits, None);
            assert_eq!(
                s.slots[i].upper().map(|l| l.private_vertices()),
                old.as_deref()
            );
        }
        assert_eq!(s.publish(&g.edits), Some(i));
        if y == 72 {
            assert!(s.slots[i].upper().unwrap().private_bytes() > 0);
        }
        if id == 0 {
            assert!(s.slots[i].upper().is_none());
        }
        match_geometry(&s, &g);
    }
    for center in [[-1, -1], [-6, 3], [13, -2], [0, 0]] {
        s.focus(center, [0., -1.], [0.; 2]);
        if center == [13, -2] {
            assert_eq!((s.shared_bytes(), s.local_upper_bytes()), (0, 0));
        }
        s.preload_batch(&g.edits, usize::MAX, |_, _| {});
        match_geometry(&s, &g);
    }
}

#[cfg(feature = "spans")]
#[test]
fn scattered_materials_keep_the_warning_and_never_change_resident_faces() {
    let mut g = world(224);
    scatter(&mut g);
    let s = balanced(&g, Allocation::Spans);
    let full = generate(&g, 32 << 20, Plan);
    assert!(s.stats.rejected > 0 && s.detail_limited);
    assert!(s.bytes() <= DETAIL_LIMIT + farcraft::stream::GRID_RESERVE);
    assert_eq!(s.stats.generated + s.stats.rejected, 169);
    for (a, b) in s.slots.iter().zip(&full.slots) {
        if a.key.is_none() {
            continue;
        }
        assert_eq!(a.key, b.key);
        let mut v = a.mesh.vertices.clone();
        if let Some(u) = a.upper() {
            u.all(|slice| v.extend_from_slice(slice));
        }
        assert!(v == b.mesh.vertices);
    }
}

#[cfg(feature = "spans")]
#[test]
fn crest_preserves_shared_layers_and_the_dense_budget() {
    use farcraft::stream::Path;
    for variant in ["repeat", "vary", "scatter"] {
        let mut g = world(224);
        match variant {
            "vary" => vary(&mut g),
            "scatter" => scatter(&mut g),
            _ => (),
        }
        let mut s = Stream::new(g.terrain, 6, DETAIL_LIMIT);
        s.path = Path::Crest;
        s.allocation = Allocation::Spans;
        s.focus([0; 2], [0., -1.], [0.; 2]);
        s.preload_balanced(&g.edits, |_, _| {});
        let reference = balanced(&g, Allocation::Spans);
        println!(
            "{variant} generated={} rejected={} peak={} layers={} local={}",
            s.stats.generated,
            s.stats.rejected,
            s.stats.peak,
            s.shared_bytes(),
            s.local_upper_bytes()
        );
        assert_eq!(s.stats.generated, reference.stats.generated);
        assert_eq!(s.stats.rejected, reference.stats.rejected);
        assert_eq!(s.detail_limited, reference.detail_limited);
        assert_eq!(s.uses_grid_reserve(), reference.uses_grid_reserve());
        assert_eq!(s.shared_bytes(), reference.shared_bytes());
        assert_eq!(s.local_upper_bytes(), reference.local_upper_bytes());
        if variant != "scatter" {
            match_geometry(&s, &g);
            let i = s.slots.iter().position(|k| k.upper().is_some()).unwrap();
            let key = s.slots[i].key.unwrap();
            for (y, id) in [(72, 10), (80, 0), (80, 10)] {
                g.edits
                    .set(g.terrain, [key[0] * 16 + 8, y, key[1] * 16 + 8], id);
                s.dirty_sections(key, 1 << (y / 16));
                s.focus([0; 2], [0., -1.], [0.; 2]);
                s.preload_batch(&g.edits, usize::MAX, |_, _| {});
                match_geometry(&s, &g);
            }
        } else {
            assert!(s.detail_limited && s.stats.rejected > 0);
            for (slot, old) in s.slots.iter().zip(&reference.slots) {
                assert_eq!(slot.key, old.key);
                assert!(slot.mesh.vertices == old.mesh.vertices);
            }
        }
    }
}

#[cfg(feature = "spans")]
#[test]
fn early_sharing_keeps_scattered_materials_through_edits_and_return() {
    let mut g = world(224);
    scatter(&mut g);
    for path in [
        farcraft::stream::Path::Standard,
        farcraft::stream::Path::Crest,
    ] {
        let mut s = Stream::new(g.terrain, 6, DETAIL_LIMIT);
        s.path = path;
        s.allocation = Allocation::EarlySpans;
        s.focus([0; 2], [0., -1.], [0.; 2]);
        s.preload_balanced(&g.edits, |_, _| {});
        assert_eq!((s.stats.generated, s.stats.rejected), (169, 0));
        assert!(s.uses_grid_reserve() && !s.detail_limited);
        match_geometry(&s, &g);
        let key = s
            .slots
            .iter()
            .find(|slot| slot.upper().is_some_and(|l| l.private_bytes() > 0))
            .unwrap()
            .key
            .unwrap();
        let p = g.edits.region(key)[0].cell;
        let old = g.edits.get(p).unwrap();
        for id in [0, old] {
            g.edits.set(g.terrain, p, id);
            s.dirty_sections(key, 1 << (p[1] / 16));
            s.focus([0; 2], [0., -1.], [0.; 2]);
            s.preload_batch(&g.edits, usize::MAX, |_, _| {});
            match_geometry(&s, &g);
        }
        for center in [[-1, -1], [13, -2], [0, 0]] {
            s.focus(center, [0., -1.], [0.; 2]);
            if center == [13, -2] {
                assert_eq!((s.shared_bytes(), s.local_upper_bytes()), (0, 0));
            }
            s.preload_batch(&g.edits, usize::MAX, |_, _| {});
            assert!(!s.detail_limited);
            match_geometry(&s, &g);
        }
    }
}

#[cfg(feature = "spans")]
#[test]
fn changing_only_the_last_exposed_quad_of_a_real_section() {
    let mut g = world(224);
    prefix(&mut g);
    for allocation in [Allocation::Spans, Allocation::EarlySpans] {
        let s = balanced(&g, allocation);
        assert_eq!((s.stats.generated, s.stats.rejected), (169, 0));
        assert!(s.local_upper_bytes() > 0);
        let mut changed = 0;
        for upper in s.slots.iter().filter_map(|s| s.upper()) {
            // Along the outer edge, shading can differ on other faces too.
            if upper.private_vertices().len() != 4 {
                continue;
            }
            let mut actual = Vec::new();
            upper.all(|v| actual.extend_from_slice(v));
            let base = &upper.template().vertices;
            let last = base.len() - 4;
            assert!(actual[..last] == base[..last]);
            assert_ne!(actual[last].pad, base[last].pad);
            changed += 1;
        }
        assert!(changed > 0);
        match_geometry(&s, &g);
    }
}

#[cfg(feature = "span-five")]
#[test]
fn five_runs_recover_all_chunks_and_release_every_template() {
    for n in [224, 256] {
        let mut g = world(n);
        scatter(&mut g);
        let mut s = balanced(&g, Allocation::FiveSpans);
        assert_eq!((s.stats.generated, s.stats.rejected), (169, 0));
        assert_eq!(s.uses_grid_reserve(), n == 256);
        match_geometry(&s, &g);
        s.focus([13, -4], [0., -1.], [0.; 2]);
        assert_eq!((s.shared_bytes(), s.local_upper_bytes()), (0, 0));
        s.focus([0; 2], [0., -1.], [0.; 2]);
        s.preload_batch(&g.edits, usize::MAX, |_, _| {});
        match_geometry(&s, &g);
    }
}
