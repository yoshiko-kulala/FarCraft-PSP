//! Mutually callable test functions. Never link these into a candidate PRX.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Triple {
    pub x: u32,
    pub y: u32,
    pub z: u32,
}
extern "C" {
    fn c_six(a: u32, b: u32, c: u32, d: u32, e: u32, f: u32) -> u32;
    fn c_mixed(a: f32, b: u32, c: f32) -> f32;
    fn c_struct(a: Triple, b: u32) -> Triple;
    static c_bias: u32;
}
#[no_mangle]
pub extern "C" fn rust_six(a: u32, b: u32, c: u32, d: u32, e: u32, f: u32) -> u32 {
    a ^ b ^ c ^ d ^ e ^ f
}
#[no_mangle]
pub extern "C" fn rust_mixed(a: f32, b: u32, c: f32) -> f32 {
    a + (b as f32) * c
}
#[no_mangle]
pub extern "C" fn rust_struct(a: Triple, b: u32) -> Triple {
    Triple {
        x: a.x ^ b,
        y: a.y,
        z: a.z,
    }
}
#[no_mangle]
pub extern "C" fn rust_calls_c(n: u32) -> u32 {
    // SAFETY: resolved by the caller's matching C object in the host test.
    unsafe {
        let a = c_six(n, 2, 3, 4, 5, 6);
        let b = c_mixed(2., 3, 4.);
        let z = c_struct(Triple { x: n, y: 2, z: 3 }, 7);
        a ^ b.to_bits() ^ z.x ^ core::ptr::read_volatile(&raw const c_bias)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    extern "C" {
        fn c_calls_rust(n: u32) -> u32;
        fn c_frame_test() -> u32;
    }
    #[test]
    fn layout_native() {
        // SAFETY: C owns its correctly aligned, exclusively borrowed frame.
        assert_eq!(unsafe { c_frame_test() }, 1);
    }
    #[test]
    fn both_directions_native() {
        for n in [0, 42, u32::MAX, 0x80000001] {
            let expect = rust_six(n, 2, 3, 4, 5, 6) ^ 14f32.to_bits() ^ (n ^ 7) ^ 9;
            assert_eq!(rust_calls_c(n), expect);
            // SAFETY: the host-only C fixture uses uint32_t on both sides.
            assert_eq!(unsafe { c_calls_rust(n) }, expect);
        }
    }
}
