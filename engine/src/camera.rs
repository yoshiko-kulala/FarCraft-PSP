//! Column-major matrices. Y is up, the neutral camera looks towards -Z.
pub type Mat = [[f32; 4]; 4];
pub fn model(scale: f32, [x, y, z]: [f32; 3]) -> Mat {
    [
        [scale, 0., 0., 0.],
        [0., scale, 0., 0.],
        [0., 0., scale, 0.],
        [x, y, z, 1.],
    ]
}
/// The GE's matrix data commands transmit the high 24 bits of each float.
/// Match that input precision for camera-space near clipping.
pub fn ge_view(view: Mat) -> Mat {
    view.map(|column| column.map(|x| f32::from_bits(x.to_bits() & !0xff)))
}

pub fn perspective(near: f32, far: f32) -> Mat {
    let f = 1.55;
    let d = 1. / (near - far);
    [
        [f * 272. / 480., 0., 0., 0.],
        [0., f, 0., 0.],
        [0., 0., (far + near) * d, -1.],
        [0., 0., 2. * far * near * d, 0.],
    ]
}
pub fn view([x, y, z]: [f32; 3], yaw: f32, pitch: f32) -> Mat {
    let (s, c) = libm::sincosf(yaw);
    let (t, h) = libm::sincosf(pitch);
    let depth = x * s - z * c;
    [
        [c, -s * t, -s * h, 0.],
        [0., h, -t, 0.],
        [s, c * t, c * h, 0.],
        [-x * c - z * s, depth * t - y * h, depth * h + t * y, 1.],
    ]
}
#[test]
fn camera_maps_eye_to_origin() {
    for (a, p) in [(0., 0.), (1.6, 0.7), (-4., -1.)] {
        let m = view([4., -9., 6.], a, p);
        for i in 0..3 {
            assert!((4. * m[0][i] - 9. * m[1][i] + 6. * m[2][i] + m[3][i]).abs() < 0.00001);
        }
    }
}
