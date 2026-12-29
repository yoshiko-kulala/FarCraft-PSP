//! Sparse changes sorted by chunk, then by position. AIR is a real override.
use crate::{
    chunk::Section,
    simulation::{Blocks, Player},
    stream::{key, Key},
    terrain::{Terrain, HEIGHT, LIMIT},
};
use alloc::vec::Vec;
pub type Cell = [i32; 3];
pub const MAX_EDITS: usize = 65_536;
pub const MATERIALS: [u8; 9] = [10, 1, 3, 4, 6, 7, 9, 11, 12];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub cell: Cell,
    pub material: u8,
}
pub fn order([x, y, z]: Cell) -> (Key, i32, i32, i32) {
    (key(x, z), y, z, x)
}
// PSP's generic memmove copies a byte at a time. Carry a whole record
// through long tails, forward on insert and backward on deletion.
#[inline(never)]
fn shift_words<'a>(entries: impl Iterator<Item = &'a mut Change>, carry: &mut Change) {
    // Swapping the struct as a whole produced unaligned loads and stores
    // on MIPS. Let the compiler see the alignment of each coordinate.
    for Change { cell, material } in entries {
        for axis in 0..3 {
            core::mem::swap(&mut cell[axis], &mut carry.cell[axis]);
        }
        core::mem::swap(material, &mut carry.material);
    }
}

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Edits(pub Vec<Change>);
impl Edits {
    pub fn get(&self, cell: Cell) -> Option<u8> {
        self.0
            .binary_search_by_key(&order(cell), |v| order(v.cell))
            .ok()
            .map(|i| self.0[i].material)
    }
    pub fn set(&mut self, t: Terrain, cell: Cell, material: u8) -> bool {
        let [x, y, z] = cell;
        if !(1..HEIGHT).contains(&y)
            || x.unsigned_abs() > LIMIT as u32
            || z.unsigned_abs() > LIMIT as u32
            || (material > 59 && !matches!(material, 60..=63))
        {
            return false;
        }
        let original = t.block(x, y, z);
        match self.0.binary_search_by_key(&order(cell), |v| order(v.cell)) {
            Ok(i) => {
                if self.0[i].material == material {
                    return false;
                }
                if original == material {
                    if cfg!(feature = "edit-words") && self.0.len() - i > 64 {
                        let mut carry = self.0.pop().unwrap();
                        shift_words(self.0[i..].iter_mut().rev(), &mut carry);
                    } else {
                        self.0.remove(i);
                    }
                } else {
                    self.0[i].material = material
                }
            }
            Err(i) => {
                if original == material || self.0.len() >= MAX_EDITS {
                    return false;
                }
                // A decoded save may have a non-power-of-two capacity.
                // Never double the buffer beyond the world's edit limit.
                let len = self.0.len();
                if len == self.0.capacity() && len > MAX_EDITS / 2 {
                    self.0.reserve_exact(MAX_EDITS - len);
                }
                let mut entry = Change { cell, material };
                if cfg!(feature = "edit-words") && self.0.len() - i >= 64 {
                    shift_words(self.0[i..].iter_mut(), &mut entry);
                    self.0.push(entry);
                } else {
                    self.0.insert(i, entry);
                }
            }
        }
        true
    }
    pub fn region(&self, k: Key) -> &[Change] {
        let a = self.0.partition_point(|e| order(e.cell).0 < k);
        let b = self.0.partition_point(|e| order(e.cell).0 <= k);
        &self.0[a..b]
    }
    pub fn overlay(&self, s: &mut Section, key: Key, y: i32) {
        self.overlay_rows(s, key, y, |_, _, _| {});
    }
    pub(crate) fn overlay_rows(
        &self,
        s: &mut Section,
        [x, z]: Key,
        y: i32,
        mut update: impl FnMut(usize, u32, bool),
    ) {
        if self.0.is_empty() {
            return;
        }
        for dz in -1..=1 {
            for dx in -1..=1 {
                let entries = self.region([x + dx, z + dz]);
                let first = entries.partition_point(|e| e.cell[1] < y - 1);
                for e in &entries[first..] {
                    let [a, b, c] = e.cell;
                    if b > y + 16 {
                        break;
                    }
                    let (u, v) = (a - x * 16, c - z * 16);
                    if (-1..=16).contains(&u) && (-1..=16).contains(&v) {
                        let value = if e.material == crate::motion::OPEN {
                            0
                        } else {
                            e.material
                        };
                        s.set(u, b - y, v, value);
                        update(
                            ((b - y + 1) * 18 + v + 1) as usize,
                            1u32 << (u + 1),
                            value != 0,
                        );
                    }
                }
            }
        }
    }
}
/// A changed cell can also expose a face just above or below its section.
pub fn sections(y: i32) -> u8 {
    let mut mask = 0;
    for h in y - 1..=y + 1 {
        if (0..HEIGHT).contains(&h) {
            mask |= 1 << (h / 16);
        }
    }
    mask
}

pub fn affected([x, _, z]: Cell, mut add: impl FnMut(Key)) {
    let k = key(x, z);
    add(k);
    for (a, b) in [(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)] {
        let n = key(a, b);
        if n != k {
            add(n);
        }
    }
    // A corner edit can shade the diagonal chunk even without a shared face.
    let across = |n: i32| match n.rem_euclid(16) {
        0 => -1,
        15 => 1,
        _ => 0,
    };
    let (a, b) = (across(x), across(z));
    if a != 0 && b != 0 {
        add([k[0] + a, k[1] + b]);
    }
}

#[derive(Debug, Copy, Clone, PartialEq)]
pub struct Hit {
    pub cell: Cell,
    pub adjacent: Cell,
}
/// Grid DDA. World integer offsets are applied after the local traversal.
pub fn ray(w: &impl Blocks, p: Player) -> Option<Hit> {
    let origin = p.eye();
    let dir = p.direction();
    let mut c = origin.map(|x| libm::floorf(x) as i32);
    let step = dir.map(|d| if d < 0. { -1 } else { 1 });
    let delta = dir.map(|v| {
        if v.abs() < 1e-6 {
            f32::INFINITY
        } else {
            1. / v.abs()
        }
    });
    let mut t = [0.; 3];
    for i in 0..3 {
        let offset = if step[i] > 0 {
            c[i] as f32 + 1. - origin[i]
        } else {
            origin[i] - c[i] as f32
        };
        t[i] = if delta[i].is_finite() {
            offset * delta[i]
        } else {
            f32::INFINITY
        };
    }
    let to_world = |c: Cell| [p.base[0] * 16 + c[0], c[1], p.base[1] * 16 + c[2]];
    for _ in 0..32 {
        let mut axis = 0;
        for i in 1..3 {
            if t[i] < t[axis] {
                axis = i;
            }
        }
        if t[axis] > 7.5 {
            return None;
        }
        let adjacent = to_world(c);
        c[axis] += step[axis];
        t[axis] += delta[axis];
        let cell = to_world(c);
        if w.block(cell[0], cell[1], cell[2]) != 0 {
            return Some(Hit { cell, adjacent });
        }
    }
    None
}
#[test]
fn horizontal_vertical_and_boundary_changes() {
    let t = Terrain::classic(7);
    let mut e = Edits::default();
    assert!(e.set(t, [-1, 80, 16], 4));
    assert!(e.set(t, [0, 80, 16], 6));
    let mut s = Section::default();
    e.overlay(&mut s, [-1, 1], 80);
    assert_eq!(s.get([15, 0, 0]), 4);
    assert_eq!(s.0[crate::chunk::OFFSET + 16], 6);
    let mut updates = Vec::new();
    affected([-1, 80, 16], |k| updates.push(k));
    assert_eq!(updates, [[-1, 1], [0, 1], [-1, 0], [0, 0]]);
    assert!(e.set(t, [0, 80, 16], 0));
    assert_eq!(e.get([0, 80, 16]), None);
    struct BoxRoom;
    impl Blocks for BoxRoom {
        fn block(&self, _: i32, y: i32, z: i32) -> u8 {
            (z <= -1 || y == 0) as u8
        }
    }
    let mut p = Player::spawn(&BoxRoom, [0, 0]);
    p.pos = [0.5, 1., 2.5];
    p.pitch = 0.;
    assert_eq!(
        ray(&BoxRoom, p),
        Some(Hit {
            cell: [0, 2, -1],
            adjacent: [0, 2, 0]
        })
    );
    p.pitch = -1.5;
    assert_eq!(ray(&BoxRoom, p).unwrap().cell, [0, 0, 2]);
    assert!(p.overlaps([0, 1, 2]));
}

#[test]
fn edits_match_sorted_inserts_removals_and_replacements() {
    let t = Terrain::classic(7);
    let mut actual = Edits::default();
    let mut expected = Vec::<Change>::new();
    let mut apply = |cell: Cell, material| {
        assert_eq!(t.block(cell[0], cell[1], cell[2]), 0);
        let changed = match expected.binary_search_by_key(&order(cell), |e| order(e.cell)) {
            Ok(i) if material == 0 => {
                expected.remove(i);
                true
            }
            Ok(i) => core::mem::replace(&mut expected[i].material, material) != material,
            Err(i) if material != 0 => {
                expected.insert(i, Change { cell, material });
                true
            }
            _ => false,
        };
        assert_eq!(actual.set(t, cell, material), changed);
        assert_eq!(actual.0, expected);
    };
    for x in (-80..80).rev() {
        apply([x, 94, 1], 6);
    }
    for tail in [0, 1, 63, 64, 65, 128, 159] {
        let p = [79 - tail, 94, 1];
        for material in [0, 0, 10, 10, 3, 6] {
            apply(p, material);
        }
    }
    for i in 0..1024 {
        apply(
            [(i * 31) % 193 - 96, 94, i % 3 - 1],
            [1, 10, 0, 0][i as usize % 4],
        );
    }
}

#[test]
fn edits_keep_the_whole_large_world_and_respect_the_limit() {
    let t = Terrain::classic(7);
    let mut edits = crate::benchmark::archive();
    let before = edits.clone();
    for x in 0..512 {
        assert!(edits.set(t, [x, 94, 1], 3));
    }
    assert_eq!(edits.0.len(), MAX_EDITS);
    assert!(!edits.set(t, [-2, 94, 1], 10));
    for x in (0..512).rev() {
        assert_eq!(edits.get([x, 94, 1]), Some(3));
        assert!(edits.set(t, [x, 94, 1], 0));
    }
    assert_eq!(edits, before);
}
