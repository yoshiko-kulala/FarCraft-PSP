//! Small item pictures shared by the hotbar, backpack and transfer panel.
//! Layers are drawn back to front. Coordinates are in a 16 by 16 tile;
//! these display choices never enter the inventory or a save.
use crate::{
    inventory::{BUCKET, LAVA_BUCKET, WATER_BUCKET},
    life::{FIELD, GRAIN, RATION, SEED},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Patch {
    pub left: u8,
    pub top: u8,
    pub right: u8,
    pub bottom: u8,
    pub abgr: u32,
}

const fn paint(x: u8, y: u8, w: u8, h: u8, rgb: u32) -> Patch {
    assert!(w != 0 && h != 0 && x + w <= 16 && y + h <= 16 && rgb <= 0xffffff);
    Patch {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
        abgr: 0xff000000 | (rgb.swap_bytes() >> 8),
    }
}

const BACK: Patch = paint(0, 0, 16, 16, 0x162130);

// Short parallel furrows with a cutaway through the soil.
const BED: &[Patch] = &[
    BACK,
    paint(1, 2, 14, 12, 0x744435),
    paint(1, 2, 14, 8, 0x995632),
    paint(1, 2, 3, 8, 0xd79653),
    paint(6, 2, 4, 8, 0xd79653),
    paint(12, 2, 3, 8, 0xd79653),
    paint(1, 2, 2, 6, 0xf3c37b),
    paint(6, 2, 2, 6, 0xf3c37b),
    paint(12, 2, 2, 6, 0xf3c37b),
    paint(3, 11, 2, 1, 0xcd8450),
    paint(9, 12, 3, 1, 0xcd8450),
];

// A pale seed coat, a stem and two unequal leaves.
const SPROUT: &[Patch] = &[
    BACK,
    paint(7, 5, 2, 7, 0x7bb44e),
    paint(9, 2, 6, 4, 0x6eba65),
    paint(8, 4, 5, 3, 0x6eba65),
    paint(10, 2, 5, 2, 0xc4ef7b),
    paint(1, 4, 5, 4, 0x4b9846),
    paint(3, 6, 4, 3, 0x4b9846),
    paint(1, 4, 4, 2, 0x99df61),
    paint(5, 11, 6, 4, 0xd89348),
    paint(4, 12, 8, 2, 0xd89348),
    paint(5, 11, 3, 2, 0xffe7a3),
];

const EAR: &[Patch] = &[
    BACK,
    paint(7, 3, 2, 12, 0xc78933),
    paint(7, 0, 2, 4, 0xffe480),
    paint(3, 2, 3, 3, 0xffe480),
    paint(5, 4, 2, 2, 0xe9a63e),
    paint(10, 2, 3, 3, 0xffdd58),
    paint(9, 4, 2, 2, 0xcb8526),
    paint(3, 6, 3, 3, 0xffe480),
    paint(5, 8, 2, 2, 0xe9a63e),
    paint(10, 6, 3, 3, 0xffdd58),
    paint(9, 8, 2, 2, 0xcb8526),
    paint(2, 10, 3, 2, 0x8ab752),
    paint(4, 12, 3, 2, 0x669046),
    paint(11, 10, 3, 2, 0xb5c85c),
    paint(9, 12, 3, 2, 0x779b45),
];

// A toasted loaf with three diagonal cuts in the crust.
const LOAF: &[Patch] = &[
    BACK,
    paint(1, 6, 14, 6, 0x9a522a),
    paint(3, 4, 10, 9, 0x9a522a),
    paint(2, 5, 12, 6, 0xe98b3a),
    paint(1, 7, 14, 3, 0xe98b3a),
    paint(4, 3, 8, 7, 0xf7b75e),
    paint(3, 4, 10, 5, 0xf7b75e),
    paint(5, 4, 2, 2, 0xffefae),
    paint(4, 6, 2, 2, 0xffefae),
    paint(8, 4, 2, 2, 0xffefae),
    paint(7, 6, 2, 2, 0xffefae),
    paint(11, 4, 2, 2, 0xffefae),
    paint(10, 6, 2, 2, 0xffefae),
];

const fn pail(fill: u32) -> [Patch; 8] {
    [
        BACK,
        paint(4, 1, 8, 2, 0xbecad5),
        paint(2, 3, 2, 3, 0xbecad5),
        paint(12, 3, 2, 3, 0xbecad5),
        paint(2, 6, 12, 7, 0x94a4b5),
        paint(3, 13, 10, 2, 0x6c8398),
        paint(1, 5, 14, 2, 0xe9f6fc),
        paint(4, 6, 8, 6, fill),
    ]
}

const EMPTY: [Patch; 8] = pail(0x223245);
const WATER: [Patch; 8] = pail(0x46b6f5);
const LAVA: [Patch; 8] = pail(0xfa6a24);

pub fn layers(item: u8) -> Option<&'static [Patch]> {
    Some(match item {
        FIELD => BED,
        SEED => SPROUT,
        GRAIN => EAR,
        RATION => LOAF,
        BUCKET => &EMPTY,
        WATER_BUCKET => &WATER,
        LAVA_BUCKET => &LAVA,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pixels(id: u8) -> [u32; 256] {
        let mut out = [0; 256];
        let patches = layers(id).unwrap();
        assert!(patches.len() <= 16);
        for p in patches {
            for y in p.top..p.bottom {
                for x in p.left..p.right {
                    out[y as usize * 16 + x as usize] = p.abgr;
                }
            }
        }
        assert!(out.iter().all(|color| color >> 24 == 255));
        out
    }

    #[test]
    fn crop_silhouettes_differ_even_without_color() {
        let ids = [FIELD, SEED, GRAIN, RATION];
        for (i, &id) in ids.iter().enumerate() {
            let a = pixels(id);
            for &other in &ids[..i] {
                let b = pixels(other);
                let different = a
                    .iter()
                    .zip(b)
                    .filter(|(x, y)| (**x == BACK.abgr) != (*y == BACK.abgr))
                    .count();
                assert!(different >= 30);
            }
        }
        assert!(layers(0).is_none() && layers(255).is_none());
    }

    #[test]
    fn pail_changes_only_the_contents() {
        let empty = pixels(BUCKET);
        for (id, color) in [(WATER_BUCKET, 0xfff5b646), (LAVA_BUCKET, 0xff246afa)] {
            let full = pixels(id);
            for i in 0..256 {
                if (4..12).contains(&(i % 16)) && (6..12).contains(&(i / 16)) {
                    assert_eq!((empty[i], full[i]), (0xff453222, color));
                } else {
                    assert_eq!(empty[i], full[i]);
                }
            }
        }
    }
}
