//! 16³ work area with a one-voxel apron. Coordinate order is X, Y, Z.
use alloc::{vec, vec::Vec};
pub const SIDE: usize = 16;
pub const VOLUME: usize = SIDE * SIDE * SIDE;
const P: usize = SIDE + 2;
pub const STEPS: [usize; 3] = [1, P * P, P];
pub const OFFSET: usize = 1 + P + P * P;
pub struct Section(pub(crate) Vec<u8>);
impl Default for Section {
    fn default() -> Self {
        Self(vec![0; P * P * P])
    }
}
impl Section {
    #[cfg(feature = "me-lab")]
    pub fn padded(&self) -> &[u8] {
        &self.0
    }
    pub fn fill(&mut self, mut sample: impl FnMut(i32, i32, i32) -> u8) {
        for (i, v) in self.0.iter_mut().enumerate() {
            *v = sample(
                (i % P) as i32 - 1,
                (i / P / P) as i32 - 1,
                (i / P % P) as i32 - 1,
            );
        }
    }
    pub fn set(&mut self, x: i32, y: i32, z: i32, v: u8) {
        debug_assert!([x, y, z].into_iter().all(|n| (-1..=16).contains(&n)));
        self.0[(x + 1) as usize + (z + 1) as usize * P + (y + 1) as usize * P * P] = v;
    }
    pub fn get(&self, [x, y, z]: [usize; 3]) -> u8 {
        self.0[OFFSET + x + z * P + y * P * P]
    }
    pub fn dense(&self) -> [u8; VOLUME] {
        core::array::from_fn(|i| self.get([i % 16, i / 256, i / 16 % 16]))
    }
}

/// Candidate for cold storage. Hot meshing uses contiguous bytes.
pub enum Packed {
    Empty,
    Solid(u8),
    Palette {
        colors: Vec<u8>,
        bits: usize,
        data: Vec<u8>,
    },
    Dense(Vec<u8>),
}
impl Packed {
    pub fn new(values: &[u8; VOLUME]) -> Self {
        let mut colors = Vec::new();
        let mut codes = [255; 256];
        for &v in values {
            if codes[v as usize] == 255 {
                if colors.len() == 16 {
                    return Self::Dense(values.to_vec());
                }
                codes[v as usize] = colors.len() as u8;
                colors.push(v);
            }
        }
        let bits = match colors.len() {
            1 => {
                return if colors[0] == 0 {
                    Self::Empty
                } else {
                    Self::Solid(colors[0])
                }
            }
            2 => 1,
            3..=4 => 2,
            _ => 4,
        };
        let mut data = vec![0; VOLUME * bits / 8];
        for (i, &v) in values.iter().enumerate() {
            data[i * bits / 8] |= codes[v as usize] << (i * bits % 8);
        }
        Self::Palette { colors, bits, data }
    }
    pub fn bytes(&self) -> usize {
        match self {
            Self::Empty => 0,
            Self::Solid(_) => 1,
            Self::Dense(data) => data.len(),
            Self::Palette { colors, data, .. } => colors.len() + data.len(),
        }
    }
    pub fn get(&self, i: usize) -> u8 {
        match self {
            Self::Empty => 0,
            Self::Solid(v) => *v,
            Self::Dense(data) => data[i],
            Self::Palette { colors, bits, data } => {
                colors[(data[i * bits / 8] >> (i * bits % 8) & ((1 << bits) - 1)) as usize]
            }
        }
    }
}

#[test]
fn all_palette_widths_and_escape() {
    for n in 1..=18 {
        let a = core::array::from_fn(|i| ((i * 7 + i / 16) % n) as u8);
        let b = Packed::new(&a);
        for (i, v) in a.into_iter().enumerate() {
            assert_eq!(b.get(i), v);
        }
    }
    assert_eq!(Packed::new(&[255; VOLUME]).bytes(), 1);
}
