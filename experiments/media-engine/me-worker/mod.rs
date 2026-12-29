//! No allocation or system calls in the normal execute path. Allocate once on the SC.
use crate::{Error, Job};
use alloc::{boxed::Box, vec::Vec};
use farcraft::{
    chunk::Section,
    lod::FarVertex,
    meshing::{mesh, Face, Method},
    render::{rgb565, Mesh, Vertex},
    terrain::{Terrain, Tile, LIMIT, SEA},
    voxel::{band, shade},
};

pub const QUADS: usize = 2048;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Columns,
    Fill,
    Occupancy,
    Cull,
    Greedy,
    Ao,
    Vertices,
    FarSamples,
    FarVertices,
    Chunk,
    Far,
    FarDirect,
}
pub const PIPELINE: [Stage; 11] = [
    Stage::Columns,
    Stage::Fill,
    Stage::Occupancy,
    Stage::Cull,
    Stage::Greedy,
    Stage::Ao,
    Stage::Vertices,
    Stage::FarSamples,
    Stage::FarVertices,
    Stage::Chunk,
    Stage::Far,
];
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Command {
    pub stage: Stage,
    pub terrain: Terrain,
    pub x: i32,
    pub z: i32,
    pub y: i32,
    pub step: i32,
    pub edit: bool,
}
impl Command {
    pub fn new(terrain: Terrain, x: i32, z: i32) -> Self {
        Self {
            terrain,
            x,
            z,
            y: 16,
            step: 8,
            edit: false,
            stage: Stage::Chunk,
        }
    }
}
pub struct Task {
    pub cmd: Command,
    pub data: Box<Buffers>,
}
pub struct Buffers {
    tile: Tile,
    biomes: [u8; 256],
    section: Section,
    rows: [u32; 324],
    visible: [[u16; 256]; 6],
    faces: Vec<Face>,
    ao: Vec<[u8; 4]>,
    near: Mesh,
    samples: [(i16, u16); 81],
    far: Vec<FarVertex>,
    previous: Option<Command>,
}
impl Task {
    pub fn new(cmd: Command) -> Self {
        let mut near = Mesh::default();
        near.vertices.reserve_exact(4 * QUADS);
        let data = Box::new(Buffers {
            tile: Tile::default(),
            biomes: [0; 256],
            section: Section::default(),
            rows: [0; 324],
            visible: [[0; 256]; 6],
            faces: Vec::with_capacity(QUADS),
            ao: Vec::with_capacity(QUADS),
            near,
            samples: [(0, 0); 81],
            far: Vec::with_capacity(256),
            previous: None,
        });
        Self { cmd, data }
    }
}
impl Job for Task {
    fn execute(&mut self) -> Result<(), Error> {
        let c = self.cmd;
        let d = &mut self.data;
        let prev = d.previous.take();
        if c.x.unsigned_abs() > LIMIT as u32
            || c.z.unsigned_abs() > LIMIT as u32
            || !matches!(c.step, 8 | 16)
            || !(0..96).contains(&c.y)
            || c.y % 16 != 0
        {
            return Err(Error::Invalid);
        }
        use Stage::*;
        let requires = match c.stage {
            Fill => Some(Columns),
            Occupancy => Some(Fill),
            Cull => Some(Occupancy),
            Ao => Some(Greedy),
            Vertices => Some(Ao),
            FarVertices => Some(FarSamples),
            _ => None,
        };
        if let Some(stage) = requires {
            if prev != Some(Command { stage, ..c }) {
                return Err(Error::Invalid);
            }
        }
        match c.stage {
            Columns => {
                d.tile.generate(c.terrain, c.x, c.z);
                for (i, b) in d.biomes.iter_mut().enumerate() {
                    *b = c
                        .terrain
                        .biome(c.x + (i % 16) as i32, c.z + (i / 16) as i32)
                        as u8;
                }
            }
            Fill => d.fill(c, c.y),
            Occupancy => d.occupancy(c.y),
            Cull => d.cull(),
            Greedy => {
                if ![Occupancy, Cull]
                    .iter()
                    .any(|&s| prev == Some(Command { stage: s, ..c }))
                {
                    return Err(Error::Invalid);
                }
                d.faces.clear();
                let mut full = false;
                mesh(&d.section, Method::Binary, |face| {
                    if d.faces.len() < QUADS {
                        d.faces.push(face)
                    } else {
                        full = true
                    }
                });
                if full {
                    d.faces.clear();
                    return Err(Error::Overflow);
                }
            }
            Ao => d.occlusion(),
            Vertices => d.vertices(c.y),
            Chunk => {
                d.tile.generate(c.terrain, c.x, c.z);
                d.near.clear();
                let top = d.tile.max_height().max(if c.edit { 32 } else { 0 });
                for y in (0..=top).step_by(16) {
                    d.fill(c, y);
                    if !d.near.append(&d.section, y, QUADS) {
                        d.near.clear();
                        return Err(Error::Overflow);
                    }
                }
            }
            FarSamples => d.sample_grid(c),
            FarVertices => d.patch(c, false),
            Far => {
                d.sample_grid(c);
                d.patch(c, false)
            }
            FarDirect => d.patch(c, true),
        }
        d.previous = Some(c);
        Ok(())
    }
}
impl Buffers {
    pub fn vertices_ref(&self) -> &[Vertex] {
        &self.near.vertices
    }
    pub fn far_ref(&self) -> &[FarVertex] {
        &self.far
    }
    pub fn biome_map(&self) -> &[u8; 256] {
        &self.biomes
    }
    pub fn section(&self) -> &Section {
        &self.section
    }
    pub fn faces(&self) -> &[Face] {
        &self.faces
    }
    pub fn visible(&self) -> &[[u16; 256]; 6] {
        &self.visible
    }
    pub fn reserved(&self) -> usize {
        size_of::<Self>()
            + 5832
            + self.faces.capacity() * size_of::<Face>()
            + self.ao.capacity() * 4
            + self.near.bytes()
            + self.far.capacity() * size_of::<FarVertex>()
    }
    fn fill(&mut self, c: Command, y: i32) {
        self.tile.fill(&mut self.section, y);
        if c.edit && (-1..=16).contains(&(32 - y)) {
            self.section.set(8, 32 - y, 8, 15);
        }
    }
    fn occupancy(&mut self, base: i32) {
        for (row, mask) in self.rows.iter_mut().enumerate() {
            let mut bits = 0;
            let y = row / 18;
            let z = row % 18;
            for x in 0..18 {
                let value = if x == 0 || y == 0 || z == 0 {
                    self.tile
                        .col(x as i32 - 1, z as i32 - 1)
                        .block(base + y as i32 - 1)
                } else {
                    self.section.get([x - 1, y - 1, z - 1])
                };
                bits |= ((value != 0) as u32) << x;
            }
            *mask = bits;
        }
    }
    fn cull(&mut self) {
        for y in 0..16 {
            for z in 0..16 {
                let r = (y + 1) * 18 + z + 1;
                let bits = self.rows[r];
                let adjacent = [
                    bits << 1,
                    bits >> 1,
                    self.rows[r - 18],
                    self.rows[r + 18],
                    self.rows[r - 1],
                    self.rows[r + 1],
                ];
                for (dst, other) in self.visible.iter_mut().zip(adjacent) {
                    dst[16 * y + z] = ((bits & !other) >> 1) as u16;
                }
            }
        }
    }
    fn occlusion(&mut self) {
        self.ao.clear();
        for f in &self.faces {
            let mut k = [0; 4];
            if f.dir == 3 && f.material != 5 {
                for (i, [x, y, z]) in f.corners().into_iter().enumerate() {
                    let base = (y as usize + 1) * 18 + z as usize + 1;
                    let covered = (self.rows[base] >> x & 3).count_ones()
                        + (self.rows[base - 1] >> x & 3).count_ones();
                    k[i] = 255 - 15 * covered as u8;
                }
            }
            self.ao.push(k);
        }
    }
    fn vertices(&mut self, base: i32) {
        self.near.clear();
        for (f, k) in self.faces.iter().zip(&self.ao) {
            let (w, h) = if f.dir & 1 == 1 {
                (f.width, f.height)
            } else {
                (f.height, f.width)
            };
            let swap = matches!(f.dir, 1 | 4) || (matches!(f.dir, 2 | 3) && h > w);
            for (i, [x, y, z]) in f.corners().into_iter().enumerate() {
                let (u, v, span) = if swap {
                    ((i as u8 >> 1) * h, (i as u8 & 1) * w, w)
                } else {
                    ((i as u8 & 1) * w, (i as u8 >> 1) * h, h)
                };
                let soil = matches!(f.material, 1 | 8) && f.dir != 3 && v == 0;
                let mut color = shade(if soil { 2 } else { f.material }, f.dir);
                let gain = k[i] as u32;
                if gain != 0 {
                    color = ((color & 0xff00ff) * gain >> 8 & 0xff00ff)
                        | ((color & 0xff00) * gain >> 8 & 0xff00);
                }
                self.near.vertices.push(Vertex {
                    uv: [
                        8 * u,
                        16 * band(f.material, f.dir) + if v == 0 { 8 * span.min(2) } else { 0 },
                    ],
                    color: rgb565(color),
                    xyz: [x as i8, (base + y as i32) as i8, z as i8],
                    pad: f.material,
                });
            }
        }
    }
    fn sample_grid(&mut self, c: Command) {
        for z in 0..=64 / c.step {
            for x in 0..=64 / c.step {
                self.samples[(z * 9 + x) as usize] = sample(c, x, z);
            }
        }
    }
    fn patch(&mut self, c: Command, direct: bool) {
        self.far.clear();
        let n = 16 / c.step;
        for tile in 0..16 {
            for dz in 0..n {
                for dx in 0..n {
                    for (a, b) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let x = tile % 4 * n + dx + a;
                        let z = tile / 4 * n + dz + b;
                        let (y, color) = if direct {
                            sample(c, x, z)
                        } else {
                            self.samples[(z * 9 + x) as usize]
                        };
                        self.far.push(FarVertex {
                            color,
                            xyz: [(x * c.step * 16) as i16, y, (z * c.step * 16) as i16],
                        });
                    }
                }
            }
        }
    }
}
fn sample(c: Command, i: i32, j: i32) -> (i16, u16) {
    let x = c.x + i * c.step;
    let z = c.z + j * c.step;
    let g = c.terrain.ground(x, z);
    let h = g.surface();
    let delta = if h <= SEA {
        0
    } else {
        c.terrain.ground(x + 5, z + 3).surface() - h
    };
    let dir = if delta > 3 {
        4
    } else if delta > 0 {
        1
    } else {
        3
    };
    (((h + 1) * 16) as i16, rgb565(shade(g.visible(), dir)))
}

impl Task {
    /// Compare all logical outputs for this command, not unused Vec capacity or padding.
    pub fn same(&self, other: &Self) -> bool {
        use Stage::*;
        let (a, b) = (&self.data, &other.data);
        self.cmd == other.cmd
            && a.previous == Some(self.cmd)
            && b.previous == a.previous
            && match self.cmd.stage {
                Columns => {
                    a.biomes == b.biomes
                        && (-1..=16)
                            .all(|z| (-1..=16).all(|x| a.tile.col(x, z) == b.tile.col(x, z)))
                }
                Fill => a.section.dense() == b.section.dense(),
                Occupancy => a.rows == b.rows,
                Cull => a.visible == b.visible,
                Greedy => a.faces == b.faces,
                Ao => a.ao == b.ao,
                Vertices | Chunk => a.near.vertices == b.near.vertices,
                FarSamples => (0..=64 / self.cmd.step).all(|z| {
                    (0..=64 / self.cmd.step).all(|x| {
                        let i = (z * 9 + x) as usize;
                        a.samples[i] == b.samples[i]
                    })
                }),
                FarVertices | Far | FarDirect => a.far == b.far,
            }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checkerboard_overflow_is_not_publishable() {
        let mut t = Task::new(Command::new(Terrain::classic(1), 0, 0));
        t.data.section.fill(|x, y, z| ((x + y + z) & 1) as u8);
        t.data.previous = Some(Command {
            stage: Stage::Cull,
            ..t.cmd
        });
        t.cmd.stage = Stage::Greedy;
        assert_eq!(t.execute(), Err(Error::Overflow));
        assert!(t.data.faces.is_empty());
        t.cmd.stage = Stage::Ao;
        assert_eq!(t.execute(), Err(Error::Invalid));
        t.cmd.stage = Stage::Chunk;
        t.execute().unwrap();
        assert!(!t.data.vertices_ref().is_empty());
    }
}
