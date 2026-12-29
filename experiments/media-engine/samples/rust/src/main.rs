#![no_std]
#![no_main]
#![feature(asm_experimental_arch)]
extern crate alloc;
use alloc::{boxed::Box, format};
use farcraft::terrain::{Terrain, LIMIT};
use farcraft_me::{
    worker::{Command, Task, PIPELINE},
    Job, Queue,
};
use psp::sys::*;
#[path = "../../../psp-me-sys/ppsspp.rs"]
mod ppsspp;
type WireTask = Task;
#[cfg(feature = "stream")]
mod stream;
psp::module!("ME_Rust", 1, 0);
fn emit(s: &str) {
    unsafe {
        sceIoWrite(sceKernelStdout(), s.as_ptr().cast(), s.len());
    }
}
fn run() -> Option<()> {
    let me = unsafe { ppsspp::Me::boot() }?;
    emit("RUST ME core=1\n");
    let mut q = Queue::<_, _, 4>::new(me);
    let initial = Command::new(Terrain::islands(7), 0, 0);
    let mut cpu = Task::new(initial);
    let mut task = Box::new(Task::new(initial));
    let mut count = 0;
    for (x, z, seed) in [
        (0, 0, 7),
        (-16, -32, 73),
        (-224, 16, 7),
        (LIMIT - 64, -LIMIT, u32::MAX),
    ] {
        task.cmd = Command::new(Terrain::islands(seed), x, z);
        task.cmd.edit = x == -16;
        task.cmd.step = if seed == 73 { 16 } else { 8 };
        for stage in PIPELINE {
            task.cmd.stage = stage;
            cpu.cmd = task.cmd;
            let start = unsafe { sceKernelGetSystemTimeWide() } as u64;
            let id = q.submit(task, start + 3_000_000).ok()?;
            q.poll(start);
            cpu.execute().ok()?;
            loop {
                let now = unsafe { sceKernelGetSystemTimeWide() } as u64;
                if let Some(reply) = q.poll(now) {
                    reply.status.ok()?;
                    if reply.ticket != id || !reply.buffer.same(&cpu) {
                        return None;
                    }
                    task = reply.buffer;
                    count += 1;
                    break;
                }
                if now > start + 3_000_000 {
                    return None;
                }
                unsafe {
                    sceKernelDelayThread(100);
                }
            }
        }
        emit(&format!(
            "RUST x={x} z={z} stages=11 near={} far={} bytes={}\n",
            task.data.vertices_ref().len(),
            task.data.far_ref().len(),
            task.data.reserved()
        ));
    }
    #[cfg(feature = "stream")]
    stream::check(&mut q, &mut cpu)?;
    // Invalidate an in-flight generation and wait for ownership to return.
    q.submit(task, u64::MAX).ok()?;
    q.poll(0);
    q.change_world();
    let start = unsafe { sceKernelGetSystemTimeLow() };
    let stale = loop {
        if let Some(r) = q.poll(0) {
            break r;
        }
        if unsafe { sceKernelGetSystemTimeLow() }.wrapping_sub(start) > 3_000_000 {
            return None;
        }
        unsafe {
            sceKernelDelayThread(100);
        }
    };
    if stale.status != Err(farcraft_me::Error::Obsolete) {
        return None;
    }
    let mut fallback = q.into_cpu().ok()?;
    cpu.cmd = stale.buffer.cmd;
    cpu.execute().ok()?;
    fallback.submit(stale.buffer, 10).ok()?;
    fallback.poll(0);
    let reply = fallback.poll(1)?;
    reply.status.ok()?;
    if !reply.buffer.same(&cpu) || !fallback.stop() {
        return None;
    }
    emit("SC FALLBACK OK stale=1\n");
    emit(&format!("RUST ME OK jobs={count} mismatches=0 stopped=1\n"));
    Some(())
}
fn psp_main() {
    if run().is_none() {
        emit("ME FAIL\n");
    }
    unsafe {
        sceKernelExitGame();
    }
}
