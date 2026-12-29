//! PPSSPP ONLY. Experimental patch LOD. Keep masked patches on the
//! original mesh, with the original one-metre skirts next to the voxels.
use crate::{
    lod::{sample, FarVertex, Horizon},
    stream::{Key, Stream},
};
use alloc::vec::Vec;

#[derive(Default)]
struct Entry {
    id: Option<(Key, i32, [i32; 4])>,
    grid: Vec<FarVertex>,
}
#[derive(Default)]
pub struct Rings {
    entries: Vec<Entry>,
    levels: Vec<i32>,
    strips: [Vec<u16>; 4],
    coarse: Vec<u16>,
    last: Option<(Key, u32, u32, bool)>,
    pub histogram: [u32; 4],
    pub rebuilt: u32,
}
fn strip(n: i32, index: impl Fn(i32, i32) -> u16) -> Vec<u16> {
    let mut out = Vec::new();
    for z in 0..n {
        if z != 0 {
            out.push(*out.last().unwrap());
            out.push(index(0, z));
        }
        for x in 0..=n {
            out.extend([index(x, z), index(x, z + 1)]);
        }
    }
    out
}
fn level(step: i32) -> usize {
    step.trailing_zeros() as usize - 2
}
fn detail(center: Key, key: Key, high: bool) -> i32 {
    // Distance from camera chunk centre to the closest point on the patch.
    let [x, z] =
        core::array::from_fn(|i| ((key[i] * 64 + 32 - center[i] * 16 - 8).abs() - 32).max(0));
    let d = x * x + z * z;
    if d <= (if high { 192 * 192 } else { 256 * 256 }) {
        4
    } else if d <= 512 * 512 {
        8
    } else if d <= 1024 * 1024 {
        16
    } else {
        32
    }
}
// Snap extra fine edge vertices onto the preceding coarse vertex. This
// creates degenerate triangles at transitions but no half-edges or T seams.
fn build(dst: &mut Vec<FarVertex>, s: &Stream, key: Key, step: i32, edges: [i32; 4]) {
    let n = 64 / step;
    *dst = Vec::with_capacity(((n + 1) * (n + 1)) as usize);
    for j in 0..=n {
        for i in 0..=n {
            let (mut x, mut z) = (i * step, j * step);
            if i == 0 || i == n {
                let w = edges[(i == n) as usize].max(step);
                z -= z % w;
            }
            if j == 0 || j == n {
                let w = edges[2 + (j == n) as usize].max(step);
                x -= x % w;
            }
            let (y, color) = sample(s.terrain, key[0] * 64 + x, key[1] * 64 + z);
            dst.push(FarVertex {
                color,
                xyz: [(x * 16) as i16, y, (z * 16) as i16],
            });
        }
    }
}
impl Rings {
    pub fn bytes(&self) -> usize {
        self.entries.capacity() * size_of::<Entry>()
            + self.levels.capacity() * 4
            + self
                .entries
                .iter()
                .map(|e| e.grid.capacity() * 8)
                .sum::<usize>()
            + (self.coarse.capacity() + self.strips.iter().map(Vec::capacity).sum::<usize>()) * 2
    }
    fn step(&self, h: &Horizon, k: Key, default: i32) -> i32 {
        let j = h.patch_index(k);
        if h.patches[j].key == Some(k) {
            self.levels[j]
        } else {
            default
        }
    }
    pub fn update(
        &mut self,
        s: &Stream,
        h: &Horizon,
        height: f32,
        mut upload: impl FnMut(&[FarVertex]),
        mut indices: impl FnMut(&[u16]),
    ) {
        let high = height >= 160.;
        let token = (s.center, h.updates, h.changes, high);
        if self.last == Some(token) {
            return;
        }
        self.last = Some(token);
        if self.entries.len() != h.patches.len() {
            self.entries.resize_with(h.patches.len(), Entry::default);
            self.levels.resize(h.patches.len(), 0);
            for (i, d) in [4, 8, 16, 32].into_iter().enumerate() {
                let n = 64 / d;
                self.strips[i] = strip(n, |x, z| (x + z * (n + 1)) as u16);
                indices(&self.strips[i]);
            }
            // Every second corner of the existing 16 m, 4 x 4 cells.
            self.coarse = strip(2, |x, z| {
                let (a, b) = (x * 2, z * 2);
                ((b.min(3) * 4 + a.min(3)) * 4 + (a == 4) as i32 + 2 * (b == 4) as i32) as u16
            });
            indices(&self.coarse);
        }
        self.histogram = [0; 4];
        for (i, p) in h.patches.iter().enumerate() {
            let step = if p.mask != 0 {
                h.spacing()
            } else {
                detail(s.center, p.key.unwrap(), high)
            };
            self.levels[i] = step;
            self.histogram[level(step)] += 1;
        }
        for (i, p) in h.patches.iter().enumerate() {
            let [x, z] = p.key.unwrap();
            let d = self.levels[i];
            let adj =
                [[x - 1, z], [x + 1, z], [x, z - 1], [x, z + 1]].map(|k| self.step(h, k, d).max(d));
            let e = &mut self.entries[i];
            let id = ([x, z], d, adj);
            if e.id == Some(id) {
                continue;
            }
            e.id = Some(id);
            if p.mask == 0 && (d < h.spacing() || adj.iter().any(|&a| a > d)) {
                build(&mut e.grid, s, [x, z], d, adj);
                self.rebuilt += 1;
                upload(&e.grid);
            } else {
                e.grid = Vec::new();
            }
        }
    }
    pub fn patch<'a>(&'a self, h: &'a Horizon, i: usize) -> (&'a [FarVertex], &'a [u16], usize) {
        let entry = &self.entries[i];
        let d = self.levels[i];
        let n = (64 / d) as usize;
        if !entry.grid.is_empty() {
            (&entry.grid, &self.strips[level(d)], n * n)
        } else if d == 32 {
            (h.patch(i), &self.coarse, 4)
        } else {
            (h.patch(i), &h.strip, n * n)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::Terrain;
    #[test]
    fn edges_and_budget() {
        let mut s = Stream::new(Terrain::islands(7), 6, 8 << 20);
        let mut h = Horizon::new(2048);
        let mut rings = Rings::default();
        for (k, height) in [([-1, -1], 80.), ([0, 0], 200.), ([9, 5], 60.)] {
            s.focus(k, [1., 0.], [0.; 2]);
            while s.pending() > 0 {
                s.step();
            }
            h.sync(&s, |_| {});
            rings.update(&s, &h, height, |_| {}, |_| {});
            assert!(rings.bytes() < 2 << 20);
            assert!(rings.histogram.iter().all(|&n| n > 0));
            let edge = |i: usize, axis: usize, x: i16| {
                let (v, ix, _) = rings.patch(&h, i);
                let mut line: Vec<_> = ix
                    .iter()
                    .map(|&q| v[q as usize])
                    .filter(|v| v.xyz[axis] == x)
                    .map(|v| (v.xyz[2 - axis], v.xyz[1], v.color))
                    .collect();
                line.sort_unstable();
                line.dedup();
                line
            };
            for (i, p) in h.patches.iter().enumerate() {
                let [a, b] = p.key.unwrap();
                for (axis, target) in [(0, [a + 1, b]), (2, [a, b + 1])] {
                    if h.resident(target) {
                        let j = h.patch_index(target);
                        assert_eq!(edge(i, axis, 1024), edge(j, axis, 0));
                    }
                }
            }
        }
    }
}

// A conservative first pass in physical slot order. A toroidal seam may
// enlarge a box, never narrow it. Child tests still use the exact planes.
#[derive(Default)]
pub struct Groups {
    epoch: Option<u32>,
    boxes: Vec<(usize, i32, i32, i32)>,
}
impl Groups {
    pub fn bytes(&self) -> usize {
        self.boxes.capacity() * size_of::<(usize, i32, i32, i32)>()
    }
    pub fn visible(
        &mut self,
        h: &Horizon,
        center: Key,
        f: &crate::lod::Frustum,
        alternate: bool,
        bits: &mut [u64; 71],
    ) {
        const W: usize = 6;
        let n = (2 * h.radius + 1) as usize;
        if self.epoch != Some(h.updates) {
            self.boxes.clear();
            for b in (0..n).step_by(W) {
                for a in (0..n).step_by(W) {
                    let (mut x, mut z, mut u, mut v) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
                    for j in b..(b + W).min(n) {
                        for p in &h.patches[j * n + a..j * n + (a + W).min(n)] {
                            let [i, k] = p.key.unwrap();
                            x = x.min(i);
                            z = z.min(k);
                            u = u.max(i);
                            v = v.max(k);
                        }
                    }
                    self.boxes.push((
                        b * n + a,
                        x * 64 - 1,
                        z * 64 - 1,
                        ((u - x).max(v - z) + 1) * 64 + 2,
                    ));
                }
            }
            self.epoch = Some(h.updates);
        }
        let [cx, cz] = center.map(|x| x * 16);
        for &(start, x, z, size) in &self.boxes {
            if !f.intersects(x - cx, z - cz, size, [0, 96]) {
                continue;
            }
            let w = W.min(n - start % n);
            for j in 0..W.min(n - start / n) {
                let a = start + j * n;
                for (i, p) in h.patches[a..a + w].iter().enumerate() {
                    if p.mask == u16::MAX {
                        continue;
                    }
                    let [x, z] = p.key.unwrap();
                    if f.intersects(
                        x * 64 - cx,
                        z * 64 - cz,
                        64,
                        if alternate { [0, 96] } else { p.heights },
                    ) {
                        bits[(a + i) / 64] |= 1 << ((a + i) % 64);
                    }
                }
            }
        }
    }
}
#[test]
fn group_masks_match_six_planes() {
    use crate::{camera, lod::Frustum, terrain::Terrain};
    for d in [256, 512, 1024, 2048] {
        let mut g = Groups::default();
        let mut h = Horizon::new(d);
        let mut s = Stream::new(Terrain::islands(7), 6, 8 << 20);
        for k in [[0, 0], [-1, 1], [143, -201]] {
            s.focus(k, [0., 1.], [0.; 2]);
            h.sync(&s, |_| {});
            for i in 0..36 {
                let f = Frustum::new(
                    &camera::view(
                        [1., (i % 3 * 87 + 30) as f32, 13.],
                        i as f32 * 0.41,
                        -0.07 * (i % 14) as f32,
                    ),
                    d as f32,
                );
                let mut bits = [0; 71];
                g.visible(&h, k, &f, false, &mut bits);
                for (j, p) in h.patches.iter().enumerate() {
                    let [x, z] = p.key.unwrap();
                    assert_eq!(
                        bits[j / 64] >> (j % 64) & 1 != 0,
                        p.mask != u16::MAX
                            && f.intersects(x * 64 - k[0] * 16, z * 64 - k[1] * 16, 64, p.heights)
                    );
                }
            }
        }
    }
}
