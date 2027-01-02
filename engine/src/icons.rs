//! Small item pictures shared by the hotbar, backpack and transfer panel.
//! Layers are drawn back to front. Coordinates are in a 16 by 16 tile;
//! these display choices never enter the inventory or a save.
use crate::{
    inventory::{BUCKET, LAVA_BUCKET, WATER_BUCKET},
    life::{CAMP, FIELD, GRAIN, GUARD, PICK, RATION, SEED},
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

// A curved head with a pale cutting edge and a bound wooden shaft.
const MATTOCK: &[Patch] = &[
    BACK,
    paint(6, 4, 4, 10, 0x995032),
    paint(6, 5, 2, 9, 0xfab965),
    paint(6, 12, 4, 3, 0xbd6c39),
    paint(6, 12, 2, 2, 0xffda85),
    paint(3, 3, 10, 3, 0x81a6ba),
    paint(2, 4, 2, 3, 0xa2c0cb),
    paint(1, 6, 2, 2, 0xd9f2fa),
    paint(12, 4, 2, 3, 0x81a6ba),
    paint(13, 6, 2, 2, 0x81a6ba),
    paint(3, 2, 10, 2, 0xd9f2fa),
    paint(6, 1, 4, 5, 0x465975),
    paint(6, 1, 3, 3, 0x9bb8ca),
    paint(6, 1, 2, 1, 0xd9f2fa),
    paint(6, 7, 4, 1, 0x874832),
];

// A blue cuirass with an open collar and two brass shoulder plates.
const VEST: &[Patch] = &[
    BACK,
    paint(3, 2, 10, 13, 0x36547d),
    paint(3, 3, 9, 10, 0x629bd1),
    paint(4, 4, 4, 8, 0x8ddbf3),
    paint(6, 2, 4, 3, 0x162130),
    paint(7, 5, 2, 1, 0x36547d),
    paint(1, 3, 4, 5, 0xca833d),
    paint(11, 3, 4, 5, 0xca833d),
    paint(2, 2, 3, 4, 0xffce69),
    paint(11, 2, 3, 4, 0xffce69),
    paint(3, 11, 10, 2, 0x794735),
    paint(6, 11, 4, 2, 0xffce69),
];

// A tent with a ridge pole, a sunlit slope and a dark open entrance.
const TENT: &[Patch] = &[
    BACK,
    paint(7, 1, 2, 4, 0xfde0a2),
    paint(9, 1, 4, 2, 0x68e8bb),
    paint(1, 12, 14, 2, 0xbf543d),
    paint(2, 10, 12, 3, 0xea7455),
    paint(3, 8, 10, 3, 0xea7455),
    paint(4, 6, 8, 3, 0xea7455),
    paint(6, 4, 4, 3, 0xea7455),
    paint(2, 11, 3, 2, 0xffbc70),
    paint(3, 9, 3, 2, 0xffbc70),
    paint(4, 7, 3, 2, 0xffbc70),
    paint(6, 4, 2, 3, 0xffbc70),
    paint(6, 11, 4, 3, 0x162130),
    paint(7, 8, 2, 3, 0x162130),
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
        PICK => MATTOCK,
        GUARD => VEST,
        CAMP => TENT,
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
    fn item_silhouettes_differ_even_without_color() {
        let ids = [FIELD, SEED, GRAIN, RATION, PICK, GUARD, CAMP, BUCKET];
        for (i, &id) in ids.iter().enumerate() {
            let a = pixels(id);
            for &other in &ids[..i] {
                let b = pixels(other);
                let different = a
                    .iter()
                    .zip(b)
                    .filter(|(x, y)| (**x == BACK.abgr) != (*y == BACK.abgr))
                    .count();
                assert!(
                    different >= 30,
                    "items {id} and {other} differ by {different} pixels"
                );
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
