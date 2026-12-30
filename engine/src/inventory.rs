//! Stable item IDs. Slot contents are independent of the selected hotbar index.
use crate::edit::MATERIALS;
// The first 64 slots retain their on-disk indices. 60..=63 are world
// states (moving machine parts and flowing liquids), never pack choices.
pub const BLOCK_IDS: usize = 64;
pub const BUCKET: u8 = 64;
pub const WATER_BUCKET: u8 = 65;
pub const LAVA_BUCKET: u8 = 66;
pub const ITEMS: usize = LAVA_BUCKET as usize + 1;
pub const PACK_LEN: usize = NAMES.len() - 1 + ITEMS - BLOCK_IDS;
pub fn bucket(id: u8) -> bool {
    matches!(id, BUCKET | WATER_BUCKET | LAVA_BUCKET)
}
pub fn pack_item(cursor: usize) -> u8 {
    if cursor < NAMES.len() - 1 {
        (cursor + 1) as u8
    } else {
        (BLOCK_IDS + cursor - (NAMES.len() - 1)) as u8
    }
}
pub fn pack_cursor(item: u8) -> usize {
    if bucket(item) {
        NAMES.len() - 1 + (item - BUCKET) as usize
    } else {
        item as usize - 1
    }
}
pub const MAX_STACK: u16 = 999;
pub const NAMES: [&str; 60] = [
    "AIR", "MEADOW", "EARTH", "SLATE", "SAND", "WATER", "CEDAR", "PINE", "DUNE", "SNOW", "EMBER",
    "MINT", "BASALT", "SHALE", "HONEY", "PEARL", "GRAVEL", "LAVA", "TRACE", "LEVER", "BUTTON",
    "PLATE", "DELAY", "SENSOR", "INVERT", "AND", "OR", "XOR", "CLOCK", "LATCH", "COMPARE", "RAM",
    "GRIP", "GATE", "TRACK", "RUSH", "DETECT", "FORK", "CART", "CARGO", "CHEST", "INTAKE", "PIPE",
    "EJECT", "FILTER", "KILN", "FIELD", "SEED", "GRAIN", "RATION", "PICK", "GUARD", "SAIL",
    "BOOST", "CAMP", "DEN", "REAPER", "CUTTER", "ALLOY", "PLUME",
];
pub fn name(m: u8) -> &'static str {
    match m {
        BUCKET => "BUCKET",
        WATER_BUCKET => "WATER PAIL",
        LAVA_BUCKET => "LAVA PAIL",
        _ => NAMES.get(m as usize).copied().unwrap_or("?"),
    }
}
pub const DIRECTIONS: [[i32; 3]; 4] = [[0, 0, -1], [1, 0, 0], [0, 0, 1], [-1, 0, 0]];
pub const COMPASS: [&str; 4] = ["N", "E", "S", "W"];
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bag {
    pub bar: [u8; 9],
    pub counts: [u16; ITEMS],
    pub facing: u8,
    pub invert: bool,
    pub creative: bool,
}
impl Default for Bag {
    fn default() -> Self {
        Self {
            bar: MATERIALS,
            counts: [0; ITEMS],
            facing: 0,
            invert: false,
            creative: true,
        }
    }
}
impl Bag {
    pub fn count(&self, m: u8) -> u16 {
        self.counts.get(m as usize).copied().unwrap_or(0)
    }
    pub fn add(&mut self, m: u8, n: u16) -> bool {
        if m == 0 || m as usize >= ITEMS || n > MAX_STACK - self.count(m) {
            return false;
        }
        self.counts[m as usize] += n;
        true
    }
    pub fn take(&mut self, m: u8, n: u16) -> bool {
        if m == 0 || m as usize >= ITEMS || self.count(m) < n {
            return false;
        }
        self.counts[m as usize] -= n;
        true
    }
    pub fn valid(&self) -> bool {
        self.facing < 4
            && self
                .bar
                .iter()
                .all(|&m| (m > 0 && (m as usize) < NAMES.len()) || bucket(m))
            && self.counts[0] == 0
            && self.counts.iter().all(|&n| n <= MAX_STACK)
    }
}
#[test]
fn stacks_reject_partial_transfers() {
    let mut b = Bag::default();
    assert!(b.add(6, 999));
    assert!(!b.add(6, 1));
    assert!(!b.take(6, 1000));
    assert!(b.take(6, 999));
    assert_eq!(b, Bag::default());
}
