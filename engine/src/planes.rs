//! Direction masks for a single private section. No pointers into published meshes.
use crate::{
    chunk::Section,
    edit::Edits,
    meshing::Face,
    stream::{Key, Path},
    terrain::Tile,
};
use alloc::{vec, vec::Vec};
const CORE: u32 = 0x1fffe;
#[derive(Default)]
pub struct Planes {
    // Bits 1..=16 cover the section. Border columns occupy bits 0 and 17.
    rows: Vec<u32>,
    materials: Vec<[u16; 16]>,
    faces: Vec<[u32; 16]>,
}
impl Planes {
    pub fn generate(
        &mut self,
        t: &Tile,
        s: &mut Section,
        y: i32,
        k: Key,
        edits: &Edits,
        path: Path,
    ) {
        self.rows.resize(324, 0);
        let mut skip = 0;
        if path == Path::Buried && y == 0 {
            let mut floor = t.first_open_layer();
            if !edits.0.is_empty() {
                for dz in -1..=1 {
                    for dx in -1..=1 {
                        // Chunks are sorted by Y. Even an edit just outside
                        // the core can expose the side of a perimeter voxel.
                        if let Some(e) = edits.region([k[0] + dx, k[1] + dz]).first() {
                            floor = floor.min(e.cell[1] as usize);
                        }
                    }
                }
            }
            // Keep the material at floor-1: it can be exposed from above.
            // From -1 through floor-2 only solid occupancy can be observed.
            skip = floor * 18;
            self.rows[..skip].fill(0x3ffff);
            s.0[..skip * 18].fill(3);
        }
        for (i, row) in s.0.chunks_exact_mut(18).enumerate().skip(skip) {
            let z = i % 18;
            let h = y + (i / 18) as i32 - 1;
            let mut bits = 0;
            for (x, v) in row.iter_mut().enumerate() {
                *v = t.col(x as i32 - 1, z as i32 - 1).block(h);
                bits |= ((*v != 0) as u32) << x;
            }
            self.rows[i] = bits;
        }
        if path == Path::PatchBits {
            edits.overlay_rows(s, k, y, |row, bit, set| {
                if set {
                    self.rows[row] |= bit;
                } else {
                    self.rows[row] &= !bit;
                }
            });
        } else if !edits.0.is_empty() {
            edits.overlay(s, k, y);
            for (b, row) in self.rows.iter_mut().zip(s.0.chunks_exact(18)) {
                *b = row
                    .iter()
                    .enumerate()
                    .fold(0, |a, (i, &v)| a | (((v != 0) as u32) << i));
            }
        }
        self.scan();
    }
    fn scan(&mut self) {
        if self.faces.is_empty() {
            self.faces = vec![[0; 16]; 96];
        } else {
            self.faces.fill([0; 16]);
        }
        if self.rows.iter().all(|&b| b & CORE == 0) || self.rows.iter().all(|&b| b == 0x3ffff) {
            return;
        }
        for y in 0..16 {
            for z in 0..16 {
                let i = 19 + y * 18 + z;
                let b = self.rows[i];
                let solid = b & CORE;
                if solid == 0 {
                    continue;
                }
                for (side, (xmask, yn, zn)) in [(b << 1, i - 18, i - 1), (b >> 1, i + 18, i + 1)]
                    .into_iter()
                    .enumerate()
                {
                    let mut xs = (solid & !xmask) >> 1;
                    while xs != 0 {
                        let x = xs.trailing_zeros() as usize;
                        self.faces[side * 16 + x][z] |= 1 << y;
                        xs &= xs - 1;
                    }
                    let mut ys = (solid & !self.rows[yn]) >> 1;
                    while ys != 0 {
                        let x = ys.trailing_zeros() as usize;
                        self.faces[32 + side * 16 + y][x] |= 1 << z;
                        ys &= ys - 1;
                    }
                    self.faces[64 + side * 16 + z][y] = (solid & !self.rows[zn]) >> 1;
                }
            }
        }
    }
    pub fn emit(&mut self, s: &Section, dir: usize, classified: bool, mut emit: impl FnMut(Face)) {
        for layer in 0..16 {
            let rows = self.faces[dir * 16 + layer];
            if rows.iter().any(|&v| v != 0) {
                if classified {
                    self.materials.resize(crate::inventory::ITEMS, [0; 16]);
                    crate::meshing::classified(s, dir, layer, rows, &mut self.materials, &mut emit);
                } else {
                    crate::meshing::rectangles(s, dir / 2, layer, dir % 2 == 1, rows, &mut emit);
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        meshing::{self, Method},
        terrain::Terrain,
    };
    #[test]
    fn fused_matches_binary_including_halos_and_materials() {
        let mut s = Section::default();
        let mut t = Tile::default();
        let mut p = Planes::default();
        for world in [Terrain::islands(7), Terrain::classic(73)] {
            for [x, z] in [[-32, -16], [0, 0], [16, 32]] {
                t.generate(world, x, z);
                let mut e = Edits::default();
                for dx in -1..=16 {
                    for h in 30..=32 {
                        e.set(
                            world,
                            [x + dx, h, z + 15],
                            [5, 7, 11, 62, 63, 0, 17, 61, 47, 48][(dx + h) as usize % 10],
                        );
                    }
                }
                for y in (0..96).step_by(16) {
                    let mut a = Vec::new();
                    let mut b = Vec::new();
                    let k = [x / 16, z / 16];
                    t.fill(&mut s, y);
                    e.overlay(&mut s, k, y);
                    meshing::mesh(&s, Method::Binary, |q| a.push(q));
                    p.generate(&t, &mut s, y, k, &e, Path::Masked);
                    for d in 0..6 {
                        p.emit(&s, d, false, |q| b.push(q));
                    }
                    assert_eq!(a, b);
                    b.clear();
                    for d in 0..6 {
                        p.emit(&s, d, true, |q| b.push(q));
                    }
                    assert_eq!(a, b);
                    let rows = p.rows.clone();
                    let original = s.0.clone();
                    p.generate(&t, &mut s, y, k, &e, Path::PatchBits);
                    assert!(original == s.0);
                    assert_eq!(rows, p.rows);
                    assert!(p.materials.iter().all(|m| *m == [0; 16]));
                }
            }
        }
    }
}

#[test]
fn buried_floor_is_bounded_by_every_column_of_the_halo() {
    let mut tile = Tile::default();
    let mut n = 0;
    let mut work = Planes::default();
    let mut section = Section::default();
    let mut covered = [false; 3];
    for terrain in [
        crate::terrain::Terrain::classic(7),
        crate::terrain::Terrain::islands(73),
    ] {
        for x in -6..=6 {
            for z in -6..=6 {
                tile.generate(terrain, x * 16, z * 16);
                let floor = tile.first_open_layer();
                covered[if floor == 17 {
                    2
                } else if floor < 9 {
                    0
                } else {
                    1
                }] = true;
                for v in -1..=16 {
                    for u in -1..=16 {
                        let c = tile.col(u, v);
                        for y in 0..floor as i32 {
                            assert_ne!(c.block(y), 0);
                        }
                    }
                }
                tile.fill(&mut section, 0);
                let mut expected = Vec::new();
                crate::meshing::mesh(&section, crate::meshing::Method::Binary, |face| {
                    expected.push(face)
                });
                let mut actual = Vec::new();
                work.generate(
                    &tile,
                    &mut section,
                    0,
                    [x, z],
                    &Edits::default(),
                    Path::Buried,
                );
                for d in 0..6 {
                    work.emit(&section, d, false, |face| actual.push(face));
                }
                assert_eq!(actual, expected);
                n += floor;
            }
        }
    }
    assert_eq!(covered, [true; 3]);
    extern crate std;
    std::println!("skipped {n} planes in 338 bottom sections");
}
