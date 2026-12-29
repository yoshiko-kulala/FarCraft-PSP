//! PPSSPP ONLY. The emulated ring holds a pointer, the inner payload does not.
#![no_std]
#![no_main]
#![feature(asm_experimental_arch)]
extern crate alloc;
use alloc::{boxed::Box, format};
use farcraft_hw::{Scratch, Task, Token, Wire};
use farcraft_me::{Backend, Job, Ticket};
use psp::sys::*;

#[path = "../../../media-engine/psp-me-sys/ppsspp.rs"]
mod ppsspp;
use ppsspp::Me as PpssppMeBackend;
psp::module!("PPSSPP_ONLY_HW", 1, 0);
#[repr(transparent)]
struct WireTask(Wire);
// Pre-provisioned before boot. No handle is present in the descriptor.
// The emulated ME alone uses this scratch from boot to confirmed stop.
static mut PRIVATE: *mut Scratch = core::ptr::null_mut();
impl Job for WireTask {
    fn execute(&mut self) -> Result<(), farcraft_me::Error> {
        // SAFETY: only me_entry calls this method. Its serial ring cannot
        // reenter and the SC does not use this pointer while booted.
        let local = unsafe { PRIVATE.as_mut() }.ok_or(farcraft_me::Error::Invalid)?;
        local
            .compute(&mut self.0)
            .map_err(|_| farcraft_me::Error::Invalid)
    }
}

fn emit(s: &str) {
    unsafe {
        sceIoWrite(sceKernelStdout(), s.as_ptr().cast(), s.len());
    }
}
static BLANK: Wire = Wire::empty();
fn buffer() -> Box<WireTask> {
    let mut buf = Box::<WireTask>::new_uninit();
    // Fully initialized integer-only image. Avoid a 66 KB stack temporary.
    unsafe {
        buf.as_mut_ptr()
            .cast::<Wire>()
            .copy_from_nonoverlapping(&BLANK, 1);
        buf.assume_init()
    }
}
fn run() -> Option<()> {
    let mut sc = buffer();
    let mut me = buffer();
    let mut cpu = Scratch::default();
    // On any early return the allocation stays pinned for this guest's lifetime.
    unsafe {
        PRIVATE = Box::into_raw(Box::<Scratch>::default());
    }
    let mut bus = unsafe { PpssppMeBackend::boot() }?;
    emit("PPSSPP ONLY HW WIRE core=1\n");
    for id in 1u32..=320 {
        let tok = Token {
            epoch: 1,
            id,
            world: 1 + id / 128,
            edit: id / 8,
        };
        let task = match id % 4 {
            _ if id > 256 => Task::Near {
                seed: 7 + (id % 7),
                key: [id as i32 - 287, 1 - id as i32 / 8],
                edited: id % 2 == 0,
            },
            0 => Task::Integer(id),
            1 => Task::Array(core::array::from_fn(|i| id.rotate_left(i as u32))),
            step => Task::Far {
                seed: id.wrapping_mul(321431),
                key: [id as i32 - 137, 10 - id as i32],
                step: if step == 2 { 8 } else { 16 },
            },
        };
        sc.0.prepare(tok, task).ok()?;
        me.0.prepare(tok, task).ok()?;
        let ticket = Ticket {
            generation: tok.epoch,
            id,
        };
        bus.start(ticket, me).ok()?;
        cpu.compute(&mut sc.0).ok()?;
        let start = unsafe { sceKernelGetSystemTimeLow() };
        let reply = loop {
            if let Some(r) = bus.poll() {
                break r;
            }
            if unsafe { sceKernelGetSystemTimeLow() }.wrapping_sub(start) > 2_000_000 {
                return None;
            }
            unsafe {
                sceKernelDelayThread(50);
            }
        };
        reply.status.ok()?;
        me = reply.buffer;
        let expected = sc.0.fingerprint();
        if reply.ticket != ticket
            || sc.0.read(tok, expected).ok()? != me.0.read(tok, expected).ok()?
        {
            return None;
        }
    }
    if !bus.stop() {
        return None;
    }
    // SAFETY: PPSSPP acknowledged the drained ring and held its virtual core.
    unsafe {
        drop(Box::from_raw(PRIVATE));
        PRIVATE = core::ptr::null_mut();
    }
    emit(&format!(
        "HW WIRE OK matched=320 near=64 stopped=1 stack={}\n",
        unsafe { ppsspp::stack_high_water() }
    ));
    Some(())
}
fn psp_main() {
    if run().is_none() {
        emit("HW WIRE FAIL\n");
        // Keep any outstanding code/data until the emulator process is discarded.
        loop {
            unsafe {
                sceKernelDelayThread(100000);
            }
        }
    }
    unsafe {
        sceKernelExitGame();
    }
}
