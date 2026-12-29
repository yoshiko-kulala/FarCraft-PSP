//! Platform-independent snapshots. Recorded digital bits and signed stick axes
//! fit in four bytes and can be replayed without any PSP calls.
pub const SELECT: u16 = 1;
pub const START: u16 = 8;
pub const UP: u16 = 16;
pub const RIGHT: u16 = 32;
pub const DOWN: u16 = 64;
pub const LEFT: u16 = 128;
pub const L: u16 = 256;
pub const R: u16 = 512;
pub const TRIANGLE: u16 = 4096;
pub const CIRCLE: u16 = 8192;
pub const CROSS: u16 = 16384;
pub const SQUARE: u16 = 32768;

#[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
pub struct Input {
    pub keys: u16,
    pub x: i8,
    pub y: i8,
}
impl Input {
    pub fn axis(self, plus: u16, minus: u16) -> f32 {
        ((self.keys & plus != 0) as i32 - (self.keys & minus != 0) as i32) as f32
    }
    pub fn stick(self) -> [f32; 2] {
        let (x, y) = (self.x as f32, self.y as f32);
        let len = libm::sqrtf(x * x + y * y);
        if len < 26. {
            return [0., 0.];
        }
        let scale = ((len - 26.) / 96.).min(1.) / len;
        [x * scale, y * scale]
    }
    pub fn pack(self) -> [u8; 4] {
        let [a, b] = self.keys.to_le_bytes();
        [a, b, self.x as u8, self.y as u8]
    }
    pub fn unpack([a, b, x, y]: [u8; 4]) -> Self {
        Self {
            keys: u16::from_le_bytes([a, b]),
            x: x as i8,
            y: y as i8,
        }
    }
    pub fn build(tick: u32) -> Self {
        let keys = match tick % 120 {
            0 if tick == 0 => DOWN,
            5..=30 => L,
            34 => RIGHT,
            40..=100 => R,
            _ => 0,
        };
        Self {
            keys,
            ..Self::default()
        }
    }
    pub fn demo(tick: u32) -> Self {
        let mut keys = 0;
        if tick == 17 {
            keys |= R;
        }
        if (32..85).contains(&tick) {
            keys |= CIRCLE;
        }
        if (60..78).contains(&tick) {
            keys |= CROSS;
        }
        Self {
            x: if tick % 120 > 85 { 80 } else { 0 },
            y: -124,
            keys,
        }
    }
}
