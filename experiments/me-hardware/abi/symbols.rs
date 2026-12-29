//! Link diagnostic only. No PSP entry point, loader or firmware access.
#![no_std]
#![no_main]
#[no_mangle]
pub extern "C" fn example(n: u32) -> u32 {
    n.wrapping_add(1)
}
#[panic_handler]
fn abort(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop()
    }
}
