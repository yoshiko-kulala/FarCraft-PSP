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
    #[cfg(feature = "me-lab")]
    pub(crate) fn section_length(&self, y: i32) -> usize {
        self.counts[y as usize / 16]
            .iter()
            .map(|n| *n as usize * 4)
            .sum()
    }
    #[cfg(feature = "me-lab")]
    pub(crate) fn copy_all(&mut self, src: &Mesh) {
        self.vertices.clear();
        self.vertices.extend_from_slice(&src.vertices);
        self.counts = src.counts;
        self.height = src.height;
    }
    pub fn clear(&mut self) {
        self.vertices.clear();
        self.counts = [[0; 6]; 6];
        self.height = 0;
    }
    /// Only faces whose outward half-space contains the eye can be seen.
    /// Adjacent accepted slices share an indexed draw. The test uses local
    /// coordinates, so the same planes apply after rebasing the camera.
    pub fn facing<'a>(&'a self, eye: [f32; 3], draw: impl FnMut(&'a [Vertex])) {
        self.filtered(eye, |_| true, draw)
    }
    pub fn filtered<'a>(
        &'a self,
        eye: [f32; 3],
        mut visible: impl FnMut(usize) -> bool,
        mut draw: impl FnMut(&'a [Vertex]),
    ) {
        let mut base = 0usize;
        let mut range = 0..0;
        for (section, counts) in self.counts.iter().enumerate() {
            if base == self.vertices.len() {
                break;
            }
            if !visible(section) {
                base += 4 * counts.iter().map(|v| *v as usize).sum::<usize>();
                continue;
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
    fn push<const FIXED: bool>(&mut self, face: Face, y: i32, section: &Section) -> bool {
        self.counts[y as usize / 16][face.dir as usize] += 1;
        let tint = shade(face.material, face.dir);
        let soil = shade(2, face.dir);
        let band = crate::voxel::band(face.material, face.dir);
        let side = matches!(face.material, 1 | 8) && face.dir != 3;
        let vertical = matches!(face.dir, 1 | 4);
        let (w, h) = if face.dir & 1 == 0 {
            (face.height, face.width)
        } else {
            (face.width, face.height)
        };
        for (i, [x, dy, z]) in face.corners().iter().copied().enumerate() {
            let mut u = (i as u8 & 1) * w;
            let mut v = (i as u8 >> 1) * h;
            let mut span = h;
            if vertical || (matches!(face.dir, 2 | 3) && h > w) {
                core::mem::swap(&mut u, &mut v);
                span = w;
            }
            let mut color = if side && v == 0 { soil } else { tint };
            // Sample the two side cells and diagonal above each exposed corner.
            // The one-cell apron makes the shading continuous across sections.
            if face.dir == 3 && face.material != 5 {
                let b = (x as usize + 1) + (z as usize + 1) * 18 + (dy as usize + 1) * 324;
                let blocked = (section.0[b] != 0) as u32
                    + (section.0[b - 1] != 0) as u32
                    + (section.0[b - 18] != 0) as u32
                    + (section.0[b - 19] != 0) as u32;
                let k = 255 - 15 * blocked;
                color = (((color & 0xff00ff) * k >> 8) & 0xff00ff)
                    | (((color & 0xff00) * k >> 8) & 0xff00);
            }
            let color = rgb565(color);
            let tex_v = if v == 0 { span.min(2) * 8 } else { 0 };
            // This local guard also rules out the allocator branch of Vec::push
            // in the ME instantiation. Check the optimized call graph after linking.
            if FIXED && self.vertices.len() >= self.vertices.capacity() {
                return false;
            }
            self.vertices.push(Vertex {
                uv: [u * 8, band * 16 + tex_v],
                color,
                xyz: [x as i8, (y + dy as i32) as i8, z as i8],
                pad: face.material,
            });
        }
        true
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
        self.append_impl::<false>(s, y, limit)
    }
    // Reserved output only. A failed append must be discarded by the caller.
    #[cfg(feature = "me-lab")]
    pub fn append_fixed(&mut self, s: &Section, y: i32, limit: usize) -> bool {
        if self.vertices.len() % 4 != 0 || !(0..96).contains(&y) || y % 16 != 0 {
            return false;
        }
        self.append_impl::<true>(s, y, limit.min(self.vertices.capacity() / 4))
    }
    fn append_impl<const FIXED: bool>(&mut self, s: &Section, y: i32, limit: usize) -> bool {
        let mut ok = true;
        meshing::mesh(s, Method::Binary, |q| {
            if self.quads() >= limit {
                ok = false;
            } else {
                self.height = self.height.max((y + 16) as u8);
                ok &= self.push::<FIXED>(q, y, s);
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
        assert!(work.generate(Terrain::classic(seed), -16, 16));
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
        assert!(w.generate(Terrain::classic(seed), 0, 0));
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

#[cfg(all(test, feature = "me-lab"))]
#[test]
fn fixed_output_rejects_capacity_without_growth() {
    let mut s = Section::default();
    s.fill(|x, y, z| if (x + y + z) & 1 == 0 { 3 } else { 0 });
    for n in [0, 3, 4, 517, 8192] {
        let mut m = Mesh::default();
        m.vertices.reserve_exact(n);
        let old = (m.vertices.as_ptr(), m.vertices.capacity());
        assert!(!m.append_fixed(&s, 0, 2048));
        assert_eq!((m.vertices.as_ptr(), m.vertices.capacity()), old);
        assert!(m.vertices.len() <= old.1 && m.vertices.len() % 4 == 0);
    }
    s.fill(|x, y, z| if x == 0 && y == 2 && z == 5 { 3 } else { 0 });
    let mut m = Mesh::default();
    m.vertices.reserve_exact(24);
    let mut cpu = Mesh::default();
    assert!(cpu.append(&s, 16, 6));
    assert!(m.append_fixed(&s, 16, 6));
    assert_eq!(cpu.vertices, m.vertices);
    assert_eq!(cpu.counts, m.counts);
    assert!(!m.append_fixed(&s, 96, 6));
}
