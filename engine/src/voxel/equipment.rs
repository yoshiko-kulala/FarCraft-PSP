//! Eight-pixel inlays for the workshop. Keep each row periodic across
//! a greedy face. Use the long axis of a merged deck as the track axis.
use crate::{
    depot::{CHEST, EJECT, FILTER, INTAKE, PIPE},
    life::{CUTTER, KILN, REAPER},
    motion::{GATE, GRIP, RAM},
    pulse::{COMPARE, DELAY, LEVER, WIRE},
    rail::{DETECT, RAIL, RUSH, SWITCH},
};

// Each u32 holds 8 luminance indices in increasing U order. The first
// row is at the top of an upright face. Motifs are symmetric in U.
const CHEST_SIDE: usize = 0;
const CHEST_LID: usize = 1;
const INLET: usize = 2;
const DUCT: usize = 3;
const OUTLET: usize = 4;
const SIEVE: usize = 5;
const DECK: usize = 6;
const BEAM: usize = 7;
const VENT: usize = 8;
const RELAY: usize = 9;
const RING: usize = 10;
const SHUTTER: usize = 11;
const RIBS: usize = 12;
const SAW: usize = 13;
const PLATE: usize = 14;

#[rustfmt::skip]
const MOTIFS: [[u32; 8]; 15] = [
    // Curved brass clasp and double band around a shipping chest.
    [0x4ffffff4, 0xc6aaaa6c, 0x804ff408, 0x00f77f00, 0xb60ff06b, 0xb880088b, 0xcd8888dc, 0x40000004],
    [0x6ffffff6, 0xf088880f, 0xfac66caf, 0xfa6ff6af, 0xfa6ff6af, 0xfac66caf, 0xf088880f, 0x6ffffff6],
    // Intake, pipe, ejector and four mesh windows of a sorting rack.
    [0x7ffffff7, 0xfd9999df, 0xf930039f, 0xf900009f, 0x89000098, 0x89300398, 0x68aaaa86, 0x04444440],
    [0x4cccccc4, 0xb400004b, 0xf8cccc8f, 0xf8ffff8f, 0xe899998e, 0xc844448c, 0xb400004b, 0x04444440],
    [0x4ffffff4, 0xf700007f, 0xc08ff80c, 0xc0f00f0c, 0xc0f00f0c, 0xc08ff80c, 0xb700007b, 0x04444440],
    [0x8ffffff8, 0xf77ee77f, 0xf00aa00f, 0xfeeffeef, 0xfeeffeef, 0xf00aa00f, 0xf77ee77f, 0x48888884],
    // Two rails and two sleepers, then a truss for a side face.
    [0x06600660, 0xffffffff, 0x08800880, 0x4bb44bb4, 0x4bb44bb4, 0x08800880, 0xffffffff, 0x06600660],
    [0xffffffff, 0x00000000, 0xf500005f, 0xdc5005cd, 0x85c55c58, 0xa06cc60a, 0x00000000, 0xcccccccc],
    // Kiln hood, signal traces, relay socket and a split door.
    [0x7ffffff7, 0xf898898f, 0x80aaaa08, 0xe800008e, 0xc0a00a0c, 0xb0affa0b, 0x90000009, 0x4bbbbbb4],
    [0x00088000, 0x00088000, 0x008ff800, 0x88f55f88, 0x88f55f88, 0x008ff800, 0x00088000, 0x00088000],
    [0x48888884, 0xf200002f, 0xc08ff80c, 0xc0feef0c, 0xc0feef0c, 0xc08ff80c, 0xb200002b, 0x48888884],
    [0x8ffffff8, 0xce8008ec, 0xc890098c, 0xc290092c, 0xc8f00f8c, 0xc290092c, 0xc890098c, 0x48800884],
    // Piston ribs, harvesting teeth and bolted switch plate.
    [0xffffffff, 0xa600006a, 0xff8888ff, 0x00000000, 0xff8888ff, 0x00000000, 0xaf0000fa, 0x48888884],
    [0x8ffffff8, 0xf060060f, 0x600ff006, 0x60faaf06, 0x60faaf06, 0x600ff006, 0x80600608, 0x48888884],
    [0x4ffffff4, 0xf200002f, 0xf09bb90f, 0xf0bffb0f, 0xf0bffb0f, 0xf09bb90f, 0xf200002f, 0x48888884],
];

pub const fn tile(item: u8, dir: u8) -> Option<usize> {
    Some(match item {
        CHEST if dir == 3 => CHEST_LID,
        CHEST => CHEST_SIDE,
        INTAKE => INLET,
        PIPE => DUCT,
        EJECT => OUTLET,
        FILTER => SIEVE,
        RAIL..=SWITCH if dir == 3 => DECK,
        RAIL..=SWITCH => BEAM,
        KILN => VENT,
        WIRE => RELAY,
        LEVER..=crate::pulse::PLATE => PLATE,
        DELAY..=COMPARE => RING,
        RAM | GRIP => RIBS,
        GATE => SHUTTER,
        REAPER | CUTTER => SAW,
        _ => return None,
    })
}

pub const fn tint(item: u8) -> Option<u32> {
    Some(match item {
        CHEST => 0xff56abea,
        INTAKE => 0xffc7c754,
        PIPE => 0xffd6b380,
        EJECT => 0xff8399f7,
        FILTER => 0xffcf91cb,
        RAIL => 0xffd5d8cb,
        RUSH => 0xff57b9ff,
        DETECT => 0xffabdf6e,
        SWITCH => 0xffe298d9,
        KILN => 0xff928fbb,
        WIRE => 0xff53a0fb,
        LEVER..=crate::pulse::PLATE => 0xff9fe7e9,
        DELAY..=COMPARE => 0xffd8a8be,
        RAM | GRIP => 0xff8eacc8,
        GATE => 0xff9bb688,
        REAPER | CUTTER => 0xff88cbbf,
        _ => return None,
    })
}

pub const fn ink(x: usize, y: usize) -> u8 {
    if y >= MOTIFS.len() * 8 {
        return 0;
    }
    ((MOTIFS[y / 8][y % 8] >> (4 * (x % 8))) & 15) as u8
}
