//! Each rectangle owns cells on its solid side. Axes are cyclic, signs alternate.
use crate::chunk::{Section, OFFSET, SIDE as N, STEPS};
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Face {
    pub origin: [u8; 3],
    pub dir: u8,
    pub width: u8,
    pub height: u8,
    pub material: u8,
}
impl Face {
    fn at(d: usize, layer: usize, u: usize, v: usize, positive: bool, material: u8) -> Self {
        let mut p = [0; 3];
        p[d] = layer as u8;
        p[(d + 1) % 3] = u as u8;
        p[(d + 2) % 3] = v as u8;
        Self {
            origin: p,
            dir: (2 * d + positive as usize) as u8,
            width: 1,
            height: 1,
            material,
        }
    }
    pub fn corners(&self) -> [[u8; 3]; 4] {
        let d = (self.dir / 2) as usize;
        let mut p = self.origin;
        p[d] += self.dir & 1;
        let mut q = [p; 4];
        for (i, c) in q.iter_mut().enumerate() {
            if i & 1 != 0 {
                c[(d + 1) % 3] += self.width;
            }
            if i & 2 != 0 {
                c[(d + 2) % 3] += self.height;
            }
        }
        if self.dir & 1 == 0 {
            q.swap(1, 2);
        }
        q
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Method {
    All,
    Visible,
    Greedy,
    Binary,
}
pub fn mesh(s: &Section, method: Method, mut emit: impl FnMut(Face)) {
    if matches!(method, Method::All | Method::Visible) {
        for y in 0..N {
            for z in 0..N {
                for x in 0..N {
                    let material = s.get([x, y, z]);
                    if material == 0 {
                        continue;
                    }
                    let i = OFFSET + x + y * STEPS[1] + z * STEPS[2];
                    for (axis, stride) in STEPS.iter().enumerate() {
                        for (sign, j) in [i - stride, i + stride].into_iter().enumerate() {
                            if method == Method::All || s.0[j] == 0 {
                                emit(Face {
                                    origin: [x as u8, y as u8, z as u8],
                                    dir: (axis * 2 + sign) as u8,
                                    width: 1,
                                    height: 1,
                                    material,
                                });
                            }
                        }
                    }
                }
            }
        }
        return;
    }
    // Empty apron and core, or a completely enclosed solid section.
    if method == Method::Binary && (s.0.iter().all(|&c| c == 0) || s.0.iter().all(|&c| c != 0)) {
        return;
    }
    for d in 0..3 {
        let (ds, du, dv) = (STEPS[d], STEPS[(d + 1) % 3], STEPS[(d + 2) % 3]);
        // One bit per occupied cell. Both signs share this slab, including boundary layers.
        let mut bits = [[0u32; N]; N + 2];
        if method == Method::Binary {
            for (l, layer) in bits.iter_mut().enumerate() {
                for (v, row) in layer.iter_mut().enumerate() {
                    let start = OFFSET - ds + l * ds + v * dv;
                    for u in 0..N {
                        *row |= ((s.0[start + u * du] != 0) as u32) << u;
                    }
                }
            }
        }
        // Consecutive directional runs, sorted by plane within each run.
        for sign in [false, true] {
            for l in 0..N {
                let base = OFFSET + l * ds;
                let other = if sign { l + 2 } else { l };
                let mut rows = [0u32; N];
                for (v, row) in rows.iter_mut().enumerate() {
                    if method == Method::Binary {
                        *row = bits[l + 1][v] & !bits[other][v];
                    } else {
                        for u in 0..N {
                            let p = base + v * dv + u * du;
                            let near = if sign { p + ds } else { p - ds };
                            if s.0[p] != 0 && s.0[near] == 0 {
                                *row |= 1 << u;
                            }
                        }
                    }
                }
                rectangles(s, d, l, sign, rows, &mut emit);
            }
        }
    }
}
pub(crate) fn rectangles(
    s: &Section,
    d: usize,
    l: usize,
    sign: bool,
    mut rows: [u32; N],
    mut emit: impl FnMut(Face),
) {
    let base = OFFSET + l * STEPS[d];
    let (du, dv) = (STEPS[(d + 1) % 3], STEPS[(d + 2) % 3]);
    for v in 0..N {
        while rows[v] != 0 {
            let u = rows[v].trailing_zeros() as usize;
            let at = |x: usize, y: usize| s.0[base + x * du + y * dv];
            let m = at(u, v);
            let end = u + (rows[v] >> u).trailing_ones() as usize;
            let w = (u + 1..end).find(|&x| at(x, v) != m).unwrap_or(end) - u;
            let mask = ((1 << w) - 1) << u;
            let mut h = 1;
            while v + h < N && rows[v + h] & mask == mask && (u..u + w).all(|x| at(x, v + h) == m) {
                h += 1;
            }
            for row in &mut rows[v..v + h] {
                *row &= !mask;
            }
            emit(Face {
                width: w as u8,
                height: h as u8,
                ..Face::at(d, l, u, v, sign, m)
            });
        }
    }
}

// Each visible cell belongs to exactly one ID, including liquids, leaves
// and growth stages. Consume masks as we emit, leaving no per-plane clear.
// Walk the original occupancy order so shading and vertex slices stay equal.
pub(crate) fn classified(
    s: &Section,
    dir: usize,
    l: usize,
    mut rows: [u32; N],
    ids: &mut [[u16; N]],
    mut emit: impl FnMut(Face),
) {
    let d = dir / 2;
    let base = OFFSET + l * STEPS[d];
    let (du, dv) = (STEPS[(d + 1) % 3], STEPS[(d + 2) % 3]);
    let at = |x: usize, y: usize| s.0[base + x * du + y * dv];
    for (v, &line) in rows.iter().enumerate() {
        let mut line = line;
        while line != 0 {
            let u = line.trailing_zeros() as usize;
            ids[at(u, v) as usize][v] |= 1 << u;
            line &= line - 1;
        }
    }
    for v in 0..N {
        while rows[v] != 0 {
            let u = rows[v].trailing_zeros() as usize;
            let m = at(u, v);
            let material = &mut ids[m as usize];
            let w = (material[v] >> u).trailing_ones();
            debug_assert!(w > 0);
            let mask = (((1u32 << w) - 1) << u) as u16;
            let mut h = 0;
            while v + h < N && material[v + h] & mask == mask {
                material[v + h] &= !mask;
                rows[v + h] &= !(mask as u32);
                h += 1;
            }
            emit(Face {
                width: w as u8,
                height: h as u8,
                ..Face::at(d, l, u, v, dir % 2 == 1, m)
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;
    fn units(s: &Section, m: Method) -> Vec<Face> {
        let mut a = Vec::new();
        mesh(s, m, |f| {
            let d = f.dir as usize / 2;
            for v in 0..f.height {
                for u in 0..f.width {
                    let mut p = f.origin;
                    p[(d + 1) % 3] += u;
                    p[(d + 2) % 3] += v;
                    a.push(Face {
                        origin: p,
                        width: 1,
                        height: 1,
                        ..f
                    });
                }
            }
        });
        a.sort_unstable();
        a
    }
    #[test]
    fn differential_materials_holes_and_halos() {
        let mut s = Section::default();
        for seed in 0..24u32 {
            let mut state = seed;
            s.fill(|_, _, _| {
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                if state >> 27 < seed {
                    0
                } else {
                    (state >> 30) as u8 + 1
                }
            });
            let expected = units(&s, Method::Visible);
            for m in [Method::Greedy, Method::Binary] {
                assert_eq!(units(&s, m), expected);
            }
        }
    }
    #[test]
    fn adjacent_solid_sections_and_one_boundary_edit() {
        for axis in 0..3 {
            for delta in [-1, 1] {
                let mut s = Section::default();
                s.fill(|_, _, _| 1);
                assert!(units(&s, Method::Binary).is_empty());
                let mut q = [5, 7, 11];
                q[axis] = if delta < 0 { -1 } else { 16 };
                s.set(q[0], q[1], q[2], 0);
                let faces = units(&s, Method::Binary);
                assert_eq!(faces.len(), 1);
                assert_eq!(faces[0].dir, (2 * axis + (delta >= 0) as usize) as u8);
            }
        }
    }
    #[test]
    fn full_and_checker() {
        let mut s = Section::default();
        s.fill(|x, y, z| [x, y, z].iter().all(|c| (0..16).contains(c)) as u8);
        for (m, n) in [
            (Method::All, 24576),
            (Method::Visible, 1536),
            (Method::Binary, 6),
        ] {
            let mut count = 0;
            mesh(&s, m, |_| count += 1);
            assert_eq!(count, n);
        }
        s.fill(|x, y, z| ((x + y + z) & 1) as u8);
        assert_eq!(units(&s, Method::Binary).len(), 12288);
    }
}
