//! Fenced vertex copies for a single submitting thread and one outstanding draw.
//! CPU terrain can reuse any of its own allocations immediately after upload.
use alloc::vec::Vec;

pub struct Pages<T> {
    live: Vec<Vec<T>>,
    retired: Vec<Vec<T>>,
    spare: Vec<Vec<T>>,
    bytes: usize,
    peak: usize,
}
impl<T: Copy> Pages<T> {
    pub fn new(count: usize) -> Self {
        Self {
            live: (0..count).map(|_| Vec::new()).collect(),
            retired: Vec::new(),
            spare: Vec::new(),
            bytes: 0,
            peak: 0,
        }
    }
    pub fn get(&self, index: usize) -> &[T] {
        &self.live[index]
    }
    /// A recorded list can still reference the old page, even after eviction.
    /// The new page is the only range that needs a cache writeback.
    pub fn upload(&mut self, index: usize, data: &[T]) -> &[T] {
        let mut next = self.spare.pop().unwrap_or_default();
        self.bytes -= next.capacity() * size_of::<T>();
        next.clear();
        next.reserve_exact(data.len());
        next.extend_from_slice(data);
        self.bytes += next.capacity() * size_of::<T>();
        self.peak = self.peak.max(self.bytes);
        let old = core::mem::replace(&mut self.live[index], next);
        if old.capacity() != 0 {
            self.retired.push(old);
        }
        self.get(index)
    }
    /// Caller has waited for completion of the previously submitted list.
    /// Recycle a small number of pages; a long teleport must not grow the pool.
    pub fn complete(&mut self) {
        for page in self.retired.drain(..) {
            if self.spare.len() < 2 {
                self.spare.push(page);
            } else {
                self.bytes -= page.capacity() * size_of::<T>();
            }
        }
    }
    pub fn peak_bytes(&self) -> usize {
        self.peak
    }
}

#[test]
fn old_pages_survive_edits_and_only_return_after_completion() {
    let mut p = Pages::new(2);
    let mut cpu = [1u32; 4];
    let first = p.upload(0, &cpu).as_ptr();
    let static_page = p.upload(1, &[5; 4]).as_ptr();
    cpu.fill(2);
    assert_ne!(p.upload(0, &cpu).as_ptr(), first);
    p.upload(0, &[3; 4]);
    assert_eq!(p.retired[0].as_ptr(), first);
    assert_eq!(p.retired[0], [1; 4]);
    assert_eq!(p.retired[1], [2; 4]);
    assert_eq!(p.get(0), [3; 4]);
    assert_eq!(p.get(1).as_ptr(), static_page);
    p.complete();
    p.upload(0, &[]);
    assert!(p.get(0).is_empty());
    assert_eq!(p.upload(0, &[4; 4]).as_ptr(), first);
    p.complete();
    let peak = p.peak_bytes();
    for n in 0..1000 {
        p.upload(0, &[n; 4]);
        p.complete();
    }
    assert_eq!(p.peak_bytes(), peak);
    assert_eq!(p.get(1).as_ptr(), static_page);
}
