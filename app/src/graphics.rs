use core::{ffi::c_void, ptr};
use farcraft::camera::{self, Mat};
use psp::sys::*;

// All lists are written through the uncached GU alias. Wait before reuse.
const LIST_WORDS: usize = if cfg!(feature = "lab") { 131072 } else { 32768 };
static mut LIST: psp::Align16<[u32; LIST_WORDS]> = psp::Align16([0; LIST_WORDS]);
#[cfg(feature = "lab")]
static mut SECOND: psp::Align16<[u32; LIST_WORDS]> = psp::Align16([0; LIST_WORDS]);
#[cfg(feature = "lab")]
static mut ODD: bool = false;
#[cfg(feature = "lab")]
static mut LAST_VERTEX: i32 = 0;
#[cfg(feature = "lab")]
static mut TYPES: u32 = 0;
#[cfg(feature = "lab")]
static mut REUSE_TYPE: bool = false;
#[cfg(feature = "lab")]
pub unsafe fn layout(reuse: bool) {
    LAST_VERTEX = 0;
    TYPES = 0;
    REUSE_TYPE = reuse;
}
#[cfg(feature = "lab")]
pub unsafe fn types() -> u32 {
    TYPES
}
#[cfg(feature = "lab")]
static mut DRAW: [u32; 4] = [0; 4];
#[cfg(feature = "lab")]
pub unsafe fn draws() -> [u32; 4] {
    DRAW
}
#[cfg(feature = "lab")]
pub unsafe fn reset_frame() {
    DRAW = [0; 4];
    reset_counts();
}
#[inline(always)]
pub unsafe fn draw(
    mode: GuPrimitive,
    format: VertexType,
    n: i32,
    idx: *const c_void,
    v: *const c_void,
) {
    #[cfg(feature = "lab")]
    {
        DRAW[0] += 1;
        DRAW[1] += n as u32;
        DRAW[2] += match mode {
            GuPrimitive::Triangles => n / 3,
            GuPrimitive::TriangleStrip | GuPrimitive::TriangleFan => (n - 2).max(0),
            GuPrimitive::Sprites => n,
            _ => 0,
        } as u32;
        DRAW[3] += (!idx.is_null()) as u32;
    }
    #[cfg(feature = "lab")]
    let format = if REUSE_TYPE && format.bits() == LAST_VERTEX {
        VertexType::empty()
    } else {
        TYPES += 1;
        LAST_VERTEX = format.bits();
        format
    };
    sceGuDrawArray(mode, format, n, idx, v);
}
static mut CALL: psp::Align16<[u32; 8192]> = psp::Align16([0; 8192]);
// Written only by the rendering thread. Counts exclude preload and readback.
static mut COUNTERS: [u32; 3] = [0; 3];
pub unsafe fn counters() -> [u32; 3] {
    COUNTERS
}
pub unsafe fn reset_counts() {
    COUNTERS = [0; 3];
}
pub unsafe fn counted_texture() {
    COUNTERS[1] += 1;
}
pub unsafe fn start() {
    // Alternate lists only after the preceding GE finish fence. Vertex
    // storage remains read-only from submission through that same fence.
    #[cfg(feature = "lab")]
    {
        ODD = !ODD;
        if ODD {
            return sceGuStart(GuContextType::Direct, ptr::addr_of_mut!(SECOND).cast());
        }
    }
    sceGuStart(GuContextType::Direct, ptr::addr_of_mut!(LIST).cast())
}
pub unsafe fn record() {
    sceGuStart(GuContextType::Call, ptr::addr_of_mut!(CALL).cast())
}
pub unsafe fn replay() {
    sceGuCallList(ptr::addr_of!(CALL).cast())
}
pub unsafe fn wait() {
    sceGuSync(GuSyncMode::Finish, GuSyncBehavior::Wait);
}
pub unsafe fn matrix(kind: MatrixMode, m: Mat) {
    COUNTERS[0] += 1;
    let [x, y, z, w] = m.map(|[x, y, z, w]| ScePspFVector4 { x, y, z, w });
    sceGuSetMatrix(kind, &ScePspFMatrix4 { x, y, z, w });
}
pub unsafe fn init(rgb565: bool) -> usize {
    let frame = 512 * 272 * if rgb565 { 2 } else { 4 };
    sceGuInit();
    start();
    sceGuDrawBuffer(
        if rgb565 {
            DisplayPixelFormat::Psm5650
        } else {
            DisplayPixelFormat::Psm8888
        },
        ptr::null_mut(),
        512,
    );
    sceGuDispBuffer(480, 272, frame as *mut _, 512);
    sceGuDepthBuffer((2 * frame) as *mut _, 512);
    sceGuOffset(1808, 1912);
    sceGuViewport(2048, 2048, 480, 272);
    sceGuScissor(0, 0, 480, 272);
    sceGuDepthRange(65535, 0);
    sceGuDepthFunc(DepthFunc::GreaterOrEqual);
    sceGuClearDepth(0);
    for s in [
        GuState::ScissorTest,
        GuState::DepthTest,
        GuState::ClipPlanes,
    ] {
        sceGuEnable(s);
    }
    sceGuShadeModel(ShadingModel::Smooth);
    matrix(MatrixMode::Projection, camera::perspective(0.25, 720.));
    sceGuFinish();
    wait();
    sceDisplayWaitVblankStart();
    sceGuDisplay(true);
    2 * frame + 512 * 272 * 2
}
pub unsafe fn begin(sky: u32, view: Mat) {
    start();
    sceGuClearColor(sky);
    sceGuClear(ClearBuffer::COLOR_BUFFER_BIT | ClearBuffer::DEPTH_BUFFER_BIT);
    matrix(MatrixMode::View, view);
}
pub unsafe fn writeback<T>(v: &[T]) {
    if !v.is_empty() {
        COUNTERS[2] = COUNTERS[2].wrapping_add(size_of_val(v) as u32);
        sceKernelDcacheWritebackRange(v.as_ptr().cast(), size_of_val(v) as u32);
    }
}
pub unsafe fn texture(
    format: TexturePixelFormat,
    swizzled: bool,
    pixels: *const c_void,
    pal: *const c_void,
) {
    sceGuEnable(GuState::Texture2D);
    sceGuTexMode(format, 0, 0, swizzled as i32);
    if !pal.is_null() {
        sceGuClutMode(ClutPixelFormat::Psm8888, 0, 15, 0);
        sceGuClutLoad(2, pal);
    }
    if !cfg!(feature = "lab") && !matches!(crate::RENDER, "atlas" | "balanced") {
        counted_texture();
        sceGuTexImage(MipmapLevel::None, 32, 32, 32, pixels);
    }
    sceGuTexFunc(TextureEffect::Modulate, TextureColorComponent::Rgb);
    sceGuTexFilter(TextureFilter::Nearest, TextureFilter::Nearest);
    if !cfg!(feature = "lab") && !matches!(crate::RENDER, "atlas" | "balanced") {
        sceGuTexScale(1., 1.);
        sceGuTexFlush();
    }
}
