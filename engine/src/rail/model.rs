//! Original rolling stock. Coordinates are signed 1/128 m offsets from the
//! vehicle centre. The GE can draw a complete car with one indexed call.
use crate::{camera::Mat, inventory::DIRECTIONS};

const BOXES: usize = 20;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point {
    color: u32,
    pos: [i8; 3],
    pad: u8,
}
#[repr(C, align(16))]
pub struct Model {
    points: [Point; BOXES * 8],
    count: usize,
}
impl Model {
    const fn new() -> Self {
        Self {
            points: [Point {
                color: 0,
                pos: [0; 3],
                pad: 0,
            }; BOXES * 8],
            count: 0,
        }
    }
    const fn part(&mut self, lo: [i8; 3], hi: [i8; 3], rgb: u32) {
        let mut k = 0;
        while k < 8 {
            let v = if k & 2 == 0 { 150 } else { 244 };
            let brightness = v + if k & 1 != 0 { 11 } else { 0 };
            let r = ((rgb >> 16) & 255) * brightness / 255;
            let g = ((rgb >> 8) & 255) * brightness / 255;
            let b = (rgb & 255) * brightness / 255;
            self.points[self.count * 8 + k] = Point {
                color: 0xff000000 | (b << 16) | (g << 8) | r,
                pos: [
                    if k & 1 == 0 { lo[0] } else { hi[0] },
                    if k & 2 == 0 { lo[1] } else { hi[1] },
                    if k & 4 == 0 { lo[2] } else { hi[2] },
                ],
                pad: 0,
            };
            k += 1;
        }
        self.count += 1;
    }
    pub fn vertices(&self) -> &[Point] {
        &self.points[..8 * self.count]
    }
    pub fn indices(&self) -> &[u8] {
        &ELEMENTS.0[..36 * self.count]
    }
}

const fn wagon(cargo: bool, loaded: bool) -> Model {
    let mut m = Model::new();
    let dark = 0x26354c;
    let trim = if cargo { 0xffb442 } else { 0x69e6d2 };
    let paint = if cargo { 0xc66032 } else { 0x167885 };
    let mut a = 0;
    while a < 4 {
        let (x, ax) = if a & 1 == 0 { (-60, -62) } else { (42, 58) };
        let z = if a & 2 == 0 { -37 } else { 37 };
        m.part([x, -64, z - 15], [x + 18, -34, z + 15], dark);
        m.part([ax, -56, z - 7], [ax + 4, -42, z + 7], trim);
        a += 1;
    }
    m.part([-53, -38, -56], [53, -25, 56], 0x394458);
    m.part([-55, -25, -58], [55, -14, 58], paint);
    let h = if cargo { 10 } else { 2 };
    m.part([-55, -14, -58], [55, h, -49], paint);
    m.part([-55, -14, 49], [55, h, 58], paint);
    m.part([-55, -14, -49], [-45, h, 49], paint);
    m.part([45, -14, -49], [55, h, 49], paint);
    m.part([-56, h, -58], [-44, h + 6, 58], trim);
    m.part([44, h, -58], [56, h + 6, 58], trim);
    if !cargo {
        m.part([-39, -14, -26], [39, -4, 40], 0x364967);
        m.part([-39, -4, 28], [39, 29, 40], 0x364967);
        m.part([-39, 29, 27], [39, 36, 41], 0xfce2aa);
        m.part([-24, -14, -48], [24, 4, -40], dark);
    } else if loaded {
        m.part([-41, -14, -44], [41, 43, 44], 0xeaaa54);
        m.part([-42, 35, -45], [42, 43, 45], 0x995432);
        m.part([-29, -12, -46], [-20, 45, 46], dark);
        m.part([20, -12, -46], [29, 45, 46], dark);
    }
    m
}
pub static CART: Model = wagon(false, false);
pub static EMPTY: Model = wagon(true, false);
pub static LOADED: Model = wagon(true, true);

#[repr(align(16))]
struct Elements([u8; BOXES * 36]);
static ELEMENTS: Elements = {
    let cube = [
        0, 4, 2, 2, 4, 6, 1, 3, 5, 5, 3, 7, 0, 1, 4, 4, 1, 5, 2, 6, 3, 3, 6, 7, 0, 2, 1, 1, 2, 3,
        4, 5, 6, 6, 5, 7,
    ];
    let mut indices = [0; BOXES * 36];
    let mut i = 0;
    while i < indices.len() {
        indices[i] = cube[i % 36] + (i / 36) as u8 * 8;
        i += 1;
    }
    Elements(indices)
};

pub fn transform(face: u8, [x, y, z]: [f32; 3]) -> Mat {
    let [u, _, w] = DIRECTIONS[face as usize].map(|v| v as f32);
    [
        [-w, 0., u, 0.],
        [0., 1., 0., 0.],
        [-u, 0., -w, 0.],
        [x, y, z, 1.],
    ]
}

#[test]
fn indexed_cars_fit_one_cell_and_face_the_next_rail() {
    assert_eq!(core::mem::size_of::<Point>(), 8);
    for m in [&CART, &EMPTY, &LOADED] {
        let p = m.vertices();
        assert_eq!(p.as_ptr() as usize % 16, 0);
        assert_eq!(m.indices().as_ptr() as usize % 16, 0);
        assert!(p
            .iter()
            .all(|v| v.pos.iter().all(|c| (-64..=64).contains(c))));
        assert_eq!(m.indices().len() / 36, p.len() / 8);
        for (i, part) in m.indices().chunks_exact(36).enumerate() {
            assert!(part.iter().all(|n| *n as usize / 8 == i));
            for axis in 0..3 {
                assert!(p[i * 8].pos[axis] < p[i * 8 + 7].pos[axis]);
            }
        }
    }
    assert_ne!(CART.vertices(), LOADED.vertices());
    assert!(EMPTY.vertices().len() < LOADED.vertices().len());
    for face in 0..4 {
        let m = transform(face, [1., 2., 3.]);
        assert_eq!(
            [-m[2][0], 0., -m[2][2]],
            DIRECTIONS[face as usize].map(|v| v as f32)
        );
        assert_eq!(m[0][0] * m[2][2] - m[0][2] * m[2][0], 1.);
    }
}
