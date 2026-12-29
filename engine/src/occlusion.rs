//! Conservative visibility for the near square. A straight line crosses
//! coarse cells in a monotone order along each axis. Allow every such path,
//! including bent ones, and also draw the first opaque cell on each path.
use crate::{
    stream::{Key, Slot},
    terrain::Tile,
};
use alloc::{vec, vec::Vec};

const SKY: u32 = 1 << 24;
const AIR: u32 = 2 * SKY - 1;
type Mask = [u32; 16];

/// A bit can be cleared only for a completely filled 4x4x4 volume.
/// Treat everything above bare ground as air, even water and tree trunks.
fn survey(tile: &Tile) -> Mask {
    let mut mask = [SKY; 16];
    for z in 0..16 {
        for x in 0..16 {
            let c = tile.col(x, z);
            let mut bits = AIR << ((c.ground + 1) / 4);
            for [a, b] in [c.cave, c.vault] {
                if a != 0 && a <= b {
                    bits |= ((2u32 << (b / 4)) - 1) & (!0u32 << (a / 4));
                }
            }
            mask[(z as usize / 4) * 4 + (x as usize / 4)] |= bits & AIR;
        }
    }
    mask
}

/// Expand along vertical runs open in the indicated direction. After the
/// stride n step each seed has crossed at most 2n-1 adjacent free cells.
fn climb(through: u32, seeds: u32, up: u32, down: u32) -> u32 {
    let start = seeds & through;
    let (mut a, mut b) = (start & up, start & down);
    let (mut lo, mut hi) = (through, through);
    for shift in [1, 2, 4, 8, 16] {
        a |= (a << shift) & hi;
        b |= (b >> shift) & lo;
        hi &= hi << shift;
        lo &= lo >> shift;
    }
    a | b
}

/// Reduce each group of four height bits to one 16 m section bit.
fn fold(mut bits: u32) -> u8 {
    bits |= bits >> 1;
    bits |= bits >> 2;
    bits &= 0x111111;
    bits = (bits | (bits >> 3)) & 0x30303;
    bits = (bits | (bits >> 6)) & 0xf000f;
    (bits | (bits >> 12)) as u8
}

pub struct Field {
    key: Option<(Key, [usize; 3])>,
    air: Vec<Mask>,
    visible: Vec<u8>,
    row: Vec<u32>,
    indices: Vec<usize>,
    radius: i32,
}

impl Field {
    pub fn new(radius: i32) -> Self {
        assert!((1..=8).contains(&radius));
        let side = (2 * radius + 1) as usize;
        Self {
            key: None,
            air: vec![[AIR; 16]; side * side],
            visible: vec![63; side * side],
            row: vec![0; side * 4],
            indices: vec![0; side],
            radius,
        }
    }
    pub(crate) fn publish(&mut self, i: usize, tile: &Tile, edited: bool) {
        self.air[i] = if edited { [AIR; 16] } else { survey(tile) };
        self.key = None;
    }
    pub(crate) fn open_slot(&mut self, i: usize) {
        self.air[i] = [AIR; 16];
        self.invalidate();
    }
    pub(crate) fn invalidate(&mut self) {
        self.key = None;
    }
    pub fn sections(&self, i: usize) -> u8 {
        self.visible[i]
    }
    pub fn update(&mut self, center: Key, slots: &[Slot], eye: [f32; 3]) {
        if !(0.0..16.0).contains(&eye[0]) || !(0.0..16.0).contains(&eye[2]) || eye[1] < 0. {
            self.visible.fill(63);
            self.key = None;
            return;
        }
        let pos = eye.map(|v| v as usize / 4);
        let key = (center, [pos[0], pos[1].min(24), pos[2]]);
        if self.key == Some(key) {
            return;
        }
        self.key = Some(key);
        let side = self.indices.len();
        let width = side * 4;
        let [cx, cz] = center.map(|k| k - self.radius);
        let ox = 4 * self.radius as usize + pos[0];
        let oz = 4 * self.radius as usize + pos[2];
        let seed = 1u32 << pos[1].min(24);
        let up = !(seed - 1);
        let down = seed * 2 - 1;
        let index = |v: i32| v.rem_euclid(side as i32) as usize;
        // The near clip plane can start inside an opaque volume.
        let origin = index(center[0]) + side * index(center[1]);
        if slots[origin].key.is_some() && self.air[origin][pos[2] * 4 + pos[0]] & seed == 0 {
            self.visible.fill(63);
            return;
        }
        for x in 0..side {
            self.indices[x] = index(cx + x as i32);
        }
        self.visible.fill(0);
        // Cache only the previous row. Sweep from the camera to the low
        // edge, then restart from the camera toward the high edge.
        for sign in [-1isize, 1] {
            self.row.fill(0);
            let mut z = oz;
            while z < width {
                let base = side * index(cz + (z / 4) as i32);
                let mut last = 0;
                for n in 0..width {
                    let x = if n <= ox { ox - n } else { n };
                    if x == ox + 1 {
                        last = self.row[ox]
                    }
                    let i = base + self.indices[x / 4];
                    let air = if slots[i].key.is_none() {
                        AIR
                    } else {
                        self.air[i][(z & 3) * 4 + (x & 3)]
                    };
                    let mut entry = last | self.row[x];
                    if z == oz && x == ox {
                        entry |= seed
                    }
                    last = if entry == 0 {
                        0
                    } else {
                        climb(air, entry, up, down)
                    };
                    self.row[x] = last;
                    self.visible[i] |= fold(entry | last | last << 1 | last >> 1);
                }
                z = z.wrapping_add_signed(sign);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{edit::Edits, stream::Stream, terrain::Terrain};
    use alloc::{boxed::Box, collections::VecDeque};
    #[test]
    fn masks_only_block_completely_solid_bricks() {
        let mut tile = Tile::default();
        for t in [
            Terrain::classic(7),
            Terrain::islands(7),
            Terrain::islands(73),
        ] {
            for i in -9..=9 {
                tile.generate(t, i * 16, -i * 48);
                let mask = survey(&tile);
                for z in 0..16 {
                    for x in 0..16 {
                        let c = tile.col(x, z);
                        for y in 0..96 {
                            if mask[(z as usize / 4) * 4 + x as usize / 4] & (1 << (y / 4)) == 0 {
                                assert_ne!(c.block(y), 0);
                                assert!(y <= c.ground as i32);
                            }
                        }
                    }
                }
            }
        }
        for i in 0..25 {
            assert_eq!(fold(1 << i), (1 << (i / 4)) & 63);
        }
    }
    /// Independent scalar traversal. The only allowed steps are away from
    /// the camera, with the first solid neighbour included as a possible hit.
    fn reference(s: &Stream, f: &Field, p: [usize; 3]) -> Vec<u8> {
        let w = (s.radius * 2 + 1) as usize * 4;
        let mut visited = vec![false; w * w * 25];
        let mut visible = vec![0; s.slots.len()];
        let mut todo = VecDeque::from([p]);
        while let Some([x, y, z]) = todo.pop_front() {
            let n = (z * w + x) * 25 + y;
            if visited[n] {
                continue;
            }
            visited[n] = true;
            let i = s.index([
                s.center[0] - s.radius + (x / 4) as i32,
                s.center[1] - s.radius + (z / 4) as i32,
            ]);
            if y < 24 {
                visible[i] |= 1 << (y / 4)
            }
            if s.slots[i].key.is_some() && f.air[i][z % 4 * 4 + x % 4] & (1 << y) == 0 {
                if [x, y, z] == p {
                    return vec![63; visible.len()];
                }
                continue;
            }
            for axis in 0..3 {
                let mut next = [x, y, z];
                let v = next[axis];
                if v >= p[axis] && v + 1 < [w, 25, w][axis] {
                    next[axis] = v + 1;
                    todo.push_back(next)
                }
                if v <= p[axis] && v > 0 {
                    next[axis] = v - 1;
                    todo.push_back(next)
                }
            }
        }
        visible
    }
    #[test]
    fn scalar_paths_are_never_lost_at_seams_sky_or_on_edits() {
        let mut s = Stream::new(Terrain::islands(7), 2, 8 << 20);
        s.occlusion = Some(Box::new(Field::new(s.radius)));
        let mut edits = Edits::default();
        let mut hidden = 0;
        for k in [[0, 0], [-1, -1], [-10, 12], [-10, 11], [0, 0]] {
            s.focus(k, [0., -1.], [0.; 2]);
            for pass in 0..3 {
                if pass == 2 {
                    let [x, z] = k.map(|v| v * 16);
                    let cell = [x, 1, z];
                    let original = s.terrain.block(x, 1, z);
                    assert_ne!(original, 0);
                    let removal = edits.get(cell).is_none();
                    assert!(edits.set(s.terrain, cell, if removal { 0 } else { original }));
                    s.dirty(k);
                    s.focus(k, [0., -1.], [0.; 2]);
                }
                if pass > 0 {
                    while s.pending() != 0 {
                        s.step_with(&edits);
                    }
                }
                let mut f = s.occlusion.take().unwrap();
                for [x, y, z] in [
                    [0, 0, 0],
                    [1, 4, 2],
                    [2, 5, 1],
                    [3, 6, 3],
                    [0, 7, 1],
                    [1, 9, 3],
                    [3, 24, 0],
                    [2, 50, 0],
                ] {
                    let eye = [x, y, z].map(|i| 4. * i as f32);
                    let pos = [8 + x, y.min(24), 8 + z];
                    f.update(k, &s.slots, eye);
                    let check = reference(&s, &f, pos);
                    for (i, mask) in check.iter().enumerate() {
                        assert_eq!(*mask & !f.sections(i), 0, "{k:?} {eye:?} {i}");
                        hidden += (63 ^ f.sections(i)).count_ones();
                    }
                }
                if pass == 2 {
                    if edits.region(k).is_empty() {
                        let mut tile = Tile::default();
                        tile.generate(s.terrain, k[0] * 16, k[1] * 16);
                        assert_eq!(f.air[s.index(k)], survey(&tile));
                    } else {
                        assert_eq!(f.air[s.index(k)], [AIR; 16]);
                    }
                }
                s.occlusion = Some(f);
            }
        }
        assert!(hidden > 0);
    }
}
