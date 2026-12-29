//! Indexed, non-textured cuboids with the same face order and shading as
//! the inline GE path. Six adjacent cuboids share one immutable index table.
use crate::{dynamics::MAX_BODIES, voxel::shade};
use alloc::vec::Vec;

pub const BATCH: usize = 6;
const FACES: usize = BATCH * 6;
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C, align(16))]
pub struct Point {
    pub(crate) color: u32,
    pub(crate) pos: [f32; 3],
}

impl Point {
    pub(crate) const EMPTY: Self = Self {
        color: 0,
        pos: [0.; 3],
    };
}

#[repr(align(16))]
struct Elements([u8; FACES * 6]);
static INDICES: Elements = {
    let mut indices = [0; FACES * 6];
    let mut i = 0;
    while i < indices.len() {
        indices[i] = (i / 6 * 4) as u8 + [0, 1, 2, 2, 1, 3][i % 6];
        i += 1;
    }
    Elements(indices)
};

pub fn indices() -> &'static [u8] {
    &INDICES.0
}

pub(crate) const fn cube(
    out: &mut [Point],
    i: usize,
    [x, y, z]: [f32; 3],
    [a, b, c]: [f32; 3],
    id: u8,
) {
    let (l, r) = (x - a, x + a);
    let (d, u) = (y - b, y + b);
    let (n, f) = (z - c, z + c);
    macro_rules! quad {
        ($side:literal, $p:expr, $q:expr, $r:expr, $s:expr) => {{
            let at = 24 * i + 4 * $side;
            let color = shade(id, $side);
            out[at] = Point { color, pos: $p };
            out[at + 1] = Point { color, pos: $q };
            out[at + 2] = Point { color, pos: $r };
            out[at + 3] = Point { color, pos: $s };
        }};
    }
    quad!(0, [l, d, n], [l, u, n], [l, d, f], [l, u, f]);
    quad!(1, [r, d, n], [r, u, n], [r, d, f], [r, u, f]);
    quad!(2, [l, d, n], [l, d, f], [r, d, n], [r, d, f]);
    quad!(3, [l, u, n], [l, u, f], [r, u, n], [r, u, f]);
    quad!(4, [l, d, n], [r, d, n], [l, u, n], [r, u, n]);
    quad!(5, [l, d, f], [r, d, f], [l, u, f], [r, u, f]);
}

/// A separate draw range may be needed after each cart or animal. Allocate
/// one stable, contiguous array on the first item, large enough for any
/// legal frame. Each slot is prepared at most once between GE waits.
#[derive(Default)]
pub struct Parcels {
    keys: Vec<([f32; 3], u8, bool)>,
    vertices: Vec<[Point; 24]>,
}
impl Parcels {
    pub fn prepare(&mut self, slot: usize, center: [f32; 3], id: u8, small: bool) -> bool {
        let key = (center, id, small);
        if slot == self.keys.len() {
            assert!(slot < MAX_BODIES);
            if slot == 0 {
                self.keys.reserve_exact(MAX_BODIES);
                self.vertices.reserve_exact(MAX_BODIES);
            }
            self.keys.push(key);
            self.vertices.push([Point::EMPTY; 24]);
        } else if self.keys[slot] == key {
            return false;
        } else {
            self.keys[slot] = key;
        }
        cube(
            &mut self.vertices[slot],
            0,
            center,
            [if small { 0.19 } else { 0.45 }; 3],
            id,
        );
        true
    }
    pub fn range(&self, start: usize, n: usize) -> &[Point] {
        self.vertices[start..start + n].as_flattened()
    }
}

#[test]
fn parcel_ranges_stay_stable_and_retain_each_world_side() {
    let mut p = Parcels::default();
    let pos = [-16.5, 85.5, 0.5];
    assert!(p.prepare(0, pos, 4, true));
    let first = p.range(0, 1).as_ptr();
    for i in 1..MAX_BODIES {
        assert!(p.prepare(i, pos, (i % 63 + 1) as u8, i % 2 == 0));
    }
    assert_eq!(first, p.range(0, 1).as_ptr());
    assert_eq!(first as usize % 16, 0);
    assert_eq!(p.range(0, MAX_BODIES).len(), 24 * MAX_BODIES);
    assert!(!p.prepare(0, pos, 4, true));
    assert!(p.prepare(0, pos, 4, false));
    assert!(p.prepare(0, pos, 16, false));
    assert!(p.prepare(0, [0.5, 85.5, 0.5], 16, false));
    for n in 1..=BATCH {
        let v = p.range(MAX_BODIES - n, n);
        for (i, &idx) in indices()[..36 * n].iter().enumerate() {
            let slot = MAX_BODIES - n + i / 36;
            let (side, c) = ((i / 6) % 6, [0, 1, 2, 2, 1, 3][i % 6]);
            let pt = v[idx as usize];
            assert_eq!(pt.color, shade((slot % 63 + 1) as u8, side as u8));
            let scale = if slot % 2 == 0 { 0.19 } else { 0.45 };
            for (j, sign) in [side & 1, c & 1, c >> 1].into_iter().enumerate() {
                let a = (side / 2 + j) % 3;
                assert_eq!(pt.pos[a], pos[a] + if sign == 0 { -scale } else { scale });
            }
        }
    }
}
