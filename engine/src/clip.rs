//! The GE can discard an entire primitive if a corner projects outside its
//! coordinate guard band. Clip just the straddling faces in camera space.
mod immersed;
pub mod shallows;
use crate::{camera::Mat, render::Vertex};
use alloc::vec::Vec;
pub use immersed::Pool;
#[repr(C)]
#[derive(Copy, Clone, Default, Debug)]
pub struct Near {
    pub uv: [f32; 2],
    pub color: u32,
    pub xyz: [f32; 3],
}
pub const MAX_VERTICES: usize = 12288;
impl Near {
    fn distances(self, near: f32) -> [f32; 5] {
        let [x, y, z] = self.xyz;
        [
            -z - near,
            -z * 1.22 + x,
            -z * 1.22 - x,
            -z * 0.75 + y,
            -z * 0.75 - y,
        ]
    }
    fn lerp<const ALPHA: bool>(self, b: Self, t: f32) -> Self {
        Self {
            color: (if ALPHA {
                &[0, 8, 16, 24][..]
            } else {
                &[0, 8, 16][..]
            })
            .iter()
            .copied()
            .fold(if ALPHA { 0 } else { 0xff000000 }, |rgb, k| {
                let a = ((self.color >> k) & 255u32) as f32;
                let end = ((b.color >> k) & 255u32) as f32;
                rgb | (((a + (end - a) * t + 0.5) as u32) << k)
            }),
            xyz: core::array::from_fn(|i| self.xyz[i] + (b.xyz[i] - self.xyz[i]) * t),
            uv: core::array::from_fn(|i| self.uv[i] + (b.uv[i] - self.uv[i]) * t),
        }
    }
}
/// Move each clipped corner along the average of its two outward screen
/// normals. Clamp the miter near parallel edges and leave depth untouched.
/// Also used on solid faces when omitting their original geometry.
fn overlap(points: &mut [Near]) {
    const LIMIT: f32 = 0.125 / (136. * 1.55);
    let n = points.len();
    if n < 3 {
        return;
    }
    let mut normals = [[0.; 2]; 10];
    let mut area = 0.;
    let project = |[x, y, z]: [f32; 3]| [x / -z, y / -z];
    let mut prev = project(points[n - 1].xyz);
    for (k, point) in points.iter().enumerate() {
        let at = project(point.xyz);
        let dx = at[0] - prev[0];
        let dy = at[1] - prev[1];
        let norm = dx.abs().max(dy.abs());
        if norm > 1e-6 {
            normals[k] = [dy / norm, -dx / norm];
        }
        area += prev[0] * at[1] - prev[1] * at[0];
        prev = at;
    }
    if area.abs() < 1e-7 {
        return;
    }
    for (k, point) in points.iter_mut().enumerate() {
        let a = normals[k];
        let b = normals[if k + 1 == n { 0 } else { k + 1 }];
        let v = [a[0] + b[0], a[1] + b[1]];
        let scale = (-point.xyz[2] * LIMIT * area.signum()) / v[0].abs().max(v[1].abs()).max(1.);
        point.xyz[0] += v[0] * scale;
        point.xyz[1] += v[1] * scale;
    }
}

fn clip<const OVERLAP: bool>(points: [Near; 10], out: &mut Vec<Near>, near: f32) {
    polygon::<OVERLAP, false>(points, out, near)
}
fn polygon<const OVERLAP: bool, const ALPHA: bool>(
    mut points: [Near; 10],
    out: &mut Vec<Near>,
    near: f32,
) {
    let mut n = 4;
    for plane in 0..5 {
        if n < 3 {
            return;
        }
        let mut temp = [Near::default(); 10];
        let mut m = 0;
        let mut a = points[n - 1];
        let mut da = a.distances(near)[plane];
        for &b in &points[..n] {
            let db = b.distances(near)[plane];
            if (da < 0.) != (db < 0.) {
                temp[m] = a.lerp::<ALPHA>(b, da / (da - db));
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
    if OVERLAP {
        overlap(&mut points[..n]);
    }
    for i in 2..n {
        if out.len() + 3 > MAX_VERTICES {
            return;
        }
        out.extend([points[0], points[i - 1], points[i]]);
    }
}
pub fn repair(out: &mut Vec<Near>, v: &[Vertex], x: i32, z: i32, eye: [f32; 3], m: &Mat) {
    repair_with::<false>(out, v, x, z, eye, m, 0.30);
}

pub fn repair_with<const OVERLAP: bool>(
    out: &mut Vec<Near>,
    v: &[Vertex],
    x: i32,
    z: i32,
    eye: [f32; 3],
    m: &Mat,
    near: f32,
) {
    find_repairs::<OVERLAP, false>(out, v, [x, z], eye, m, near, |_| {});
}

/// Compare a single submission of repaired faces with the normal overlay.
/// Only omit a quad when the repair buffer could hold the whole polygon.
/// The split budget bounds extra draw calls across the entire frame.
pub fn repair_once<'a>(
    out: &mut Vec<Near>,
    v: &'a [Vertex],
    offset: [i32; 2],
    eye: [f32; 3],
    m: &Mat,
    near: f32,
    budget: &mut usize,
    mut draw: impl FnMut(&'a [Vertex]),
) {
    let mut start = 0;
    find_repairs::<false, true>(out, v, offset, eye, m, near, |k| {
        // Keep the liquid surface at the original depth and colour.
        // The waterline has its own near-plane repair and visual tests.
        if *budget == 0 || crate::fluid::liquid(v[k].pad) {
            return;
        }
        if start < k {
            draw(&v[start..k]);
            *budget -= 1;
        }
        start = k + 4;
    });
    if start < v.len() {
        draw(&v[start..]);
    }
}

// Two solid tops that meet at a chunk edge use different GE model
// matrices. A submerged eye can put their shared edge a metre away.
// Cover only the subpixel gap, behind both tops, without replacing them.
fn bank_edge(out: &mut Vec<Near>, mut a: Near, mut b: Near, near: f32) {
    if out.len() + 21 > MAX_VERTICES / 2 || a.xyz[2].min(b.xyz[2]) < -4. {
        return;
    }
    let screen = |p: Near| [p.xyz[0] / -p.xyz[2], p.xyz[1] / -p.xyz[2]];
    let [x, y] = screen(a);
    let [u, v] = screen(b);
    let normal = [v - y, x - u];
    let length = normal[0].abs().max(normal[1].abs());
    if length < 1e-5 {
        return;
    }
    // Half-width in pixels at the native projection. Move along each
    // view ray first so the original depth wins wherever a top was drawn.
    let extent = 0.35 / (136. * 1.55 * length);
    let mut q = [Near::default(); 10];
    for p in [&mut a, &mut b] {
        p.xyz = p.xyz.map(|v| v * 1.01);
    }
    for (i, (mut p, sign)) in [(a, -1.), (b, -1.), (b, 1.), (a, 1.)]
        .into_iter()
        .enumerate()
    {
        p.xyz[0] -= sign * p.xyz[2] * extent * normal[0];
        p.xyz[1] -= sign * p.xyz[2] * extent * normal[1];
        q[i] = p;
    }
    clip::<false>(q, out, near);
}

fn find_repairs<const OVERLAP: bool, const SEAL_SOLIDS: bool>(
    out: &mut Vec<Near>,
    v: &[Vertex],
    [x, z]: [i32; 2],
    eye: [f32; 3],
    m: &Mat,
    near: f32,
    mut repaired: impl FnMut(usize),
) {
    // Only the local 3x3 neighborhood can touch the camera.
    if eye[1] > crate::terrain::HEIGHT as f32 + 18. || x.abs() > 16 || z.abs() > 16 {
        return;
    }
    for (index, f) in v.chunks_exact(4).enumerate() {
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
            for (a, b) in points[i].distances(near).iter().enumerate() {
                flags |= ((*b < 0.) as u32) << a;
            }
            all &= flags;
        }
        // Only the local pool reduces the near plane below 30 cm.
        // On a +Y quad the first edge runs along Z. Cover the positive
        // X and Z chunk edges once, independently of the split budget.
        if !clipped
            && all == 0
            && near < 0.3
            && b == g
            && f[1].xyz[0] == a
            && (e == 16 || h == 16)
            && !crate::fluid::liquid(f[0].pad)
        {
            let ge = crate::camera::ge_view(*m);
            let edge = |i: usize| {
                let mut p = points[i];
                let [u, y, w] = f[[0, 1, 3, 2][i]].xyz;
                p.xyz = core::array::from_fn(|k| {
                    ge[0][k] * (x + u as i32) as f32
                        + ge[1][k] * y as f32
                        + ge[2][k] * (z + w as i32) as f32
                        + ge[3][k]
                });
                p
            };
            if e == 16 {
                bank_edge(out, edge(2), edge(3), near);
            }
            if h == 16 {
                bank_edge(out, edge(1), edge(2), near);
            }
        }
        if clipped && all == 0 {
            let before = out.len();
            // The GE quantizes projected vertices independently of the
            // CPU intersections. Cover the subpixel gap on solid repairs.
            if SEAL_SOLIDS && !crate::fluid::liquid(f[0].pad) {
                clip::<true>(points, out, near);
            } else {
                clip::<OVERLAP>(points, out, near);
            }
            if before + 21 <= MAX_VERTICES && out.len() > before {
                repaired(index * 4);
            }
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
    clip::<false>(q, &mut out, 0.30);
    assert!(!out.is_empty() && out.len() % 3 == 0);
    for p in out {
        assert!(p.distances(0.30).iter().all(|&d| d >= -0.001));
    }
}

#[test]
fn near_repair_preserves_shared_edge_in_ge_view_space() {
    use crate::camera::{ge_view, view};
    // Seed 7, first two build ticks. Two visible walls share this corner.
    // Only the wall crossing behind the camera needs CPU clipping.
    let eye = [8.5, 36.59, 8.5];
    let matrix = view(eye, 0., -0.72);
    let sent = ge_view(matrix);
    assert_eq!(ge_view(sent), sent);
    let quad = |pts: [[i8; 3]; 4]| {
        pts.map(|xyz| Vertex {
            uv: [0, 0],
            color: 0xffff,
            xyz,
            pad: 3,
        })
    };
    let wall = quad([[5, 35, 5], [5, 35, 10], [5, 36, 5], [5, 36, 10]]);
    let intact = quad([[5, 35, 5], [9, 35, 5], [5, 36, 5], [9, 36, 5]]);
    let mut fixed = Vec::new();
    repair(&mut fixed, &intact, 0, 0, eye, &sent);
    assert!(fixed.is_empty());
    repair(&mut fixed, &wall, 0, 0, eye, &sent);
    let mut original = Vec::new();
    repair(&mut original, &wall, 0, 0, eye, &matrix);
    for y in [35., 36.] {
        let expected = core::array::from_fn(|j| {
            let component = |i: usize| f32::from_bits((matrix[i][j].to_bits() >> 8) << 8);
            5. * component(0) + y * component(1) + 5. * component(2) + component(3)
        });
        assert!(fixed.iter().any(|v| v.xyz == expected));
        assert!(!original.iter().any(|v| v.xyz == expected));
    }
}

#[test]
fn only_complete_repairs_replace_their_original_quad() {
    let eye = [8.5, 36.59, 8.5];
    let view = crate::camera::view(eye, 0., -0.72);
    let quad = |pts: [[i8; 3]; 4]| {
        pts.map(|xyz| Vertex {
            uv: [0, 0],
            color: 0xffff,
            xyz,
            pad: 3,
        })
    };
    let wall = quad([[5, 35, 5], [5, 35, 10], [5, 36, 5], [5, 36, 10]]);
    let floor = quad([[5, 35, 5], [9, 35, 5], [5, 36, 5], [9, 36, 5]]);
    let input = [floor, wall, floor, wall, floor].concat();
    let mut water = wall;
    for vertex in &mut water {
        vertex.pad = crate::fluid::WATER;
    }
    let mut raw = Vec::new();
    let mut wet = Vec::new();
    let mut budget = 1;
    repair_once(
        &mut wet,
        &water,
        [0, 0],
        eye,
        &view,
        0.30,
        &mut budget,
        |v| raw.extend_from_slice(v),
    );
    assert!(!wet.is_empty());
    let mut original = Vec::new();
    repair(&mut original, &water, 0, 0, eye, &view);
    assert_eq!(wet.len(), original.len());
    for (a, b) in wet.iter().zip(&original) {
        assert_eq!((a.xyz, a.uv, a.color), (b.xyz, b.uv, b.color));
    }
    assert_eq!(raw, water);
    assert_eq!(budget, 1);

    let mut reference = Vec::new();
    repair_with::<true>(&mut reference, &input, 0, 0, eye, &view, 0.30);
    assert!(!reference.is_empty());
    for (available, splits, keep) in [
        (0, 2, 5),
        (3, 2, 5),
        (MAX_VERTICES, 0, 5),
        (MAX_VERTICES, 1, 4),
        (MAX_VERTICES, 2, 3),
    ] {
        let mut remaining = splits;
        let mut out = alloc::vec![Near::default(); MAX_VERTICES - available];
        let mut spans = Vec::new();
        repair_once(
            &mut out,
            &input,
            [0, 0],
            eye,
            &view,
            0.30,
            &mut remaining,
            |v| spans.push(v),
        );
        assert!(spans.len() <= splits + 1);
        assert!(spans.iter().all(|s| !s.is_empty() && s.len() % 4 == 0));
        let flat = spans.concat();
        assert_eq!(flat.len(), 4 * keep);
        match keep {
            5 => assert_eq!(flat, input),
            4 => assert_eq!(flat, [floor, floor, wall, floor].concat()),
            3 => assert_eq!(flat, [floor, floor, floor].concat()),
            _ => unreachable!(),
        }
        if available == MAX_VERTICES {
            assert_eq!(out.len(), reference.len());
            for (a, b) in out.iter().zip(&reference) {
                assert_eq!((a.xyz, a.uv, a.color), (b.xyz, b.uv, b.color));
            }
        }
    }
}

#[test]
fn overlap_expands_both_windings_with_a_bounded_screen_margin() {
    let mut v = [
        [-1., -1., -2.],
        [2., -2., -4.],
        [1., 1., -2.],
        [-2., 2., -4.],
    ]
    .map(|xyz| Near {
        xyz,
        ..Default::default()
    });
    for _ in 0..2 {
        let mut test = v;
        overlap(&mut test);
        for (p, q) in v.iter().zip(test) {
            for d in 0..2 {
                let pixels = (q.xyz[d].abs() - p.xyz[d].abs()) / -p.xyz[2] * 136. * 1.55;
                assert!((0.124..0.126).contains(&pixels));
            }
            assert_eq!(q.xyz[2], p.xyz[2]);
        }
        v.reverse();
    }
    let mut flat = [v[0]; 4];
    overlap(&mut flat);
    assert!(flat.iter().all(|p| p.xyz == v[0].xyz));
}

#[test]
fn water_top_repair_reaches_the_pool_projection_plane() {
    let eye = [8.5, 86.05, 8.5];
    let view = crate::camera::view(eye, 0., 0.);
    let top = [[6, 86, 6], [6, 86, 11], [11, 86, 6], [11, 86, 11]].map(|xyz| Vertex {
        uv: [0, 0],
        color: 0xffff,
        xyz,
        pad: 3,
    });
    for near in [0.10, 0.30] {
        let mut vertices = Vec::new();
        repair_with::<false>(&mut vertices, &top, 0, 0, eye, &view, near);
        let closest = vertices
            .iter()
            .map(|v| -v.xyz[2])
            .fold(f32::INFINITY, f32::min);
        assert!((closest - near).abs() < 0.00001);
        assert!(vertices
            .iter()
            .all(|v| v.distances(near).iter().all(|&d| d > -0.00001)));
    }
}

#[test]
fn submerged_bank_repairs_a_single_edge_and_keeps_the_original_draw() {
    // At the lower chute, tick 232. Exercise both axes, including rebasing
    // at the negative side of the origin.
    for swap in [false, true] {
        let mut eye = [15.726067, 82.93067, 0.35908437];
        let mut top = [[15, 82, 1], [15, 82, 2], [16, 82, 1], [16, 82, 2]];
        let mut offset = [0, 0];
        let mut yaw = 2.36;
        if swap {
            eye[0] -= 16.;
            eye.swap(0, 2);
            offset[1] = -16;
            for p in &mut top {
                p.swap(0, 2);
            }
            top.swap(1, 2);
            yaw = 1.5 * core::f32::consts::PI - yaw;
        }
        let view = crate::camera::view(eye, yaw, -0.77);
        for (plane, id, count) in [(0.1, 3, 6), (0.3, 3, 0), (0.1, crate::fluid::STREAM, 0)] {
            let quad = top.map(|xyz| Vertex {
                xyz,
                pad: id,
                uv: [0, 0],
                color: 0xffff,
            });
            let mut out = Vec::new();
            let mut budget = 2;
            let mut drawn = 0;
            repair_once(
                &mut out,
                &quad,
                offset,
                eye,
                &view,
                plane,
                &mut budget,
                |v| drawn += v.len(),
            );
            assert_eq!((out.len(), drawn, budget), (count, 4, 2));
            for p in &out {
                assert!(p.xyz.iter().all(|v| v.is_finite()));
                assert!(p.xyz[2] < -1.);
            }
            let mut full = alloc::vec![Near::default(); MAX_VERTICES-3];
            repair_with::<false>(&mut full, &quad, offset[0], offset[1], eye, &view, plane);
            assert_eq!(full.len(), MAX_VERTICES - 3);
        }
    }
}
