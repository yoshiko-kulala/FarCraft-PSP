use core::{ffi::c_void, ptr};
use farcraft::camera::{self, Mat};
use psp::sys::*;

// All lists are written through the uncached GU alias. Wait before reuse.
static mut LIST: psp::Align16<[u32; 32768]> = psp::Align16([0; 32768]);
static mut CALL: psp::Align16<[u32; 8192]> = psp::Align16([0; 8192]);
// Written only by the rendering thread. Counts exclude preload and readback.
static mut COUNTERS: [u32; 3] = [0; 3];
static mut TRANSLATIONS: u32 = 0;
static mut FORMATS: [u32; 2] = [0; 2];
pub unsafe fn format_counts() -> [u32; 2] {
    FORMATS
}
pub unsafe fn translations() -> u32 {
    TRANSLATIONS
}
pub unsafe fn counters() -> [u32; 3] {
    COUNTERS
}
pub unsafe fn reset_counts() {
    COUNTERS = [0; 3];
    if crate::RENDER == "formats" {
        FORMATS = [0; 2];
    }
    if crate::RENDER == "offsets" {
        TRANSLATIONS = 0;
    }
}
pub unsafe fn counted_texture() {
    COUNTERS[1] += 1;
}
pub unsafe fn start() {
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
/// One contiguous run of indexed draws, scoped to a single pass. A zero
/// type leaves the GE format intact. Addresses still advance on every draw.
pub struct TerrainFormat {
    kind: VertexType,
    draws: u32,
}
impl TerrainFormat {
    pub fn new(kind: VertexType) -> Self {
        Self { kind, draws: 0 }
    }
    #[inline(always)]
    pub fn next(&mut self) -> VertexType {
        if crate::RENDER == "formats" {
            self.draws += 1;
            if self.draws > 1 {
                return VertexType::empty();
            }
        }
        self.kind
    }
    #[inline(always)]
    pub unsafe fn finish(self) {
        if crate::RENDER == "formats" && self.draws != 0 {
            FORMATS[0] += 1;
            FORMATS[1] += self.draws - 1;
        }
    }
}
/// A single uninterrupted run of model matrices at one scale. Begin a
/// new run on each pass, including after camera-space clip repair.
pub struct TerrainModels {
    scale: f32,
    loaded: bool,
}
impl TerrainModels {
    pub fn new(scale: f32) -> Self {
        Self {
            scale,
            loaded: false,
        }
    }
    #[inline(always)]
    pub unsafe fn set(&mut self, shift: [f32; 3]) {
        if crate::RENDER == "offsets" && self.loaded {
            // The GE's 3x4 world matrix stores translation in words 9..12.
            sceGuSendCommandi(GeCommand::WorldMatrixNumber, 9);
            for v in shift {
                sceGuSendCommandf(GeCommand::WorldMatrixData, v);
            }
            TRANSLATIONS += 1;
            COUNTERS[0] += 1;
        } else {
            matrix(MatrixMode::Model, camera::model(self.scale, shift));
            self.loaded = true;
        }
    }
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
// PPSSPP diagnostics only. Each generation owns its embedded GU vertices.
static mut BANK: psp::Align16<[[u32; 32768]; 2]> = psp::Align16([[0; 32768]; 2]);
static mut WRITER: Option<usize> = None;
pub unsafe fn recording(id: usize) {
    debug_assert!(id < 2);
    WRITER = Some(id);
}
pub unsafe fn issue(id: usize) {
    start();
    sceGuCallList(ptr::addr_of!(BANK.0[id]).cast());
}
pub unsafe fn begin(sky: u32, view: Mat) {
    if let Some(id) = WRITER.filter(|_| crate::replay::FIXED || crate::replay::COPIED) {
        WRITER = None;
        sceGuStart(GuContextType::Call, ptr::addr_of_mut!(BANK.0[id]).cast());
        // Clear values belong to each GU context. This renderer uses reversed depth.
        sceGuClearDepth(0);
    } else {
        start();
    }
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
    if !matches!(crate::RENDER, "atlas" | "balanced") {
        counted_texture();
        sceGuTexImage(MipmapLevel::None, 32, 32, 32, pixels);
    }
    sceGuTexFunc(TextureEffect::Modulate, TextureColorComponent::Rgb);
    sceGuTexFilter(TextureFilter::Nearest, TextureFilter::Nearest);
    if !matches!(crate::RENDER, "atlas" | "balanced") {
        sceGuTexScale(1., 1.);
        sceGuTexFlush();
    }
}
