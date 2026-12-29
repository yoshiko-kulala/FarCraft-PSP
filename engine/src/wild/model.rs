//! Shared local meshes and cached, camera-relative animal geometry.
//! Keep the shade of each world-facing side and the original draw order.
use crate::{inventory::DIRECTIONS, voxel::shade};

const PARTS: usize = 6;
const FACES: usize = PARTS * 6;
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Point {
    color: u32,
    pos: [f32; 3],
}
#[repr(align(16))]
struct Mesh([Point; FACES * 4]);
#[repr(align(16))]
struct Elements([u8; FACES * 6]);

const fn build(keel: bool, face: usize) -> Mesh {
    let mut mesh = Mesh::EMPTY;
    mesh.update(keel, face, [0.; 3]);
    mesh
}

impl Mesh {
    const EMPTY: Self = Self(
        [Point {
            color: 0,
            pos: [0.; 3],
        }; FACES * 4],
    );
    const fn update(&mut self, keel: bool, face: usize, [x, y, z]: [f32; 3]) {
        let [u, _, w] = DIRECTIONS[face];
        let (dx, dz) = (u as f32, w as f32);
        let shell = if keel { 12 } else { 11 };
        let mut parts = [([0.; 3], [0.; 3], 0); PARTS];
        parts[0] = ([x, y - 0.07, z], [0.39, 0.36, 0.39], shell);
        parts[1] = (
            [x + dx * 0.18, y + 0.33, z + dz * 0.18],
            [0.27, 0.24, 0.27],
            if keel { 3 } else { 8 },
        );
        let mut i = 0;
        while i < 2 {
            let side = if i == 0 { -0.17 } else { 0.17 };
            parts[2 + 2 * i] = (
                [
                    x + dx * 0.46 + dz * side,
                    y + 0.35,
                    z + dz * 0.46 + dx * side,
                ],
                [0.053; 3],
                if keel { 17 } else { 12 },
            );
            parts[3 + 2 * i] = (
                [
                    x - dx * 0.02 + dz * side,
                    y + 0.63,
                    z - dz * 0.02 + dx * side,
                ],
                [0.06, if keel { 0.12 } else { 0.2 }, 0.06],
                shell,
            );
            i += 1;
        }
        // Each cuboid needs six axis endpoints. Emit four corners per side
        // directly to the retained buffer, with the same diagonal as cuboid().
        let mut i = 0;
        while i < PARTS {
            let ([x, y, z], [a, b, c], id) = parts[i];
            let (l, r) = (x - a, x + a);
            let (d, u) = (y - b, y + b);
            let (n, f) = (z - c, z + c);
            macro_rules! quad {
                ($side:literal, $p:expr, $q:expr, $r:expr, $s:expr) => {{
                    let at = 24 * i + 4 * $side;
                    let color = shade(id, $side);
                    self.0[at] = Point { color, pos: $p };
                    self.0[at + 1] = Point { color, pos: $q };
                    self.0[at + 2] = Point { color, pos: $r };
                    self.0[at + 3] = Point { color, pos: $s };
                }};
            }
            quad!(0, [l, d, n], [l, u, n], [l, d, f], [l, u, f]);
            quad!(1, [r, d, n], [r, u, n], [r, d, f], [r, u, f]);
            quad!(2, [l, d, n], [l, d, f], [r, d, n], [r, d, f]);
            quad!(3, [l, u, n], [l, u, f], [r, u, n], [r, u, f]);
            quad!(4, [l, d, n], [r, d, n], [l, u, n], [r, u, n]);
            quad!(5, [l, d, f], [r, d, f], [l, u, f], [r, u, f]);
            i += 1;
        }
    }
}

static ANIMALS: [[Mesh; 4]; 2] = [
    [
        build(false, 0),
        build(false, 1),
        build(false, 2),
        build(false, 3),
    ],
    [
        build(true, 0),
        build(true, 1),
        build(true, 2),
        build(true, 3),
    ],
];
static INDICES: Elements = {
    let mut indices = [0; FACES * 6];
    let mut i = 0;
    while i < indices.len() {
        indices[i] = (i / 6 * 4) as u8 + [0, 1, 2, 2, 1, 3][i % 6];
        i += 1;
    }
    Elements(indices)
};

pub fn points(keel: bool, face: u8) -> &'static [Point] {
    &ANIMALS[keel as usize][face as usize].0
}
pub fn indices() -> &'static [u8] {
    &INDICES.0
}

// Each entry has a stable address even when growing the pool. A frame
// uses each entry once. The caller must wait for the GE before starting
// another frame that uses the pool.
struct Instance {
    key: (bool, u8, [f32; 3]),
    mesh: Mesh,
}

#[derive(Default)]
pub struct Pool {
    entries: alloc::vec::Vec<alloc::boxed::Box<Instance>>,
}
impl Pool {
    pub fn prepare(
        &mut self,
        slot: usize,
        keel: bool,
        face: u8,
        center: [f32; 3],
    ) -> (&[Point], bool) {
        let key = (keel, face, center);
        let new = slot == self.entries.len();
        if new {
            self.entries.push(alloc::boxed::Box::new(Instance {
                key,
                mesh: Mesh::EMPTY,
            }));
        }
        let item = &mut self.entries[slot];
        let dirty = new || item.key != key;
        if dirty {
            item.key = key;
            item.mesh.update(keel, face as usize, center);
        }
        (&item.mesh.0, dirty)
    }
}

#[test]
fn stable_addresses_and_local_coordinates_across_population_changes() {
    let mut pool = Pool::default();
    let first = pool.prepare(0, false, 3, [-0.5, 82.5, 3.5]).0.as_ptr();
    for i in 1..=47 {
        let (v, dirty) = pool.prepare(i, true, 1, [i as f32, 82.5, 4.5]);
        assert!(dirty);
        assert_ne!(first, v.as_ptr());
        assert_eq!(v.as_ptr() as usize % 16, 0);
    }
    let (v, dirty) = pool.prepare(0, false, 3, [-0.5, 82.5, 3.5]);
    assert_eq!(first, v.as_ptr());
    assert!(!dirty);
    assert_eq!(v[0].pos, [-0.5 - 0.39, 82.5 - 0.07 - 0.36, 3.5 - 0.39]);
    for key in [
        (false, 3, [15.5, 82.5, 3.5]),
        (false, 2, [15.5, 82.5, 3.5]),
        (true, 2, [15.5, 82.5, 3.5]),
    ] {
        let (v, dirty) = pool.prepare(0, key.0, key.1, key.2);
        assert!(dirty);
        assert_eq!(first, v.as_ptr());
    }
    assert_eq!(pool.entries.len(), 48);
}

#[test]
fn animal_mesh_preserves_face_order_and_light_for_both_species() {
    assert_eq!(core::mem::size_of::<Point>(), 16);
    assert_eq!(indices().as_ptr() as usize % 16, 0);
    assert_eq!(indices().len(), 216);
    for keel in [false, true] {
        for face in 0..4 {
            let vertices = points(keel, face);
            assert_eq!(vertices.len(), 144);
            assert_eq!(vertices.as_ptr() as usize % 16, 0);
            let [u, _, w] = DIRECTIONS[face as usize];
            let (x, z) = (u as f32, w as f32);
            let shell = if keel { 12 } else { 11 };
            let eye = if keel { 17 } else { 12 };
            let ear = if keel { 0.12 } else { 0.2 };
            let parts = [
                ([0., -0.07, 0.], [0.39, 0.36, 0.39], shell),
                (
                    [x * 0.18, 0.33, z * 0.18],
                    [0.27, 0.24, 0.27],
                    if keel { 3 } else { 8 },
                ),
                (
                    [x * 0.46 - z * 0.17, 0.35, z * 0.46 - x * 0.17],
                    [0.053; 3],
                    eye,
                ),
                (
                    [-x * 0.02 - z * 0.17, 0.63, -z * 0.02 - x * 0.17],
                    [0.06, ear, 0.06],
                    shell,
                ),
                (
                    [x * 0.46 + z * 0.17, 0.35, z * 0.46 + x * 0.17],
                    [0.053; 3],
                    eye,
                ),
                (
                    [-x * 0.02 + z * 0.17, 0.63, -z * 0.02 + x * 0.17],
                    [0.06, ear, 0.06],
                    shell,
                ),
            ];
            let mut i = 0;
            for (center, size, id) in parts {
                for side in 0..6 {
                    for c in [0, 1, 2, 2, 1, 3] {
                        let p = vertices[indices()[i] as usize];
                        assert_eq!(p.color, shade(id, side as u8));
                        for (j, bit) in [side % 2, c % 2, c / 2].into_iter().enumerate() {
                            let a = (side / 2 + j) % 3;
                            assert_eq!(
                                p.pos[a],
                                center[a] + if bit == 0 { -size[a] } else { size[a] }
                            );
                        }
                        i += 1;
                    }
                }
            }
        }
    }
}
