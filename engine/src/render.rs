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
}
impl Mesh {
    pub fn bytes(&self) -> usize {
        self.vertices.capacity() * size_of::<Vertex>()
    }
    pub fn quads(&self) -> usize {
        self.vertices.len() / 4
    }
    fn push(&mut self, face: Face, y: i32) {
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
    // A failed replacement is never installed. Keep the old geometry or LOD.
    pub fn append(&mut self, s: &Section, y: i32, limit: usize) -> bool {
        let mut ok = true;
        meshing::mesh(s, Method::Binary, |q| {
            if self.quads() == limit {
                ok = false;
            } else {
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
        self.mesh.vertices.clear();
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
