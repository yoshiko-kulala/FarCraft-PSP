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

#[cfg(feature = "game")]
#[test]
fn no_allocations_in_game_kernels() {
    use farcraft_me::game::*;
    for payload in [
        Payload::Far((0..16).map(|_| Far::default()).collect(), 16, 8),
        Payload::Columns(Box::default()),
        Payload::Fused(Box::new(Fused::new())),
    ] {
        let mut p = Box::new(Packet {
            terrain: Terrain::islands(7),
            key: [0; 2],
            revision: 1,
            data: payload,
        });
        assert_eq!((&*p as *const _ as usize) % 64, 0);
        COUNT.with(|c| c.set(0));
        for x in -12..12 {
            if let Payload::Fused(f) = &mut p.data {
                f.skylight = true;
            }
            p.key = [x, -x];
            if let Payload::Far(slabs, _, step) = &mut p.data {
                *step = if x < 0 { 8 } else { 16 };
                for (i, f) in slabs.iter_mut().enumerate() {
                    assert_eq!((f as *const _ as usize) % 64, 0);
                    f.key = [x, i as i32];
                }
            }
            p.execute().unwrap();
        }
        assert_eq!(COUNT.with(Cell::get), 0);
    }
}
