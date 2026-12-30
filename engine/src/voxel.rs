//! Palette in ABGR word order. 0 denotes air.
#[cfg(feature = "equipment")]
mod equipment;
pub mod tiles;
pub const HEIGHT: usize = if cfg!(feature = "equipment") {
    256
} else {
    128
};
pub const BYTES: usize = 16 * HEIGHT;

pub const PALETTE: [u32; 16] = [
    0, 0xff6ac29d, 0xff5b93b2, 0xff9f9498, 0xffa7d8f4, 0xffd9b04c, 0xff476b84, 0xff63993f,
    0xff82cfcb, 0xffebece9, 0xff6490e4, 0xff96ba44, 0xff7e5362, 0xff467894, 0xff5ba8c9, 0xffdcfafb,
];
/// Evaluate each of the six face colors once per material at compile time.
/// The table and the arithmetic path share the exact same rounding.
#[cfg(feature = "shade-table")]
static SHADES: [[u32; 6]; 64] = {
    let mut values = [[0; 6]; 64];
    let mut id = 0;
    while id < values.len() {
        let mut face = 0;
        while face < 6 {
            values[id][face] = shade_direct(id as u8, face as u8);
            face += 1;
        }
        id += 1;
    }
    values
};

#[inline]
pub const fn shade(material: u8, dir: u8) -> u32 {
    #[cfg(feature = "shade-table")]
    if material < 64 {
        return SHADES[material as usize][dir as usize];
    }
    shade_direct(material, dir)
}

#[inline]
const fn shade_direct(material: u8, dir: u8) -> u32 {
    let color = if material == crate::inventory::BUCKET {
        0xffc5b9aa
    } else if material == crate::inventory::WATER_BUCKET {
        0xfff5b646
    } else if material == crate::inventory::LAVA_BUCKET {
        0xff246afa
    } else if material == 48 {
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
    #[cfg(feature = "equipment")]
    let color = match equipment::tint(material) {
        Some(tint) => tint,
        None => color,
    };
    let brightness = [167, 212, 116, 255, 184, 229][dir as usize];
    let rb = ((color & 0xff00ff) * brightness >> 8) & 0xff00ff;
    let g = ((color & 0x00ff00) * brightness >> 8) & 0x00ff00;
    0xff000000 | rb | g
}

/// Eight 16-row terrain bands and optionally fifteen 8-row equipment bands.
/// Each byte holds two luminance indices, modulated with vertex color.
pub const fn atlas() -> [u8; BYTES] {
    let mut pixels = [0u8; BYTES];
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
    #[cfg(feature = "equipment")]
    while i < BYTES * 2 {
        let ink = equipment::ink(i % 32, i / 32 - 128);
        pixels[i / 2] |= ink << (4 * (i % 2));
        i += 1;
    }
    pixels
}

/// Keep both ends of each face representable as unsigned byte coordinates.
/// Equipment rows use 8 pixels per motif and leave the final 8 rows free.
pub fn surface(material: u8, dir: u8) -> (u8, u8) {
    #[cfg(feature = "equipment")]
    if let Some(index) = equipment::tile(material, dir) {
        return (128 + 8 * index as u8, 8);
    }
    (band(material, dir) * 16, 16)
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

#[cfg(all(test, feature = "equipment"))]
#[test]
fn equipment_pixels_repeat_and_do_not_replace_natural_materials() {
    let pixels = atlas();
    let mut rows = [false; 15];
    for m in 0..64 {
        for d in 0..6 {
            let (y, h) = surface(m, d);
            let custom = equipment::tint(m).is_some();
            assert_eq!(y >= 128, custom);
            assert!(y as usize + h as usize <= 248);
            if custom {
                assert!(matches!(m, 18..=37 | 40..=45 | 56 | 57));
                assert_eq!(h, 8);
                rows[((y - 128) / 8) as usize] = true;
            } else {
                assert_eq!((y, h), (band(m, d) * 16, 16));
            }
        }
    }
    assert!(rows.iter().all(|&v| v));
    for (i, tile) in pixels[2048..3968].chunks_exact(128).enumerate() {
        assert!(!pixels[2048..2048 + i * 128]
            .chunks_exact(128)
            .any(|t| t == tile));
        for row in tile.chunks_exact(16) {
            assert!(row.chunks_exact(4).all(|repeat| repeat == &row[..4]));
        }
    }
}

#[cfg(all(test, feature = "shade-table"))]
#[test]
fn all_six_colors_match_the_arithmetic_for_every_id() {
    assert_eq!(core::mem::size_of_val(&SHADES), 1536);
    for id in 0..=255 {
        for dir in 0..6 {
            assert_eq!(shade(id, dir), shade_direct(id, dir));
        }
    }
}
