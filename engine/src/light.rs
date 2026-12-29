//! A sky column and a local, six-connected flood. Time affects sky only.
use crate::{
    edit::{Cell, Edits},
    render::Vertex,
    stream::{key, Key},
    terrain::{Terrain, Tile, HEIGHT},
};
use alloc::vec::Vec;
pub const DAY: u32 = 60 * 600;
pub const PEARL: u8 = 15;
pub fn sky(tick: u32) -> u8 {
    let quarter = DAY / 4;
    let d = (tick % DAY).min(DAY - tick % DAY);
    (15 - (d.saturating_sub(quarter / 2) * 13 / quarter).min(13)) as u8
}
/// Lamps and overridden columns still go through Field::shade. For an
/// immutable unedited tile the ceiling is identical in every section.
#[cfg(feature = "me-lab")]
pub fn skylight(tile: &Tile, vertices: &mut [Vertex]) {
    let mut height = [0u8; 324];
    for z in -1..=16 {
        for x in -1..=16 {
            height[((z + 1) * 18 + x + 1) as usize] = tile.col(x, z).crest() as u8;
        }
    }
    for v in vertices {
        let [x, y, z] = v.xyz.map(|q| q as usize);
        let p = (z + 1) * 18 + x + 1;
        if y + 1
            < height[p]
                .min(height[p - 1])
                .min(height[p - 18])
                .min(height[p - 19]) as usize
        {
            let c = v.color as u32;
            v.color = (((c & 31) * 6 / 16)
                | ((((c >> 5) & 63) * 6 / 16) << 5)
                | ((((c >> 11) & 31) * 6 / 16) << 11)) as u16;
        }
    }
}
fn cover(t: Terrain, e: &Edits, x: i32, z: i32) -> i32 {
    let c = t.column(x, z);
    let mut top = c.crest();
    for a in e.region(key(x, z)) {
        if a.cell[0] == x && a.cell[2] == z && a.material != 0 {
            top = top.max(a.cell[1]);
        }
    }
    while top > 0 && e.get([x, top, z]).unwrap_or_else(|| c.block(top)) == 0 {
        top -= 1;
    }
    top
}
// A 16-cell section and a halo wider than the maximum reach. A cell is
// enqueued once, starting from *all* lamps, so brighter paths win.
#[derive(Default)]
pub struct Field {
    values: Vec<u8>,
    todo: Vec<u16>,
    base: Cell,
}
pub fn lamps(e: &Edits, [a, b]: Key, mut visit: impl FnMut(Cell)) {
    if e.0.is_empty() {
        return;
    }
    for x in a - 1..=a + 1 {
        for z in b - 1..=b + 1 {
            for v in e.region([x, z]) {
                if v.material == PEARL {
                    visit(v.cell);
                }
            }
        }
    }
}
impl Field {
    fn index(&self, [x, y, z]: Cell) -> Option<usize> {
        let [a, b, c] = self.base;
        let (u, v, w) = (x - a, y - b, z - c);
        (((u | v | w) as u32) < 32).then(|| (u + 32 * w + 1024 * v) as usize)
    }
    fn fill(&mut self, t: Terrain, e: &Edits, [a, b]: Key, y: i32) {
        self.base = [a * 16 - 8, y - 8, b * 16 - 8];
        self.values.clear();
        self.todo.clear();
        lamps(e, [a, b], |cell| {
            if let Some(i) = self.index(cell) {
                if self.values.is_empty() {
                    self.values.resize(32768, 0);
                }
                self.values[i] = 15;
                self.todo.push(i as u16);
            }
        });
        let mut i = 0;
        while i < self.todo.len() {
            let p = self.todo[i] as usize;
            i += 1;
            let v = self.values[p].saturating_sub(2);
            if v == 0 {
                continue;
            }
            let [x, y, z] = self.base;
            let (x, y, z) = (
                x + (p & 31) as i32,
                y + (p >> 10) as i32,
                z + ((p >> 5) & 31) as i32,
            );
            for cell in [
                [x - 1, y, z],
                [x + 1, y, z],
                [x, y - 1, z],
                [x, y + 1, z],
                [x, y, z - 1],
                [x, y, z + 1],
            ] {
                let Some(j) = self.index(cell) else {
                    continue;
                };
                if self.values[j] != 0 {
                    continue;
                }
                let [a, b, c] = cell;
                if b >= HEIGHT || b < 1 {
                    continue;
                }
                if matches!(e.get(cell).unwrap_or_else(|| t.block(a, b, c)), 0 | 5 | 62) {
                    self.values[j] = v;
                    self.todo.push(j as u16);
                }
            }
        }
    }
    pub fn amount(&mut self, t: Terrain, e: &Edits, cell: Cell, tick: u32) -> u8 {
        let [x, y, z] = cell;
        let direct = if y >= cover(t, e, x, z) { sky(tick) } else { 0 };
        if direct == 15 {
            return 15;
        }
        self.fill(t, e, key(x, z), y.div_euclid(16) * 16);
        direct.max(
            self.index(cell)
                .and_then(|i| self.values.get(i))
                .copied()
                .unwrap_or(0),
        )
    }
    pub fn shade(&mut self, t: Terrain, e: &Edits, k: Key, y: i32, tile: &Tile, v: &mut [Vertex]) {
        if v.is_empty() {
            return;
        }
        self.fill(t, e, k, y);
        let [a, b] = k.map(|x| x * 16);
        let mut tops = [0u8; 324];
        for z in -1..=16 {
            for x in -1..=16 {
                tops[((z + 1) * 18 + x + 1) as usize] = tile.col(x, z).crest() as u8;
            }
        }
        if !e.0.is_empty() {
            for u in -1..=1 {
                for w in -1..=1 {
                    for change in e.region([k[0] + u, k[1] + w]) {
                        let [x, _, z] = change.cell;
                        if (-1..=16).contains(&(x - a)) && (-1..=16).contains(&(z - b)) {
                            tops[((z - b + 1) * 18 + x - a + 1) as usize] = 255;
                        }
                    }
                }
            }
            for (i, h) in tops.iter_mut().enumerate() {
                if *h == 255 {
                    *h = cover(t, e, a + (i % 18) as i32 - 1, b + (i / 18) as i32 - 1) as u8;
                }
            }
        }
        for vert in v {
            let [x, y, z] = vert.xyz.map(|q| q as i32);
            let p = ((z + 1) * 18 + x + 1) as usize;
            let ceiling = tops[p].min(tops[p - 1]).min(tops[p - 18]).min(tops[p - 19]) as i32;
            let ambient = if y + 1 < ceiling { 6 } else { 16 };
            let mut lamp = 0;
            if !self.values.is_empty() {
                let j = self.index([x + a, y, z + b]).unwrap();
                for i in [j, j - 1, j - 32, j - 33] {
                    lamp = lamp.max(self.values[i]).max(self.values[i - 1024]);
                }
            }
            if ambient == 16 && lamp == 0 {
                continue;
            }
            let c = vert.color as u32;
            let gain = ambient.max(lamp as u32);
            let light = lamp as u32;
            vert.color = (((c & 31) * gain / 16 + light).min(31)
                | ((((c >> 5) & 63) * gain / 16 + light).min(63) << 5)
                | (((c >> 11) * gain / 16 + light / 4).min(31) << 11))
                as u16;
        }
    }
}
#[test]
fn roof_occlusion_and_seam_removal() {
    let t = Terrain::islands(7);
    let mut e = Edits::default();
    let mut light = Field::default();
    let target = [16, 90, 0];
    assert_eq!(light.amount(t, &e, target, 0), 15);
    assert_eq!(light.amount(t, &e, target, DAY / 2), 2);
    assert!(e.set(t, [16, 92, 0], 3));
    assert_eq!(light.amount(t, &e, target, 0), 0);
    assert!(e.set(t, [14, 90, 0], PEARL));
    assert_eq!(light.amount(t, &e, target, 0), 11);
    assert!(e.set(t, [15, 90, 0], 3));
    assert_eq!(light.amount(t, &e, target, 0), 7);
    assert!(e.set(t, [14, 90, 0], 0));
    assert_eq!(light.amount(t, &e, target, 0), 0);
    assert!(e.set(t, [16, 92, 0], 0));
    assert_eq!(light.amount(t, &e, target, 0), 15);
}
