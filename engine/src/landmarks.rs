//! Sparse silhouettes in the transition from near voxels to the height grid.
use crate::{
    edit::Edits,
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

impl Landmarks {
    pub fn update(&mut self, s: &Stream, e: &Edits, dirty: bool) -> bool {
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
        for change in e.0.iter().rev() {
            let [x, y, z] = change.cell;
            let m = change.material;
            let [a, b] = key(x, z);
            let d = (a - s.center[0]).abs().max((b - s.center[1]).abs());
            if m == 0 || d <= s.radius || d > 32 {
                continue;
            }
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
