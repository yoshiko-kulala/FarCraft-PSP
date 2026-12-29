//! Stable item IDs. Slot contents are independent of the selected hotbar index.
use crate::edit::MATERIALS;
pub const ITEMS: usize = 64;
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
    NAMES.get(m as usize).copied().unwrap_or("?")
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
                .all(|&m| m > 0 && (m as usize) < NAMES.len())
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
