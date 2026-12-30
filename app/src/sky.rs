//! Sky and untextured screen primitives. Ordered before the depth-tested landscape.
use core::ptr;
use psp::sys::*;
#[repr(C)]
#[derive(Clone, Copy)]
struct Point {
    color: u32,
    x: i16,
    y: i16,
    z: i16,
    pad: i16,
}
fn point(x: i32, y: i32, color: u32) -> Point {
    Point {
        color,
        x: x as i16,
        y: y as i16,
        z: 0,
        pad: 0,
    }
}
unsafe fn draw(points: &[Point], mode: GuPrimitive) {
    let ptr = sceGuGetMemory(size_of_val(points) as i32);
    ptr::copy_nonoverlapping(points.as_ptr(), ptr.cast(), points.len());
    sceGuDrawArray(
        mode,
        VertexType::COLOR_8888 | VertexType::VERTEX_16BIT | VertexType::TRANSFORM_2D,
        points.len() as i32,
        ptr::null(),
        ptr,
    );
}
// Each sprite is two points. The active display list owns the entire
// item, so the GE cannot read a stack buffer or a reused scratch area.
pub unsafe fn icon(x: i32, y: i32, patches: &[farcraft::icons::Patch]) {
    debug_assert!(x >= 0 && y >= 0 && x + 16 <= 480 && y + 16 <= 272);
    let count = 2 * patches.len();
    let points = sceGuGetMemory((count * size_of::<Point>()) as i32).cast::<Point>();
    for (i, p) in patches.iter().enumerate() {
        points
            .add(2 * i)
            .write(point(x + p.left as i32, y + p.top as i32, p.abgr));
        points
            .add(2 * i + 1)
            .write(point(x + p.right as i32, y + p.bottom as i32, p.abgr));
    }
    sceGuDrawArray(
        GuPrimitive::Sprites,
        VertexType::COLOR_8888 | VertexType::VERTEX_16BIT | VertexType::TRANSFORM_2D,
        count as i32,
        ptr::null(),
        points.cast(),
    );
}
pub unsafe fn rect(x: i32, y: i32, w: i32, h: i32, c: u32) {
    let (l, t, r, b) = (x.max(0), y.max(0), (x + w).min(480), (y + h).min(272));
    if l < r && t < b {
        draw(&[point(l, t, c), point(r, b, c)], GuPrimitive::Sprites);
    }
}
unsafe fn gradient(t: i32, b: i32, c0: u32, c1: u32) {
    if b > t {
        draw(
            &[
                point(0, t, c0),
                point(480, t, c0),
                point(0, b, c1),
                point(480, b, c1),
            ],
            GuPrimitive::TriangleStrip,
        );
    }
}
pub unsafe fn sky(yaw: f32, pitch: f32, haze: u32) {
    cycle(yaw, pitch, haze, 0);
}
pub(crate) unsafe fn alpha_blend() {
    sceGuEnable(GuState::Blend);
    sceGuBlendFunc(
        BlendOp::Add,
        BlendFactor::SrcAlpha,
        BlendFactor::OneMinusSrcAlpha,
        0,
        0,
    );
}
/// The caller has finished all 3D work and disabled depth writes.
/// Draw before the HUD so that the oxygen gauge keeps its normal colour.
pub unsafe fn immersion([top, bottom]: [u32; 2]) {
    alpha_blend();
    gradient(0, 272, top, bottom);
    sceGuDisable(GuState::Blend);
}
pub unsafe fn dusk(level: u8) {
    sceGuDisable(GuState::DepthTest);
    sceGuDepthMask(1);
    alpha_blend();
    rect(0, 0, 480, 272, 0x0030170c | ((level as u32 * 12) << 24));
    sceGuDisable(GuState::Blend);
    sceGuDepthMask(0);
    sceGuEnable(GuState::DepthTest);
}
pub unsafe fn cycle(yaw: f32, pitch: f32, haze: u32, time: u32) {
    let phase = ((time % farcraft::light::DAY) / 300) as f32 * (core::f32::consts::TAU / 120.);
    let moon = farcraft::light::sky(time) < 7;
    sceGuDisable(GuState::DepthTest);
    sceGuDepthMask(1);
    let horizon = (136. + 211. * libm::tanf(pitch)) as i32;
    let bottom = horizon.clamp(0, 272);
    gradient(
        0,
        bottom,
        0xffda9147,
        if horizon > 300 { 0xffecd98c } else { haze },
    );
    if moon {
        for i in 0..32 {
            let x = (i * 233 + (yaw * 60.) as i32).rem_euclid(480);
            let y = (i * 67) % 132 + horizon - 144;
            rect(x, y, 2, 2, 0xfffff8eb);
        }
    }
    let delta = libm::sinf(yaw + 0.58);
    if libm::cosf(yaw + 0.58) > 0.35 {
        let x = 240 - (211. * delta / libm::cosf(yaw + 0.58)) as i32;
        let y = horizon - 12 - (55. * libm::cosf(phase).abs()) as i32;
        for (dx, dy, color) in [
            (15, 10, 0xffb7e8ff),
            (12, 13, 0xffb7e8ff),
            (12, 8, 0xffe6fbff),
            (9, 11, 0xffe6fbff),
        ] {
            rect(
                x - dx,
                y - dy,
                dx * 2,
                dy * 2,
                if moon { 0xfffff4ce } else { color },
            );
        }
    }
    for (angle, alt, w) in [
        (-0.72, 49, 76),
        (-0.15, 76, 48),
        (0.48, 30, 92),
        (1.31, 64, 69),
        (2.3, 50, 88),
        (3.0, 70, 50),
        (4.2, 29, 105),
        (4.7, 57, 42),
    ] {
        let d = angle - yaw + phase;
        let cs = libm::cosf(d);
        if cs < 0.55 {
            continue;
        }
        let x = 240 + (211. * libm::sinf(d) / cs) as i32;
        let y = horizon - alt;
        rect(x - w / 2, y, w, 4, 0xffe4e5d2);
        rect(x - w / 3, y - 4, w / 2, 5, 0xfff1f5e8);
        rect(x - w / 5, y - 8, w / 4, 5, 0xfff9fcf4);
        rect(x + w / 2 + 6, y, 14, 2, 0xffe4e5d2);
    }
    sceGuDepthMask(0);
    sceGuEnable(GuState::DepthTest);
}
