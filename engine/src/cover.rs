//! PPSSPP ONLY. Reject a subterranean section only behind a common opaque slab.
use crate::{
    edit::Edits,
    stream::{Key, Stream},
    terrain::Tile,
};
pub fn slab(tile: &Tile, edits: &Edits, key: Key) -> u8 {
    // Full planes y=17..22 inclusive. Ground top and sea are solid geometry.
    let mut mask = 63u8;
    for z in 0..16 {
        for x in 0..16 {
            let c = tile.col(x, z);
            for [lo, hi] in [c.cave, c.vault] {
                if lo <= hi && hi >= 17 && lo <= 22 {
                    let a = lo.max(17) - 17;
                    let b = hi.min(22) - 16;
                    mask &= !((1u8 << b) - (1u8 << a));
                }
            }
            if mask == 0 {
                return 0;
            }
        }
    }
    for change in edits.region(key) {
        let y = change.cell[1];
        if (17..=22).contains(&y) && change.material == 0 {
            mask &= !(1 << (y - 17));
        }
    }
    mask
}
pub fn mask(s: &Stream) -> [u8; 289] {
    let mut result = [0; 289];
    let r = s.radius;
    let i = |x: i32, z: i32| ((x + 8) + 17 * (z + 8)) as usize;
    // Every ray segment stays within the axis-aligned rectangle to the eye.
    // Missing, dirty or differently keyed chunks are always treated as open.
    for z0 in 0..=2 * r {
        let z = (z0 + 1) / 2 * if z0 % 2 == 0 { 1 } else { -1 };
        for x0 in 0..=2 * r {
            let x = (x0 + 1) / 2 * if x0 % 2 == 0 { 1 } else { -1 };
            let k = [s.center[0] + x, s.center[1] + z];
            let slot = &s.slots[s.index(k)];
            let mut m = if slot.key == Some(k) && slot.dirty_sections == 0 {
                slot.slab
            } else {
                0
            };
            if x != 0 {
                m &= result[i(x - x.signum(), z)];
            }
            if z != 0 {
                m &= result[i(x, z - z.signum())];
            }
            result[i(x, z)] = m;
        }
    }
    result
}
#[test]
fn all_occluders_are_solid() {
    use crate::terrain::Terrain;
    for seed in [7, 73, 91] {
        let t = Terrain::islands(seed);
        for x in -8..=8 {
            let mut tile = Tile::default();
            tile.generate(t, x * 16, 0);
            let mut edits = Edits::default();
            edits.set(t, [x * 16 + 7, 20, 4], 0);
            let m = slab(&tile, &edits, [x, 0]);
            for y in 17..=22 {
                if m & (1 << (y - 17)) != 0 {
                    for a in 0..16 {
                        for b in 0..16 {
                            assert_ne!(
                                edits
                                    .get([x * 16 + a, y, b])
                                    .unwrap_or_else(|| tile.col(a, b).block(y)),
                                0
                            );
                        }
                    }
                }
            }
        }
    }
}
