//! Conservative reachability, one node per vertical 16 m section.
//! Any opening connects to all other openings in the same node. Unloaded space is open.
use crate::{
    chunk::Section,
    stream::{Key, Stream},
};
use alloc::vec::Vec;

#[derive(Default)]
pub struct Visibility {
    key: Option<(Key, u32, i32, u32)>,
    visible: Vec<u8>,
    seen: Vec<u8>,
    queue: Vec<(usize, usize)>,
}
pub fn openings(s: &Section) -> u8 {
    let mut sides = 0;
    for d in 0..6 {
        let axis = d / 2;
        'side: for row in 0..16 {
            let mut clear = 0u16;
            let mut porous = 0u16;
            for u in 0..16 {
                let mut p = [0; 3];
                p[axis] = 15 * (d & 1);
                p[(axis + 1) % 3] = row;
                p[(axis + 2) % 3] = u;
                let m = s.get(p);
                clear |= ((m == 0) as u16) << u;
                porous |= (matches!(m, 5 | 7 | 11 | 17 | 47 | 48 | 61..=63) as u16) << u;
            }
            if clear | porous != 0 {
                sides |= 1 << d;
                break 'side;
            }
        }
    }
    sides
}
impl Visibility {
    pub fn sections(&self, s: &Stream, x: i32, z: i32) -> u8 {
        self.visible[s.index([s.center[0] + x / 16, s.center[1] + z / 16])]
    }
    fn visit(&mut self, s: &Stream, i: usize, y: usize, entry: u8) {
        self.visible[i] |= 1 << y;
        if self.seen[i] & (1 << y) == 0 && s.slots[i].mesh.open[y] & entry != 0 {
            self.seen[i] |= 1 << y;
            self.queue.push((i, y));
        }
    }
    pub fn update(&mut self, s: &Stream, altitude: f32) {
        let eye = libm::floorf(altitude / 16.) as i32;
        let key = (s.center, s.stats.generated, eye, s.stats.replaced);
        if self.key == Some(key) {
            return;
        }
        self.key = Some(key);
        self.visible.resize(s.slots.len(), 0);
        self.visible.fill(0);
        self.seen.resize(s.slots.len(), 0);
        self.seen.fill(0);

        for (i, slot) in s.slots.iter().enumerate() {
            let Some([x, z]) = slot.key else {
                continue;
            };
            self.visit(s, i, 5, 8);
            for (d, [a, b]) in [[x - 1, z], [x + 1, z], [x, z - 1], [x, z + 1]]
                .into_iter()
                .enumerate()
            {
                if !s.has([a, b]) {
                    for y in 0..6 {
                        self.visit(s, i, y, 1 << [0, 1, 4, 5][d]);
                    }
                }
            }
        }
        if (0..6).contains(&eye) && s.has(s.center) {
            let i = s.index(s.center);
            self.visible[i] |= 1 << eye;
            self.visit(s, i, eye as usize, 63);
        }
        while let Some((i, y)) = self.queue.pop() {
            let [x, z] = s.slots[i].key.unwrap();
            let flags = s.slots[i].mesh.open[y];
            for (d, k) in [
                [x - 1, z],
                [x + 1, z],
                [x, z],
                [x, z],
                [x, z - 1],
                [x, z + 1],
            ]
            .into_iter()
            .enumerate()
            {
                if flags & (1 << d) == 0 {
                    continue;
                }
                let h = match d {
                    2 => y.wrapping_sub(1),
                    3 => y + 1,
                    _ => y,
                };
                if h >= 6 || !s.has(k) {
                    continue;
                }
                self.visit(s, s.index(k), h, 1 << (d ^ 1));
            }
        }
    }
}
#[test]
fn sealed_cave_and_reopened_route() {
    use crate::terrain::Terrain;
    let mut s = Stream::new(Terrain::islands(7), 2, 8 << 20);
    let mut v = Visibility::default();
    let mut section = Section::default();
    section.fill(|_, _, _| 3);
    assert_eq!(openings(&section), 0);
    section.set(0, 3, 5, 62);
    assert_eq!(openings(&section), 1);
    for z in -2..=2 {
        for x in -2..=2 {
            let i = s.index([x, z]);
            s.slots[i].key = Some([x, z]);
            s.slots[i].mesh.open = [0; 6];
        }
    }
    let center = s.index([0, 0]);
    s.slots[center].mesh.open[1] = 63;
    v.update(&s, 80.);
    assert_eq!(v.sections(&s, 0, 0) & 2, 0);
    v.update(&s, 24.);
    assert_ne!(v.sections(&s, 0, 0) & 2, 0);
    for y in 2..6 {
        s.slots[center].mesh.open[y] = 12;
    }
    s.stats.generated += 1;
    v.update(&s, 80.);
    assert_ne!(v.sections(&s, 0, 0) & 2, 0);
}
