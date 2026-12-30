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

fn generate(g: &Game, budget: usize, pack: Allocation) -> Stream {
    let mut s = Stream::new(g.terrain, 6, budget);
    s.allocation = pack;
    s.focus([0, 0], [0., -1.], [0.; 2]);
    assert_eq!(s.preload_batch(&g.edits, usize::MAX, |_, _| {}), 0);
    s
}

fn reserved(g: &Game) -> Stream {
    let mut s = Stream::new(g.terrain, 6, DETAIL_LIMIT);
    s.allocation = Allocation::Defer;
    s.focus([0, 0], [0., -1.], [0.; 2]);
    s.preload_balanced(&g.edits, |_, _| {});
    s
}

fn main() {
    if let Some(output) = std::env::args().nth(1) {
        let n = std::env::args().nth(2).unwrap().parse().unwrap();
        assert!(matches!(n, 96 | 128 | 175 | 192 | 224));
        let g = world(n);
        let compare_reserve = std::env::args().nth(3).as_deref() == Some("--reserve");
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
