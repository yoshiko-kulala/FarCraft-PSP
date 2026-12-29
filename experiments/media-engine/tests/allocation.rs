//! Keep the meter in its own single-test process.
use farcraft::terrain::Terrain;
use farcraft_me::{worker::*, Job};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};

struct Meter;
thread_local! {static COUNT:Cell<usize>=const{Cell::new(0)};}
#[global_allocator]
static ALLOCATOR: Meter = Meter;

// SAFETY: delegate the original layout and address unchanged to System.
unsafe impl GlobalAlloc for Meter {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        COUNT.with(|c| c.set(c.get() + 1));
        System.alloc(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        System.dealloc(p, l);
    }
}
#[test]
fn worker_has_no_host_allocations_after_setup() {
    let mut t = Task::new(Command::new(Terrain::islands(7), 0, 0));
    COUNT.with(|c| c.set(0));
    for x in [-224, -16, 0, 16, 50_000_000] {
        t.cmd.x = x;
        for stage in PIPELINE {
            t.cmd.stage = stage;
            t.execute().unwrap();
        }
    }
    assert_eq!(COUNT.with(Cell::get), 0);
}
