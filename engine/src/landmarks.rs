//! Sparse silhouettes in the transition from near voxels to the height grid.
use crate::{
    edit::{Change, Edits},
    lod::FarVertex,
    render::rgb565,
    stream::{key, Key, Stream},
    terrain::hash,
    voxel::shade,
};
use alloc::vec::Vec;

#[derive(Default)]
pub struct Landmarks {
    pub vertices: Vec<FarVertex>,
    center: Option<Key>,
    trees: Vec<([i32; 3], u8)>,
    pub capped: bool,
}

// The save order is chunk x, chunk z, then position. Walk backwards
// to preserve the original 512-cell cutoff even across negative chunks.
fn distant<const RANGES: bool>(
    mut rest: &[Change],
    [cx, cz]: Key,
    radius: i32,
) -> impl Iterator<Item = &Change> {
    let chunk = |c: &Change| key(c.cell[0], c.cell[2]);
    // Narrow the x interval just once. A second pass within each x
    // column pays for itself only when long runs share the same z range.
    if RANGES {
        let left = (cx - 32) * 16;
        let right = (cx + 33) * 16;
        if rest.last().is_some_and(|c| c.cell[0] >= right) {
            rest = &rest[..rest.partition_point(|c| c.cell[0] < right)];
        }
        if rest.first().is_some_and(|c| c.cell[0] < left) {
            rest = &rest[rest.partition_point(|c| c.cell[0] < left)..];
        }
    }
    core::iter::from_fn(move || {
        while let Some((cell, tail)) = rest.split_last() {
            rest = tail;
            let [x, z] = chunk(cell);
            let d = (x - cx).abs().max((z - cz).abs());
            if d > radius && d <= 32 {
                if cell.material != 0 {
                    return Some(cell);
                }
                continue;
            }
            if !RANGES || rest.len() < 64 || rest.len() % 32 != 0 {
                continue;
            }
            // Sample once per 32 entries before paying for a binary search.
            let prev = chunk(&rest[rest.len() - 32]);
            if prev[0] != x {
                continue;
            }
            let first_z = if z > cz + 32 {
                cz + 33
            } else if z < cz - 32 {
                i32::MIN
            } else {
                cz - radius
            };
            if prev[1] >= first_z {
                rest = &rest[..rest.partition_point(|c| chunk(c) < [x, first_z])];
            }
        }
        None
    })
}

impl Landmarks {
    pub fn update(&mut self, s: &Stream, e: &Edits, dirty: bool) -> bool {
        self.refresh::<false>(s, e, dirty)
    }

    pub fn indexed(&mut self, s: &Stream, e: &Edits, dirty: bool) -> bool {
        // Small worlds fit in a short sequential scan. Keep the original
        // traversal there and reserve the partition searches for large saves.
        if e.0.len() < 8192 {
            self.update(s, e, dirty)
        } else {
            self.refresh::<true>(s, e, dirty)
        }
    }

    fn refresh<const RANGES: bool>(&mut self, s: &Stream, e: &Edits, dirty: bool) -> bool {
        if self.center == Some(s.center) && !dirty {
            return false;
        }
        let [cx, cz] = s.center.map(|a| a * 16);
        if self.center != Some(s.center) {
            // Reuse the same tree anchors as the detailed terrain. A thin
            // outer ring limits both cold-start work and submission count.
            let old = self.center;
            self.trees.retain(|&([x, _, z], _)| {
                let [a, b] = key(x, z);
                (a - s.center[0]).abs().max((b - s.center[1]).abs()) <= 12
            });
            for dz in -12i32..=12 {
                for dx in -12i32..=12 {
                    let [a, b] = [s.center[0] + dx, s.center[1] + dz];
                    if (a + b).rem_euclid(2) != 0
                        || old.is_some_and(|[u, v]| (u - a).abs().max((v - b).abs()) <= 12)
                    {
                        continue;
                    }
                    let seed = hash(s.terrain.seed ^ 911, 2 * a, 2 * b);
                    let x = a * 16 + 2 + (seed & 3) as i32;
                    let z = b * 16 + 2 + ((seed >> 2) & 3) as i32;
                    let c = s.terrain.column(x, z);
                    if c.trunk != 0 {
                        self.trees.push(([x, c.crown as i32 + 1, z], c.leaves));
                    }
                }
            }
            self.center = Some(s.center);
        }
        self.vertices.clear();
        let vertices = &mut self.vertices;
        let mut quad = |p: [[i32; 3]; 4], m: u8, face: u8| {
            let color = rgb565(shade(m, face));
            for pt in p {
                vertices.push(FarVertex {
                    color,
                    xyz: pt.map(|v| (v * 16) as i16),
                });
            }
        };
        for &([x, y, z], m) in &self.trees {
            let [a, b] = key(x, z);
            if (s.center[0] - a).abs().max((s.center[1] - b).abs()) <= s.radius {
                continue;
            }
            let (x, z) = (x - cx, z - cz);
            quad(
                [
                    [x - 2, y - 5, z],
                    [x + 2, y - 5, z],
                    [x - 1, y, z],
                    [x + 1, y, z],
                ],
                m,
                3,
            );
            quad(
                [
                    [x, y - 5, z - 2],
                    [x, y - 5, z + 2],
                    [x, y, z - 1],
                    [x, y, z + 1],
                ],
                m,
                5,
            );
        }
        self.capped = false;
        let mut n = 0;
        for change in distant::<RANGES>(&e.0, s.center, s.radius) {
            let [x, y, z] = change.cell;
            let m = change.material;
            if n == 512 {
                self.capped = true;
                break;
            }
            let (x, z) = (x - cx, z - cz);
            let (xx, zz) = (x + 1, z + 1);
            let (u, v) = (if x > 8 { x } else { xx }, if z > 8 { z } else { zz });
            quad(
                [
                    [x, y + 1, z],
                    [xx, y + 1, z],
                    [x, y + 1, zz],
                    [xx, y + 1, zz],
                ],
                m,
                3,
            );
            quad([[u, y, z], [u, y, zz], [u, y + 1, z], [u, y + 1, zz]], m, 1);
            quad([[x, y, v], [xx, y, v], [x, y + 1, v], [xx, y + 1, v]], m, 4);
            n += 1;
        }
        true
    }
}

#[test]
fn distant_edits_appear_and_return_to_detail() {
    let t = crate::terrain::Terrain::classic(7);
    let mut s = Stream::new(t, 6, 8 << 20);
    let mut marks = Landmarks::default();
    let mut e = Edits::default();
    s.focus([0, 0], [0., -1.], [0.; 2]);
    assert!(marks.update(&s, &e, false));
    let n = marks.vertices.len();
    assert!(n > 0);
    assert!(!marks.update(&s, &e, false));
    assert!(e.set(t, [176, 95, 8], 10));
    marks.update(&s, &e, true);
    assert_eq!(marks.vertices.len(), n + 12);
    s.focus([11, 0], [0., -1.], [0.; 2]);
    marks.update(&s, &e, false);
    assert!(marks.vertices.iter().all(|v| v.xyz[1] < 96 * 16));
}

#[test]
fn ranges_preserve_full_edit_order_air_and_truncation() {
    use crate::edit::{order, MAX_EDITS};
    let mut entries = Vec::new();
    for i in 0..MAX_EDITS as i32 {
        let (x, z) = match i % 5 {
            0 => (-10_000 + i / 16, i % 16),
            1 => (5_000 + i / 16, i % 16),
            2 => (i % 70 - 35, 2000 - i / 70),
            3 => (i % 70 - 35, -2000 - i / 70),
            _ => (i % 1133 - 565, i / 1133 - 33),
        };
        entries.push(Change {
            cell: [x, 64, z],
            material: if i % 7 == 0 { 0 } else { 10 },
        });
    }
    entries.sort_unstable_by_key(|c| order(c.cell));
    assert!(entries
        .windows(2)
        .all(|p| order(p[0].cell) < order(p[1].cell)));
    let e = Edits(entries);
    let mut uncapped = false;
    let mut capped = false;
    for r in [4, 6, 8] {
        let mut s = Stream::new(crate::terrain::Terrain::islands(7), r, 8 << 20);
        let (mut full, mut trial) = (Landmarks::default(), Landmarks::default());
        for center in [
            [0, 0],
            [1, 1],
            [-1, -1],
            [-32, 0],
            [32, 32],
            [52, -31],
            [1, 108],
            [-540, 2],
            [999, 999],
        ] {
            let all = e.0.iter().rev().filter(|entry| {
                let [x, z] = key(entry.cell[0], entry.cell[2]);
                let d = (x - center[0]).abs().max((z - center[1]).abs());
                d > r && d <= 32 && entry.material != 0
            });
            assert!(distant::<true>(&e.0, center, r).eq(all));
            s.focus(center, [0., -1.], [0.; 2]);
            full.update(&s, &e, true);
            trial.indexed(&s, &e, true);
            assert_eq!(trial.vertices, full.vertices);
            assert_eq!(trial.capped, full.capped);
            capped |= trial.capped;
            uncapped |= !trial.capped;
        }
    }
    assert!(capped && uncapped);
}
