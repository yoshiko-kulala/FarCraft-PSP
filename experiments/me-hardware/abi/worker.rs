//! Analysis-only pure function. NOT TESTED ON HARDWARE / DO NOT DEPLOY.
//! The entry is not a loader and does not perform any cache or transport I/O.
#![no_std]
#[repr(C, align(64))]
pub struct Frame {
    pub magic: u32,
    pub generation: u32,
    pub count: u32,
    pub increment: u32,
    pub reserved: [u32; 12],
    pub input: [u32; 16],
    pub output: [u32; 16],
}
const _: () = assert!(
    core::mem::size_of::<Frame>() == 192
        && core::mem::align_of::<Frame>() == 64
        && core::mem::offset_of!(Frame, input) == 64
        && core::mem::offset_of!(Frame, output) == 128
);
pub const MAGIC: u32 = 0x46434d45;

/// Local, exclusive frame only. An eventual receiver must validate the whole
/// address range and acquire ownership before creating a reference.
#[no_mangle]
pub extern "C" fn worker_step(f: &mut Frame, expected: u32) -> u32 {
    if f.magic != MAGIC || expected == 0 || f.generation != expected || f.count == 0 || f.count > 16
    {
        return 0;
    }
    for (i, (x, y)) in f.input.iter().zip(&mut f.output).enumerate() {
        if (i as u32) >= f.count {
            break;
        }
        *y = x.wrapping_add(f.increment);
    }
    f.count
}

#[cfg(feature = "probes")]
mod probes;
