//! PPSSPP ONLY. One draw per matching slot. Store offsets, never mesh pointers.
use alloc::vec::Vec;
const MAX: usize = 384;
#[derive(Default)]
pub struct Spans {
    // At most six directions by six sections.
    part: Vec<(u16, u16)>,
    count: usize,
}
impl Spans {
    pub fn begin(&mut self) {
        self.part.clear();
        self.count = 0;
    }
    pub fn add(&mut self, start: usize, size: usize) {
        debug_assert!(size % 4 == 0 && start + size <= 65536);
        self.part.push((start as u16, (size / 4) as u16));
        self.count += size / 4;
    }
    pub fn parts(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.part.iter().map(|&(x, n)| (x as usize, n as usize * 4))
    }
}
#[derive(Default)]
struct Entry {
    spans: Spans,
    indices: Vec<u16>,
}
#[derive(Default)]
pub struct Table {
    pub scratch: Spans,
    table: Vec<Entry>,
    pending: Vec<usize>,
    left: usize,
}
impl Table {
    pub fn new(n: usize) -> Self {
        Self {
            scratch: Spans {
                part: Vec::with_capacity(36),
                count: 0,
            },
            table: (0..n)
                .map(|_| Entry {
                    spans: Spans {
                        part: Vec::with_capacity(36),
                        count: 0,
                    },
                    indices: Vec::with_capacity(6 * MAX),
                })
                .collect(),
            pending: Vec::with_capacity(n),
            left: 0,
        }
    }
    pub fn bytes(&self) -> usize {
        self.table.capacity() * (core::mem::size_of::<Entry>() + 36 * 4 + MAX * 12)
            + self.pending.capacity() * core::mem::size_of::<usize>()
            + self.scratch.part.capacity() * 4
    }
    pub fn begin(&mut self) {
        self.left = 768;
        debug_assert!(self.pending.is_empty());
    }
    // Exactly one lookup per physical slot per list, after the previous fence.
    // A miss uses the original spans. Its indices alone may be prepared later.
    pub fn lookup(&mut self, i: usize) -> Option<&[u16]> {
        let s = &self.scratch;
        if s.part.len() < 2 || s.count > MAX {
            return None;
        }
        let e = &mut self.table[i];
        if e.spans.part == s.part {
            return Some(&e.indices);
        }
        if s.count <= self.left {
            self.left -= s.count;
            e.spans.part.clone_from(&s.part);
            e.spans.count = s.count;
            self.pending.push(i);
        }
        None
    }
    pub fn prepare(&mut self, mut flush: impl FnMut(&[u16])) {
        for i in self.pending.drain(..) {
            let e = &mut self.table[i];
            e.indices.clear();
            for &(start, n) in &e.spans.part {
                for q in 0..n {
                    let a = start + 4 * q;
                    e.indices
                        .extend_from_slice(&[a, a + 1, a + 2, a + 2, a + 1, a + 3]);
                }
            }
            flush(&e.indices);
        }
    }
}
#[test]
fn same_length_different_offsets_are_misses() {
    let mut t = Table::new(2);
    for start in [4, 8, 65532] {
        t.begin();
        t.scratch.begin();
        t.scratch.add(0, 4);
        t.scratch.add(start, 4);
        assert!(t.lookup(0).is_none());
        t.prepare(|s| assert_eq!(s.len(), 12));
        t.begin();
        assert_eq!(
            &t.lookup(0).unwrap()[6..],
            &[0, 1, 2, 2, 1, 3].map(|i| start as u16 + i)
        );
        t.prepare(|_| panic!());
    }
}
