#![no_std]
#![no_main]

extern crate alloc;
use alloc::{string::String, vec::Vec};
use core::{fmt::Write, ptr};
use psp::sys::*;

psp::module!("PVHello", 1, 0);

const RUN: &str = env!("PV_RUN");
const GIT: &str = env!("PV_GIT");
const BUILD: &str = env!("PV_BUILD");

#[repr(C)]
struct Vertex(u32, f32, f32, f32);

// Only the application thread issues GE commands, waiting for completion
// before reusing the list. The two color buffers occupy 2 * 512 * 272 * 4 B.
static mut LIST: psp::Align16<[u32; 4096]> = psp::Align16([0; 4096]);

fn emit(text: &str) {
    unsafe {
        sceIoWrite(sceKernelStdout(), text.as_ptr().cast(), text.len());
    }
}

unsafe fn finish() {
    sceGuFinish();
    sceGuSync(GuSyncMode::Finish, GuSyncBehavior::Wait);
}

unsafe fn init() {
    sceGuInit();
    sceGuStart(GuContextType::Direct, ptr::addr_of_mut!(LIST).cast());
    sceGuDrawBuffer(DisplayPixelFormat::Psm8888, ptr::null_mut(), 512);
    sceGuDispBuffer(480, 272, (512 * 272 * 4) as *mut _, 512);
    sceGuOffset(2048 - 240, 2048 - 136);
    sceGuViewport(2048, 2048, 480, 272);
    sceGuScissor(0, 0, 480, 272);
    sceGuEnable(GuState::ScissorTest);
    sceGuShadeModel(ShadingModel::Smooth);
    for m in [MatrixMode::Projection, MatrixMode::View, MatrixMode::Model] {
        sceGumMatrixMode(m);
        sceGumLoadIdentity();
    }
    finish();
    sceDisplayWaitVblankStart();
    sceGuDisplay(true);
}

unsafe fn draw(hud: &str) {
    sceGuStart(GuContextType::Direct, ptr::addr_of_mut!(LIST).cast());
    sceGuClearColor(0xff28170e);
    sceGuClear(ClearBuffer::COLOR_BUFFER_BIT);
    let vertices = [
        Vertex(0xff97f336, 0.48, 0.60, 0.1),
        Vertex(0xffffaa34, 0.10, -0.58, -0.2),
        Vertex(0xff5f71ff, 0.86, -0.58, 0.3),
    ];
    let v = sceGuGetMemory(size_of_val(&vertices) as i32);
    ptr::copy_nonoverlapping(vertices.as_ptr(), v.cast(), 3);
    sceGumDrawArray(
        GuPrimitive::Triangles,
        VertexType::COLOR_8888 | VertexType::VERTEX_32BITF | VertexType::TRANSFORM_3D,
        3,
        ptr::null(),
        v,
    );
    finish();
    sceGuDebugPrint(16, 24, 0xffffffff, hud.as_ptr());
    sceGuDebugFlush();
    sceDisplayWaitVblankStart();
    sceGuSwapBuffers();
}

fn benchmark() {
    let seconds: u32 = env!("PV_SECONDS").parse().unwrap();
    let mut times = Vec::<u32>::with_capacity(4096);
    let mut line = String::with_capacity(512);
    let (cpu, bus, battery, ac, charging, temp, free, largest) = unsafe {
        init();
        (
            scePowerGetCpuClockFrequencyInt(),
            scePowerGetBusClockFrequencyInt(),
            scePowerGetBatteryLifePercent(),
            scePowerIsPowerOnline(),
            scePowerIsBatteryCharging(),
            scePowerGetBatteryTemp(),
            sceKernelTotalFreeMemSize(),
            sceKernelMaxFreeMemSize(),
        )
    };
    let mut temperature = String::with_capacity(20);
    if temp < 0 {
        temperature.push_str("N/A");
    } else {
        write!(temperature, "{temp} C").unwrap();
    }
    writeln!(line, "PV {RUN} START {BUILD} {GIT}").unwrap();
    emit(&line);
    let start = unsafe { sceKernelGetSystemTimeWide() };
    let mut elapsed = 0;
    while elapsed < seconds * 1_000_000 && times.len() < 4096 {
        let frames = times.len();
        let fps = (frames as u32 * 1_000_000)
            .checked_div(elapsed)
            .unwrap_or(0);
        let last = times.last().copied().unwrap_or_default();
        line.clear();
        write!(line, "HELLO WORLD   /   FARCRAFT PSP   +   RUST\n\nBUILD  {BUILD}\nGIT    {GIT}\nRUN    {RUN}\n\nTIME   {} ms\nFRAME  {frames}\nFPS    {fps}\nLAST   {last} us\n\nFREE   {free} B\nMAX    {largest} B\nCPU    {cpu} MHz\nBUS    {bus} MHz\n\nPOWER  {battery}%  AC {ac}  CHG {charging}\nTEMP   {temperature}\0", elapsed / 1000).unwrap();
        unsafe {
            draw(&line);
        }
        let now = (unsafe { sceKernelGetSystemTimeWide() } - start) as u32;
        times.push(now - elapsed);
        elapsed = now;
    }
    unsafe {
        if env!("PV_LINK") == "0" && env!("PV_CAPTURE") == "1" {
            sceIoDevctl(
                c"emulator:".as_ptr().cast(),
                0x20,
                ptr::null_mut(),
                0,
                ptr::null_mut(),
                0,
            );
        }
        sceGuTerm();
    }
    for chunk in times.chunks(24) {
        line.clear();
        write!(line, "PV {RUN} US").unwrap();
        for t in chunk {
            write!(line, " {t}").unwrap();
        }
        line.push('\n');
        emit(&line);
    }
    line.clear();
    writeln!(
        line,
        "PV {RUN} END {} {elapsed} {free} {largest} {cpu} {bus} {battery} {ac} {charging} {temp}",
        times.len()
    )
    .unwrap();
    emit(&line);
}

fn psp_main() {
    benchmark(); // Drop all allocations before stopping this module.
    unsafe {
        if env!("PV_LINK") == "1" {
            sceKernelSelfStopUnloadModule(1, 0, ptr::null_mut());
        } else {
            sceKernelExitGame();
        }
    }
}
