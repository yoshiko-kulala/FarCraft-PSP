//! Geometry shared by the device renderer and the host streaming tests.
use crate::{
    chunk::Section,
    meshing::{self, Face, Method},
    terrain::{Terrain, Tile},
    voxel::shade,
};
mod layer;
#[cfg(feature = "molten-motion")]
pub mod molten;
use alloc::vec::Vec;
pub use layer::Layer;
pub const BATCH: usize = 4096;
pub const LIMIT_QUADS: usize = 24576;
#[repr(C)]
#[cfg_attr(feature = "span-align", repr(align(4)))]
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
// A detector, turnout or chunk boundary can split a long deck into
// individual squares. Include the one-cell rise/fall used by trolley().
#[cfg(feature = "equipment")]
fn east_west(face: Face, section: &Section) -> bool {
    use crate::chunk::{OFFSET, STEPS};
    if face.dir != 3 || face.width != 1 || face.height != 1 || !crate::rail::track(face.material) {
        return false;
    }
    let [x, y, z] = face.origin.map(usize::from);
    let i = OFFSET + x + y * STEPS[1] + z * STEPS[2];
    let track = |i: usize| {
        [i, i + STEPS[1], i - STEPS[1]]
            .into_iter()
            .any(|j| crate::rail::track(section.0[j])) as u8
    };
    track(i - 1) + track(i + 1) > track(i - STEPS[2]) + track(i + STEPS[2])
}

#[derive(Default)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    counts: [[u16; 6]; 6],
    pub(crate) open: [u8; 6],
    pub height: u8,
}
impl Mesh {
    pub fn clear(&mut self) {
        self.vertices.clear();
        self.counts = [[0; 6]; 6];
        self.open = [63; 6];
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
        visible: impl FnMut(usize) -> bool,
        mut draw: impl FnMut(&'a [Vertex]),
    ) {
        self.ranges::<false>(eye, visible, |_| [[0.; 2]; 3], |r| draw(&self.vertices[r]))
    }
    pub fn cropped<'a>(
        &'a self,
        eye: [f32; 3],
        mask: u8,
        limits: impl FnMut(usize) -> [[f32; 2]; 3],
        mut draw: impl FnMut(&'a [Vertex]),
    ) {
        self.ranges::<true>(
            eye,
            |i| mask & (1 << i) != 0,
            limits,
            |r| draw(&self.vertices[r]),
        )
    }
    fn ranges<const CROP: bool>(
        &self,
        eye: [f32; 3],
        mut visible: impl FnMut(usize) -> bool,
        mut limits: impl FnMut(usize) -> [[f32; 2]; 3],
        mut draw: impl FnMut(core::ops::Range<usize>),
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
            if CROP && counts.iter().all(|&v| v == 0) {
                continue;
            }
            let bounds = limits(section);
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
                if CROP {
                    // Faces of one direction are sorted by plane coordinate.
                    // Only a contiguous slice can pass both the eye and
                    // frustum tests. Preserve its original triangle order.
                    let [mut a, mut b] = bounds[axis];
                    if dir % 2 == 0 {
                        a = a.max(e);
                    } else {
                        b = b.min(e);
                    }
                    if a > b {
                        lo = hi;
                    } else {
                        let faces = self.vertices[base..end].as_chunks::<4>().0;
                        if a > min {
                            lo += 4 * faces.partition_point(|q| (q[0].xyz[axis] as f32) < a);
                        }
                        if b < min + 16. {
                            hi = base + 4 * faces.partition_point(|q| (q[0].xyz[axis] as f32) <= b);
                        }
                    }
                } else if dir % 2 == 0 {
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
                            draw(range);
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
            draw(range);
        }
        debug_assert_eq!(base, self.vertices.len());
    }
    pub fn bytes(&self) -> usize {
        self.vertices.capacity() * size_of::<Vertex>()
    }
    pub fn quads(&self) -> usize {
        self.vertices.len() / 4
    }
    pub(crate) fn push(&mut self, face: Face, y: i32, section: &Section) {
        self.counts[y as usize / 16][face.dir as usize] += 1;
        let tint = shade(face.material, face.dir);
        let soil = shade(2, face.dir);
        let (row, extent) = crate::voxel::surface(face.material, face.dir);
        let side = matches!(face.material, 1 | 8) && face.dir != 3;
        let vertical = matches!(face.dir, 1 | 4);
        #[cfg(feature = "equipment")]
        let vertical = vertical || east_west(face, section);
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
            let tex_v = if v == 0 { (span * 8).min(extent) } else { 0 };
            self.vertices.push(Vertex {
                uv: [u * 8, row + tex_v],
                color,
                xyz: [x as i8, (y + dy as i32) as i8, z as i8],
                pad: face.material,
            });
        }
    }
    // Sections are emitted bottom to top. The last nonempty section can
    // be separated without changing the order of a single triangle.
    fn tail(&self) -> Option<(usize, usize)> {
        let row = (self.height as usize / 16).checked_sub(1)?;
        let n = self.counts[row].iter().map(|&n| n as usize).sum::<usize>();
        (n >= 256).then(|| (row, self.vertices.len() - 4 * n))
    }
    pub(crate) fn same_tail(&self, other: &Self) -> bool {
        if self.height != other.height {
            return false;
        }
        let Some((row, start)) = self.tail() else {
            return false;
        };
        let n = self.vertices.len() - start;
        self.counts[row] == other.counts[row]
            && other.vertices.len() >= n
            && self.vertices[start..] == other.vertices[other.vertices.len() - n..]
    }
    pub(crate) fn split_tail(
        &mut self,
        known: Option<&alloc::rc::Rc<Self>>,
    ) -> Option<alloc::rc::Rc<Self>> {
        let (row, start) = self.tail()?;
        let mut prefix = Vec::new();
        prefix.try_reserve_exact(start).ok()?;
        prefix.extend_from_slice(&self.vertices[..start]);
        let upper = if let Some(known) = known {
            known.clone()
        } else {
            let mut piece = Mesh::default();
            piece
                .vertices
                .try_reserve_exact(self.vertices.len() - start)
                .ok()?;
            piece.vertices.extend_from_slice(&self.vertices[start..]);
            piece.counts[row] = self.counts[row];
            piece.height = self.height;
            piece.open[row] = self.open[row];
            alloc::rc::Rc::new(piece)
        };
        self.vertices = prefix;
        // Keep the combined height for the chunk frustum test.
        self.counts[row] = [0; 6];
        Some(upper)
    }
    // Append a clean section in the same order as meshing from scratch.
    pub(crate) fn copy_section(&mut self, old: &Self, y: i32, limit: usize) -> bool {
        let i = y as usize / 16;
        let count = |n: &u16| *n as usize;
        self.open[i] = old.open[i];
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
    // Keep the original binary greedy emission order. Stage at most
    // 14 KiB of rectangles. A failed plan leaves every vertex untouched.
    pub(crate) fn append_planned(
        &mut self,
        s: &Section,
        y: i32,
        limit: usize,
        faces: &mut Vec<Face>,
    ) -> bool {
        const MAX_FACES: usize = 2048;
        faces.clear();
        if faces.try_reserve_exact(MAX_FACES).is_err() {
            return false;
        }
        let mut overflow = false;
        meshing::mesh(s, Method::Binary, |q| {
            if faces.len() == MAX_FACES {
                overflow = true;
            } else {
                faces.push(q);
            }
        });
        if overflow
            || self.quads() + faces.len() > limit
            || self.vertices.try_reserve_exact(4 * faces.len()).is_err()
        {
            return false;
        }
        if !faces.is_empty() {
            self.height = self.height.max((y + 16) as u8);
            for &q in faces.iter() {
                self.push(q, y, s);
            }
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
                self.push(q, y, s);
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
fn face_staging_falls_back_before_changing_an_existing_section() {
    let mut mesh = Mesh::default();
    let mut scratch = Vec::new();
    let mut simple = Section::default();
    simple.set(5, 5, 5, 10);
    assert!(mesh.append(&simple, 0, LIMIT_QUADS));
    let before = mesh.vertices.clone();
    let counts = mesh.counts;
    let mut dense = Section::default();
    dense.fill(|x, y, z| ((x + y + z) & 1) as u8);
    assert!(!mesh.append_planned(&dense, 16, LIMIT_QUADS, &mut scratch));
    assert!(!mesh.append_planned(&simple, 16, 11, &mut scratch));
    assert_eq!(mesh.vertices, before);
    assert_eq!(mesh.counts, counts);
    assert_eq!(mesh.height, 16);
    assert!(mesh.append(&dense, 16, LIMIT_QUADS));
    assert!(mesh.append_planned(&simple, 32, LIMIT_QUADS, &mut scratch));
    let mut normal = Mesh::default();
    for (y, s) in [(0, &simple), (16, &dense), (32, &simple)] {
        assert!(normal.append(s, y, LIMIT_QUADS));
    }
    assert_eq!(mesh.height, normal.height);
    assert_eq!(mesh.counts, normal.counts);
    assert!(mesh.vertices == normal.vertices);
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

#[cfg(all(test, feature = "equipment"))]
#[test]
fn single_detector_matches_track_axis_across_the_apron() {
    use crate::rail::{DETECT, RAIL};
    let mut mesh = Mesh::default();
    for horizontal in [true, false] {
        for dy in [-1, 0, 1] {
            for edge in [0, 15] {
                let mut section = Section::default();
                let side = if edge == 0 { -1 } else { 16 };
                section.set(edge, edge, edge, DETECT);
                if horizontal {
                    section.set(side, edge + dy, edge, RAIL);
                } else {
                    section.set(edge, edge + dy, side, RAIL);
                }
                mesh.clear();
                assert!(mesh.append(&section, 0, LIMIT_QUADS));
                let top = mesh
                    .vertices
                    .chunks_exact(4)
                    .find(|q| q.iter().all(|v| v.xyz[1] as i32 == edge + 1))
                    .unwrap();
                let axis = if horizontal { 0 } else { 2 };
                for v in top {
                    assert_eq!(v.uv[0], (v.xyz[axis] as i32 - edge) as u8 * 8);
                }
            }
        }
    }
}
