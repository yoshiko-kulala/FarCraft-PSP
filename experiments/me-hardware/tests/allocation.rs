//! Count allocator calls only inside dispatch on the current PC test thread.
//! No part of this executable is in the cross-build dependency graph.
use farcraft_hw::{Scratch, Task, Token, Wire};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};
thread_local! {static COUNT:Cell<Option<usize>>=const {Cell::new(None)};}
fn event() {
    let _ = COUNT.try_with(|c| {
        if let Some(n) = c.get() {
            c.set(Some(n + 1))
        }
    });
}
struct Recorder;
// SAFETY: all layout and pointer arguments are forwarded to the system allocator.
// The counter uses constant TLS initialization and no allocation.
unsafe impl GlobalAlloc for Recorder {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        event();
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        event();
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        event();
        unsafe { System.realloc(p, l, n) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        event();
        unsafe { System.alloc_zeroed(l) }
    }
}
#[global_allocator]
static RECORDER: Recorder = Recorder;
#[test]
fn private_scratch_is_reused() {
    let mut scratch = Scratch::default();
    let mut w = Wire::empty();
    for id in 1u32..=1024 {
        let key = [id as i32 - 666, -45];
        let seed = id % 37;
        let task = match id % 8 {
            0 => Task::Integer(id),
            1 => Task::Array([id; 64]),
            i @ 2..=3 => Task::Far {
                seed,
                key,
                step: if i == 2 { 8 } else { 16 },
            },
            _ => Task::Near {
                seed,
                key,
                edited: id % 2 == 0,
            },
        };
        let t = Token {
            epoch: 1,
            id,
            world: 1,
            edit: id,
        };
        COUNT.set(Some(0));
        w.prepare(t, task).unwrap();
        scratch.compute(&mut w).unwrap();
        let len = w.read(t, w.fingerprint()).unwrap().len();
        let count = COUNT.replace(None).unwrap();
        assert!(len > 0);
        assert_eq!(count, 0, "dispatch {id}");
    }
}
