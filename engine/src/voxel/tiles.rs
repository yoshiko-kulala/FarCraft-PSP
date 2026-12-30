//! Local terrain bands. Loading is limited to the PPSSPP preview at startup.
//! Each bit selects a 16x16 T4 tile in increasing band order.
use super::BYTES;
use crate::save::crc;

const TILE: usize = 16 * 16 / 2;
pub const MAX_BYTES: usize = 8 + 8 * TILE + 4;

pub fn apply(bytes: &[u8], atlas: &mut [u8; BYTES]) -> bool {
    if !(12..=MAX_BYTES).contains(&bytes.len())
        || &bytes[..5] != b"FCAT\x01"
        || bytes[6..8] != [0, 0]
    {
        return false;
    }
    let mask = bytes[5];
    let (payload, checksum) = bytes.split_at(bytes.len() - 4);
    if mask == 0
        || payload.len() != 8 + mask.count_ones() as usize * TILE
        || crc(payload).to_le_bytes() != checksum
    {
        return false;
    }

    // No writes until the entire file has passed validation. Keep the
    // existing 32-pixel pitch by repeating each input row horizontally.
    let mut offset = 8;
    for band in 0..8 {
        if mask & (1 << band) == 0 {
            continue;
        }
        let start = band * TILE * 2;
        for row in atlas[start..start + 2 * TILE].chunks_exact_mut(16) {
            let src = &payload[offset..offset + 8];
            row[..8].copy_from_slice(src);
            row[8..].copy_from_slice(src);
            offset += 8;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    fn pack(mask: u8) -> Vec<u8> {
        let mut data = b"FCAT\x01".to_vec();
        data.extend([mask, 0, 0]);
        for i in 0..8 {
            if mask & (1 << i) != 0 {
                data.extend((0..128).map(|p| (i * 23 + p) as u8));
            }
        }
        data.extend(crc(&data).to_le_bytes());
        data
    }

    #[test]
    fn sparse_tiles_keep_the_equipment_and_other_terrain() {
        let base = super::super::atlas();
        for mask in 1..=255u8 {
            let mut out = base;
            let data = pack(mask);
            assert!(apply(&data, &mut out));
            for (i, &v) in out.iter().enumerate() {
                let band = i / 256;
                if band < 8 && mask & (1 << band) != 0 {
                    let pos = (i % 256) / 16 * 8 + i % 8;
                    assert_eq!(v, (band * 23 + pos) as u8);
                } else {
                    assert_eq!(v, base[i]);
                }
            }
        }
    }

    #[test]
    fn invalid_packs_leave_every_byte_unchanged() {
        let base = super::super::atlas();
        let mut out = base;
        let mut reject = |bytes: &[u8]| {
            assert!(!apply(bytes, &mut out));
            assert!(out == base);
        };
        reject(&pack(0));
        let data = pack(0xff);
        for n in 0..data.len() {
            reject(&data[..n]);
        }
        let mut bad = data;
        bad.push(0);
        reject(&bad);
        for index in [0, 4, 5, 6, 7] {
            let mut wrong = pack(0x81);
            wrong.truncate(wrong.len() - 4);
            wrong[index] ^= 1;
            wrong.extend(crc(&wrong).to_le_bytes());
            reject(&wrong);
        }
        let mut bad = pack(0x11);
        bad[200] ^= 1;
        reject(&bad);
    }
}
