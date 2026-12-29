//! Palette in ABGR word order. 0 denotes air.
pub const PALETTE: [u32; 16] = [
    0, 0xff6ac29d, 0xff5b93b2, 0xff9f9498, 0xffa7d8f4, 0xffd9b04c, 0xff476b84, 0xff63993f,
    0xff82cfcb, 0xffebece9, 0xff6490e4, 0xff96ba44, 0xff7e5362, 0xff467894, 0xff5ba8c9, 0xffdcfafb,
];
pub const fn shade(material: u8, dir: u8) -> u32 {
    let color = if material == 48 {
        0xff72cbde
    } else if material == 47 {
        0xff65c479
    } else if material == 32 {
        0xff74aeae
    } else if matches!(material, 17 | 63) {
        0xff2564fe
    } else if material == 62 {
        0xffe3b360
    } else if material == 16 {
        0xff878490
    } else {
        PALETTE[material as usize % 16]
    };
    let brightness = [167, 212, 116, 255, 184, 229][dir as usize];
    let rb = ((color & 0xff00ff) * brightness >> 8) & 0xff00ff;
    let g = ((color & 0x00ff00) * brightness >> 8) & 0x00ff00;
    0xff000000 | rb | g
}

/// Eight 16-row bands of original repeatable pixel patterns. The PSP uses
/// two 4-bit luminance indices per byte and modulates them with vertex color.
pub const fn atlas() -> [u8; 2048] {
    let mut pixels = [0u8; 2048];
    let mut i = 0;
    while i < 4096 {
        let x = i % 32;
        let y = i / 32 % 16;
        let grain = ((x * 13 + y * 7 + (x ^ y) * 37 + x * y * 17) >> 2) % 5;
        let ink = match i / 512 {
            0 => {
                if (x + 3 * y) % 11 == 2 && y % 4 < 2 {
                    5
                } else if (x + y * 5) % 13 == 5 {
                    15
                } else {
                    9 + grain
                }
            }
            1 => {
                if y < 2 + x % 3 / 2 {
                    15
                } else if (x + y * 3) % 7 < 2 {
                    4
                } else {
                    8 + grain
                }
            }
            2 => {
                if ((x + 2 * (y / 4)) / 5 + y / 4) % 4 == 0 {
                    6 + grain
                } else {
                    10 + grain
                }
            }
            3 => {
                if (x + 3 * y) % 17 == 4 {
                    6
                } else {
                    11 + grain
                }
            }
            4 => {
                if (y + (x / 4 + x / 11) % 3) % 6 == 1 && grain > 1 {
                    15
                } else if (y + (x / 8) % 2) % 5 == 2 {
                    7
                } else {
                    10 + grain / 2
                }
            }
            5 => {
                if (x + y / 6) % 5 == 0 {
                    4
                } else if x % 7 == 3 {
                    15
                } else {
                    8 + grain
                }
            }
            6 => {
                if (x / 2 + y / 2 * 3) % 7 < 2 {
                    4 + grain
                } else {
                    10 + grain
                }
            }
            _ => {
                if y % 8 == 0 || (x + y / 8 * 8) % 16 == 0 {
                    5
                } else {
                    10 + grain
                }
            }
        };
        pixels[i / 2] |= (ink as u8) << (i % 2 * 4);
        i += 1;
    }
    pixels
}

pub fn band(material: u8, dir: u8) -> u8 {
    match material {
        1 | 8 if dir == 3 => 0,
        1 | 8 | 2 => 1,
        3 | 12 => 2,
        4 | 9 => 3,
        5 | 17 | 62 | 63 => 4,
        6 if dir != 3 => 5,
        7 | 11 => 6,
        _ => 7,
    }
}

#[test]
fn bands_use_distinct_pixels() {
    let pixels = atlas();
    for (i, band) in pixels.chunks_exact(256).enumerate() {
        assert!(!pixels[..i * 256]
            .chunks_exact(256)
            .any(|other| band == other));
    }
}
