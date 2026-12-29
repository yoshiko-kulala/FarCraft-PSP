//! Geometry shared by the device renderer and the host streaming tests.
use crate::{
    chunk::Section,
    meshing::{self, Face, Method},
    terrain::{Terrain, Tile},
    voxel::shade,
};
use alloc::vec::Vec;
pub const BATCH: usize = 4096;
pub const LIMIT_QUADS: usize = 24576;
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Vertex {
    pub uv: [u8; 2],
    pub color: u16,
    pub xyz: [i8; 3],
    pub pad: u8,
}
pub fn rgb565(c: u32) -> u16 {
    ((c & 0xf8) >> 3 | (c & 0xfc00) >> 5 | (c & 0xf80000) >> 8) as u16
}
pub fn indices() -> Vec<u16> {
    (0..BATCH as u16)
        .flat_map(|i| [0, 1, 2, 2, 1, 3].map(move |a| 4 * i + a))
        .collect()
}
#[derive(Default)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    counts: [[u16; 6]; 6],
    pub height: u8,
}
impl Mesh {
    pub fn clear(&mut self) {
        self.vertices.clear();
        self.counts = [[0; 6]; 6];
        self.height = 0;
    }
    /// Only faces whose outward half-space contains the eye can be seen.
    /// Adjacent accepted slices share an indexed draw. The test uses local
    /// coordinates, so the same planes apply after rebasing the camera.
    pub fn facing<'a>(&'a self, eye: [f32; 3], mut draw: impl FnMut(&'a [Vertex])) {
        let mut base = 0usize;
        let mut range = 0..0;
        for (section, counts) in self.counts.iter().enumerate() {
            if base == self.vertices.len() {
                break;
            }
            for (dir, &count) in counts.iter().enumerate() {
                if count == 0 {
                    continue;
                }
                let axis = dir / 2;
                let e = eye[axis];
                let min = if axis == 1 { section as f32 * 16. } else { 0. };
                let end = base + 4 * count as usize;
                let mut lo = base;
                let mut hi = end;
                if dir % 2 == 0 {
                    if e > min + 16.0 {
                        lo = hi;
                    } else if e > min {
                        lo += 4 * self.vertices[base..end]
                            .as_chunks::<4>()
                            .0
                            .partition_point(|q| (q[0].xyz[axis] as f32) < e);
                    }
                } else if e < min {
                    hi = lo;
                } else if e < min + 16. {
                    hi = base
                        + 4 * self.vertices[base..end]
                            .as_chunks::<4>()
                            .0
                            .partition_point(|q| (q[0].xyz[axis] as f32) <= e);
                }
                if lo < hi {
                    if range.end != lo {
                        if !range.is_empty() {
                            draw(&self.vertices[range]);
                        }
                        range = lo..hi;
                    } else {
                        range.end = hi;
                    }
                }
                base = end;
            }
        }
        if !range.is_empty() {
            draw(&self.vertices[range]);
        }
        debug_assert_eq!(base, self.vertices.len());
    }
    pub fn bytes(&self) -> usize {
        self.vertices.capacity() * size_of::<Vertex>()
    }
    pub fn quads(&self) -> usize {
        self.vertices.len() / 4
    }
    fn push(&mut self, face: Face, y: i32) {
        self.counts[y as usize / 16][face.dir as usize] += 1;
        let color = rgb565(shade(face.material, face.dir));
        let (w, h) = if face.dir & 1 == 0 {
            (face.height, face.width)
        } else {
            (face.width, face.height)
        };
        for (i, [x, dy, z]) in face.corners().iter().copied().enumerate() {
            self.vertices.push(Vertex {
                uv: [(i as u8 & 1) * w * 8, (i as u8 >> 1) * h * 8],
                color,
                xyz: [x as i8, (y + dy as i32) as i8, z as i8],
                pad: 0,
            });
        }
    }
    // Append a clean section in the same order as meshing from scratch.
    pub(crate) fn copy_section(&mut self, old: &Self, y: i32, limit: usize) -> bool {
        let i = y as usize / 16;
        let count = |n: &u16| *n as usize;
        let n = old.counts[i].iter().map(count).sum::<usize>();
        if self.quads() + n > limit {
            return false;
        }
        if n != 0 {
            let start = old.counts[..i].iter().flatten().map(count).sum::<usize>();
            self.vertices
                .extend_from_slice(&old.vertices[4 * start..4 * (start + n)]);
            self.counts[i] = old.counts[i];
            self.height = self.height.max((y + 16) as u8);
        }
        true
    }
    // A failed replacement is never installed. Keep the old geometry or LOD.
    pub fn append(&mut self, s: &Section, y: i32, limit: usize) -> bool {
        let mut ok = true;
        meshing::mesh(s, Method::Binary, |q| {
            if self.quads() == limit {
                ok = false;
            } else {
                self.height = self.height.max((y + 16) as u8);
                self.push(q, y);
            }
        });
        ok
    }
}

#[derive(Default)]
pub struct Work {
    pub section: Section,
    pub tile: Tile,
    pub mesh: Mesh,
}
impl Work {
    pub fn generate(&mut self, t: Terrain, x: i32, z: i32) -> bool {
        self.tile.generate(t, x, z);
        self.mesh.clear();
        for y in (0..=self.tile.max_height()).step_by(16) {
            self.tile.fill(&mut self.section, y);
            if !self.mesh.append(&self.section, y, LIMIT_QUADS) {
                return false;
            }
        }
        true
    }
}

#[test]
fn bounds_and_index_order() {
    assert_eq!(size_of::<Vertex>(), 8);
    let idx = indices();
    assert_eq!(*idx.iter().max().unwrap() as usize, BATCH * 4 - 1);
    let mut work = Work::default();
    work.section.fill(|x, y, z| ((x + y + z) & 1) as u8);
    assert!(!work.mesh.append(&work.section, 0, 128));
    assert_eq!(work.mesh.quads(), 128);
    for seed in [7, 73, 971] {
        assert!(work.generate(Terrain(seed), -16, 16));
        assert!(work
            .mesh
            .vertices
            .iter()
            .all(|v| v.xyz[1] >= 0 && v.xyz[1] <= 96));
    }
}

#[test]
fn facing_matches_per_quad_normals() {
    let mut w = Work::default();
    for seed in [7, 73, 971] {
        assert!(w.generate(Terrain(seed), 0, 0));
        for eye in [
            [0., 0., 0.],
            [8.5, 35.5, 8.5],
            [-5., 200., 16.],
            [18., 26., -1.],
            [3.6, 18.2, 8.0],
        ] {
            let mut actual = Vec::new();
            let mut expected = Vec::new();
            w.mesh.facing(eye, |v| actual.extend_from_slice(v));
            for q in w.mesh.vertices.chunks_exact(4) {
                let [a, b, c] = [q[0].xyz, q[1].xyz, q[2].xyz].map(|v| v.map(|x| x as f32));
                let axis = (0..3).find(|&i| a[i] == b[i] && a[i] == c[i]).unwrap();
                let (i, j) = ((axis + 1) % 3, (axis + 2) % 3);
                let sign = (b[i] - a[i]) * (c[j] - a[j]) - (b[j] - a[j]) * (c[i] - a[i]);
                if sign * (eye[axis] - a[axis]) >= 0. {
                    expected.extend_from_slice(q);
                }
            }
            assert_eq!(actual.len(), expected.len());
            assert_eq!(actual, expected);
        }
    }
}
