//! Exclusive to the PPSSPP experiment. This transport assumes emulated coherent RAM.
//! No device build, no Sony image and no kernel-mode loader.
use super::WireTask as Task;
use alloc::boxed::Box;
use core::{
    arch::asm,
    ptr::{addr_of_mut, null_mut, read_volatile, write_volatile},
};
use farcraft_me::{Backend, Error, Job, Reply, Ticket};
use psp::sys::*;

const BOOT: usize = 0xbfc00040;
const RESET: *mut u32 = 0xbc10004c as *mut u32;
const MAIL: *mut u32 = 0xbfc00100 as *mut u32;
const CORE: usize = 3;
const REQUEST: usize = 4;
const DONE: usize = 5;
const PTR: usize = 6;
const STATUS: usize = 7;
const STOP: u32 = u32::MAX;
const STUB: &[u8] = include_bytes!(env!("ME_STUB"));
const _: () = assert!(STUB.len() <= 0xc0 && STUB.len() % 4 == 0);
#[repr(align(64))]
struct Stack([u8; 65536]);
static mut STACK: Stack = Stack([0; 65536]);
unsafe fn get(n: usize) -> u32 {
    read_volatile(MAIL.wrapping_add(n))
}
unsafe fn set(n: usize, v: u32) {
    write_volatile(MAIL.wrapping_add(n), v)
}
unsafe fn sync() {
    asm!("sync", options(nostack))
}
unsafe fn wait(n: usize, want: u32) -> bool {
    let start = sceKernelGetSystemTimeLow();
    while get(n) != want {
        if sceKernelGetSystemTimeLow().wrapping_sub(start) > 2_000_000 {
            return false;
        }
        sceKernelDelayThread(50);
    }
    sync();
    true
}

#[no_mangle]
unsafe extern "C" fn me_entry(core: u32) -> ! {
    set(CORE, core);
    let mut last = 0;
    loop {
        let id = get(REQUEST);
        if id == last {
            continue;
        }
        sync();
        if id == STOP {
            set(DONE, id);
            asm!(".word 0x70000000", options(nostack));
            loop {
                core::hint::spin_loop()
            }
        }
        // The SC no longer has a live reference and cannot reclaim until DONE.
        let p = get(PTR) as *mut Task;
        let code = match (*p).execute() {
            Ok(()) => 1,
            Err(Error::Overflow) => 2,
            Err(Error::Invalid) => 3,
            _ => 4,
        };
        set(STATUS, code);
        last = id;
        sync();
        set(DONE, id);
    }
}

pub struct Me {
    outstanding: Option<(Ticket, *mut Task)>,
    stopped: bool,
}
impl Me {
    /// Only call once from the SC, under Headless --me-core with a fresh empty NAND.
    pub unsafe fn boot() -> Option<Self> {
        let mut emu = 0u32;
        if sceIoDevctl(
            c"emulator:".as_ptr().cast(),
            3,
            null_mut(),
            0,
            addr_of_mut!(emu).cast(),
            4,
        ) < 0
            || emu != 1
            || read_volatile(RESET) != 4
        {
            return None;
        }
        for (i, word) in STUB.chunks_exact(4).enumerate() {
            write_volatile(
                (BOOT + i * 4) as *mut u32,
                u32::from_le_bytes(word.try_into().unwrap()),
            );
        }
        for i in 0..8 {
            set(i, 0)
        }
        core::ptr::write_bytes(addr_of_mut!(STACK.0).cast::<u8>(), 0x5a, 65536);
        set(0, addr_of_mut!(STACK.0) as u32 + 65536 - 32);
        set(1, me_entry as *const () as u32);
        sceKernelDcacheWritebackInvalidateAll();
        sync();
        write_volatile(RESET, 0);
        wait(CORE, 1).then_some(Self {
            outstanding: None,
            stopped: false,
        })
    }
}
impl Backend<Box<Task>> for Me {
    fn start(&mut self, ticket: Ticket, buffer: Box<Task>) -> Result<(), Box<Task>> {
        if self.stopped || self.outstanding.is_some() || ticket.id == STOP {
            return Err(buffer);
        }
        let ptr = Box::into_raw(buffer);
        self.outstanding = Some((ticket, ptr));
        unsafe {
            set(PTR, ptr as u32);
            set(STATUS, 0);
            sync();
            set(REQUEST, ticket.id);
        }
        Ok(())
    }
    fn poll(&mut self) -> Option<Reply<Box<Task>>> {
        let (ticket, ptr) = self.outstanding?;
        unsafe {
            if get(DONE) != ticket.id {
                return None;
            }
            sync();
            self.outstanding = None;
            let status = match get(STATUS) {
                1 => Ok(()),
                2 => Err(Error::Overflow),
                3 => Err(Error::Invalid),
                _ => Err(Error::Fault),
            };
            Some(Reply {
                ticket,
                buffer: Box::from_raw(ptr),
                status,
            })
        }
    }
    fn stop(&mut self) -> bool {
        if self.stopped {
            return true;
        }
        if self.outstanding.is_some() {
            return false;
        }
        unsafe {
            set(REQUEST, STOP);
            if !wait(DONE, STOP) {
                return false;
            }
            write_volatile(RESET, 4);
            self.stopped = read_volatile(RESET) == 4;
        }
        self.stopped
    }
}

/// Sample only after confirmed STOP and reset hold.
#[allow(dead_code)]
pub unsafe fn stack_high_water() -> usize {
    let p = addr_of_mut!(STACK.0).cast::<u8>();
    65536
        - (0..65536)
            .take_while(|&i| p.add(i).read_volatile() == 0x5a)
            .count()
}
