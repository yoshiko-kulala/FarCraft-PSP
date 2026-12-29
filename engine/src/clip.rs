//! The GE can discard an entire primitive if a corner projects outside its
//! coordinate guard band. Clip just the straddling faces in camera space.
use crate::{camera::Mat, render::Vertex};
use alloc::vec::Vec;
#[repr(C)]
#[derive(Copy, Clone, Default, Debug)]
pub struct Near {
    pub uv: [f32; 2],
    pub color: u32,
    pub xyz: [f32; 3],
}
pub const MAX_VERTICES: usize = 12288;
impl Near {
    fn distances(self) -> [f32; 5] {
        let [x, y, z] = self.xyz;
        [
            -z - 0.30,
            -z * 1.22 + x,
            -z * 1.22 - x,
            -z * 0.75 + y,
            -z * 0.75 - y,
        ]
    }
    fn lerp(self, b: Self, t: f32) -> Self {
        Self {
            color: [0, 8, 16].into_iter().fold(0xff000000, |rgb, k| {
                let a = ((self.color >> k) & 255u32) as f32;
                let end = ((b.color >> k) & 255u32) as f32;
                rgb | (((a + (end - a) * t + 0.5) as u32) << k)
            }),
            xyz: core::array::from_fn(|i| self.xyz[i] + (b.xyz[i] - self.xyz[i]) * t),
            uv: core::array::from_fn(|i| self.uv[i] + (b.uv[i] - self.uv[i]) * t),
        }
    }
}
fn clip(mut points: [Near; 10], out: &mut Vec<Near>) {
    let mut n = 4;
    for plane in 0..5 {
        if n < 3 {
            return;
        }
        let mut temp = [Near::default(); 10];
        let mut m = 0;
        let mut a = points[n - 1];
        let mut da = a.distances()[plane];
        for &b in &points[..n] {
            let db = b.distances()[plane];
            if (da < 0.) != (db < 0.) {
                temp[m] = a.lerp(b, da / (da - db));
                m += 1;
            }
            if db >= 0. {
                temp[m] = b;
                m += 1;
            }
            a = b;
            da = db;
        }
        points = temp;
        n = m;
    }
    for i in 2..n {
        if out.len() + 3 > MAX_VERTICES {
            return;
        }
        out.extend([points[0], points[i - 1], points[i]]);
    }
}
pub fn repair(out: &mut Vec<Near>, v: &[Vertex], x: i32, z: i32, eye: [f32; 3], m: &Mat) {
    // Only the local 3x3 neighborhood can touch the camera.
    if eye[1] > crate::terrain::HEIGHT as f32 + 18. || x.abs() > 16 || z.abs() > 16 {
        return;
    }
    for f in v.chunks_exact(4) {
        let [a, b, c] = f[0].xyz;
        let [e, g, h] = f[3].xyz;
        let d = ((e - a).max(g - b).max(h - c)) as f32 + 2.;
        if (eye[1] - (g as f32 + b as f32) * 0.5).abs() > d
            || (eye[0] - x as f32 - (e as f32 + a as f32) * 0.5).abs() > d
            || (eye[2] - z as f32 - (h as f32 + c as f32) * 0.5).abs() > d
        {
            continue;
        }
        let mut points = [Near::default(); 10];
        let mut clipped = false;
        let mut all = 31u32;
        for (i, j) in [0, 1, 3, 2].into_iter().enumerate() {
            let p = f[j];
            let color = p.color as u32;
            let expand = |v: u32| v * 255 / 31;
            let rgb = 0xff000000
                | expand(color & 31)
                | (((color >> 5) & 63) * 255 / 63) << 8
                | expand(color >> 11) << 16;

            let [u, y, w] = p.xyz;
            let xyz = core::array::from_fn(|a| {
                m[0][a] * (x + u as i32) as f32
                    + m[1][a] * y as f32
                    + m[2][a] * (z + w as i32) as f32
                    + m[3][a]
            });
            points[i] = Near {
                xyz,
                color: rgb,
                uv: p.uv.map(|q| q as f32 / 128.),
            };
            let [u, y, w] = xyz;
            clipped |= w >= -0.31 || u.abs() > -6. * w || y.abs() > -6. * w;
            let mut flags = 0;
            for (a, b) in points[i].distances().iter().enumerate() {
                flags |= ((*b < 0.) as u32) << a;
            }
            all &= flags;
        }
        if clipped && all == 0 {
            clip(points, out);
        }
    }
}
#[test]
fn straddling_plane_has_finite_clipped_vertices() {
    let mut q = [Near::default(); 10];
    for (p, xyz) in q.iter_mut().zip([
        [-3., -1., -4.],
        [3., -1., -4.],
        [3., -1., 2.],
        [-3., -1., 2.],
    ]) {
        p.xyz = xyz;
    }
    let mut out = Vec::new();
    clip(q, &mut out);
    assert!(!out.is_empty() && out.len() % 3 == 0);
    for p in out {
        assert!(p.distances().iter().all(|&d| d >= -0.001));
    }
}
