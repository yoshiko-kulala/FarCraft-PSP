//! Far terrain in 64 m patches. A patch contains 4x4 chunk footprints.
//! Shared samples join patches. Skirts follow the voxel edge at one metre intervals.
use crate::{
    camera::Mat,
    render::rgb565,
    stream::{Key, Stream},
    terrain::{Terrain, SEA},
    voxel::shade,
};
use alloc::{vec, vec::Vec};
#[derive(Copy, Clone, Default, Debug)]
#[repr(C)]
pub struct FarVertex {
    pub color: u16,
    pub xyz: [i16; 3],
}
#[derive(Copy, Clone, Default)]
pub struct Patch {
    pub heights: [u8; 2],
    pub key: Option<Key>,
    pub mask: u16,
}
struct Edge {
    x: i16,
    z: i16,
    end: usize,
}
pub struct Horizon {
    pub distance: i32,
    pub patches: Vec<Patch>,
    pub geometry: Vec<FarVertex>,
    pub strip: Vec<u16>,
    pub skirts: Vec<FarVertex>,
    edges: Vec<Edge>,
    pub count: usize,
    pub changes: u32,
    pub fallback: usize,
    pub updates: u32,
    pub deferred: usize,
    radius: i32,
    step: i32,
    anchor: Key,
    last: Option<(Key, u32)>,
}
fn sample(t: Terrain, x: i32, z: i32) -> (i16, u16) {
    let c = t.ground(x, z);
    let m = c.visible();
    let light = if c.ground as i32 <= SEA {
        3
    } else {
        let other = t.ground(x + 5, z + 3).surface();
        if other > c.surface() + 3 {
            4
        } else if other > c.surface() {
            1
        } else {
            3
        }
    };
    (((c.surface() + 1) * 16) as i16, rgb565(shade(m, light)))
}
// A full patch has a regular grid. Reference one of the identical copies at
// each corner, retaining the same diagonal as the masked quad path.
fn strip_indices(n: usize) -> Vec<u16> {
    let w = 4 * n;
    let mut indices = Vec::with_capacity(2 * w * (w + 1) + 2 * (w - 1));
    for z in 0..w {
        for x in 0..=w {
            let col = x.min(w - 1);
            let tile = z / n * 4 + col / n;
            let cell = tile * n * n + z % n * n + col % n;
            let top = (cell * 4 + x - col) as u16;
            if x == 0 && z != 0 {
                indices.push(*indices.last().unwrap());
                indices.push(top);
            }
            indices.extend([top, top + 2]);
        }
    }
    indices
}
impl Horizon {
    pub fn new(distance: i32) -> Self {
        assert!(matches!(distance, 256 | 512 | 1024));
        let radius = distance / 64 + 1;
        let step = if distance == 1024 { 16 } else { 8 };
        let len = ((radius * 2 + 1).pow(2)) as usize;
        let count = ((16 / step) * (16 / step) * 4) as usize;
        Self {
            distance,
            radius,
            deferred: 0,
            step,
            count,
            patches: vec![Patch::default(); len],
            geometry: vec![FarVertex::default(); len * 16 * count],
            strip: strip_indices((16 / step) as usize),
            skirts: Vec::with_capacity(8192),
            edges: Vec::with_capacity(80),
            changes: 0,
            fallback: 0,
            updates: 0,
            anchor: [i32::MAX; 2],
            last: None,
        }
    }
    pub fn bytes(&self) -> usize {
        (self.geometry.capacity() + self.skirts.capacity()) * size_of::<FarVertex>()
            + self.patches.capacity() * size_of::<Patch>()
            + self.strip.capacity() * 2
            + self.edges.capacity() * size_of::<Edge>()
    }
    pub fn patch(&self, i: usize) -> &[FarVertex] {
        &self.geometry[i * 16 * self.count..(i + 1) * 16 * self.count]
    }
    // The near edge is always inside the resident grid, even with radius 8
    // at 256 m. Read the first vertex of the cell starting at this grid node.
    fn node_height(&self, x: i32, z: i32) -> i32 {
        let [a, b] = [x, z].map(|c| c.div_euclid(64));
        let side = 2 * self.radius + 1;
        let i = (b.rem_euclid(side) * side + a.rem_euclid(side)) as usize;
        debug_assert_eq!(self.patches[i].key, Some([a, b]));
        let [u, v] = [x, z].map(|c| c.rem_euclid(64));
        let tile = v / 16 * 4 + u / 16;
        let cell = v % 16 / self.step * (16 / self.step) + u % 16 / self.step;
        self.patch(i)[tile as usize * self.count + cell as usize * 4].xyz[1] as i32
    }
    fn rebuild(&mut self, t: Terrain, k: Key, i: usize) {
        let mut nodes = [(0i16, 0u16); 81];
        let step = self.step;
        let n = 16 / step;
        let (mut low, mut high) = (i16::MAX, 0);
        for v in 0..=n * 4 {
            for u in 0..=n * 4 {
                let node = sample(t, k[0] * 64 + u * step, k[1] * 64 + v * step);
                low = low.min(node.0);
                high = high.max(node.0);
                nodes[(v * 9 + u) as usize] = node;
            }
        }
        let mut out = i * 16 * self.count;
        for j in 0..16 {
            for dz in 0..n {
                for dx in 0..n {
                    for a in 0..4 {
                        let x = j % 4 * n + dx + (a & 1);
                        let z = j / 4 * n + dz + (a >> 1);
                        let (y, color) = nodes[(z * 9 + x) as usize];
                        self.geometry[out] = FarVertex {
                            color,
                            xyz: [(x * step * 16) as i16, y, (z * step * 16) as i16],
                        };
                        out += 1;
                    }
                }
            }
        }
        self.patches[i] = Patch {
            key: Some(k),
            heights: [(low / 16) as u8, (high / 16) as u8],
            mask: 0,
        };
        self.updates += 1;
    }
    pub fn sync(&mut self, stream: &Stream, mut upload: impl FnMut(&[FarVertex])) {
        let tag = (stream.center, stream.stats.generated);
        let changed = self.last != Some(tag);
        if !changed && self.deferred == 0 {
            return;
        }
        self.last = Some(tag);
        let center = stream.center;
        let anchor = center.map(|c| c.div_euclid(4));
        let r = self.radius;
        if anchor != self.anchor || self.deferred > 0 {
            // Defer only the outer 64 m guard band. Never postpone visible patches.
            let cold = (0..2).any(|i| self.anchor[i].abs_diff(anchor[i]) > 1);
            self.deferred = 0;
            let mut budget = 1i32;
            self.anchor = anchor;
            let side = 2 * r + 1;
            for z in anchor[1] - r..=anchor[1] + r {
                for x in anchor[0] - r..=anchor[0] + r {
                    let i = (z.rem_euclid(side) * side + x.rem_euclid(side)) as usize;
                    if self.patches[i].key != Some([x, z]) {
                        if !cold
                            && budget <= 0
                            && (x - anchor[0]).abs().max((z - anchor[1]).abs()) == r
                        {
                            self.deferred += 1;
                            continue;
                        }
                        budget -= 1;
                        self.rebuild(stream.terrain, [x, z], i);
                        upload(self.patch(i));
                    }
                }
            }
        }
        if !changed {
            return;
        }
        self.fallback = stream.slots.iter().filter(|s| s.key.is_none()).count();
        // Only patches touched by the near square need a mask.
        for p in &mut self.patches {
            let [x, z] = p.key.unwrap().map(|c| c * 4);
            let mut mask = 0;
            if x <= center[0] + stream.radius
                && x + 3 >= center[0] - stream.radius
                && z <= center[1] + stream.radius
                && z + 3 >= center[1] - stream.radius
            {
                for j in 0..16 {
                    if stream.has([x + j % 4, z + j / 4]) {
                        mask |= 1 << j;
                    }
                }
            }
            self.changes += (mask ^ p.mask).count_ones();
            p.mask = mask;
        }
        self.skirts.clear();
        self.edges.clear();
        for slot in &stream.slots {
            let Some([x, z]) = slot.key else { continue };
            let start = self.skirts.len();
            for (side, (dx, dz)) in [(-1, 0), (1, 0), (0, -1), (0, 1)].into_iter().enumerate() {
                if stream.has([x + dx, z + dz]) {
                    continue;
                }
                let edge = [x * 16 + dx.max(0) * 16, z * 16 + dz.max(0) * 16];
                let along = [dz.abs(), dx.abs()];
                let point = |i: i32| [edge[0] + i * along[0], edge[1] + i * along[1]];
                let mut h0 = 0;
                let mut h1 = 0;
                for i in 0..16 {
                    if i % self.step == 0 {
                        let [a, b] = point(i);
                        let [c, d] = point(i + self.step);
                        h0 = self.node_height(a, b);
                        h1 = self.node_height(c, d);
                    }
                    let (height, material) = slot.rim[side][i as usize];
                    let y = height as i32 * 16;
                    let far = [0, 1].map(|j| h0 + (h1 - h0) * (i % self.step + j) / self.step);
                    if far == [y, y] {
                        continue;
                    }
                    let color = rgb565(shade(material, 1));
                    for j in 0..4 {
                        let [u, v] = point(i + (j & 1));
                        let h = if j < 2 { y } else { far[(j & 1) as usize] };
                        self.skirts.push(FarVertex {
                            color,
                            xyz: [
                                ((u - center[0] * 16) * 16) as i16,
                                h as i16,
                                ((v - center[1] * 16) * 16) as i16,
                            ],
                        });
                    }
                }
            }
            if self.skirts.len() != start {
                self.edges.push(Edge {
                    x: ((x - center[0]) * 16) as i16,
                    z: ((z - center[1]) * 16) as i16,
                    end: self.skirts.len(),
                });
            }
        }
        upload(&self.skirts);
    }
    /// Each seam lies within its owner's footprint. Merge adjacent visible
    /// ranges to keep the number of extra draw calls bounded.
    pub fn visible_skirts<'a>(
        &'a self,
        frustum: &Frustum,
        mut submit: impl FnMut(&'a [FarVertex]),
    ) {
        let mut start = 0;
        let mut end = 0;
        for edge in &self.edges {
            if !frustum.intersects(edge.x as i32, edge.z as i32, 16, [0, 96]) {
                if end > start {
                    submit(&self.skirts[start..end]);
                }
                start = edge.end;
            }
            end = edge.end;
        }
        if end > start {
            submit(&self.skirts[start..end]);
        }
    }
}

/// Precompute the six camera planes once per frame. A box can be excluded
/// only if its furthest corner along a plane normal is outside that plane.
pub struct Frustum([[f32; 5]; 6]);
impl Frustum {
    pub fn new(m: &Mat, far: f32) -> Self {
        Self(
            [
                [1.55 * 272. / 480., 0., -1., 0.],
                [-1.55 * 272. / 480., 0., -1., 0.],
                [0., 1.55, -1., 0.],
                [0., -1.55, -1., 0.],
                [0., 0., -1., 0.],
                [0., 0., 1., far],
            ]
            .map(|[a, b, c, d]| {
                let [x, y, z, w] = m.map(|v| a * v[0] + b * v[1] + c * v[2]);
                [x, y, z, w + d, x.max(0.) + z.max(0.)]
            }),
        )
    }
    pub fn intersects(&self, x: i32, z: i32, size: i32, heights: [u8; 2]) -> bool {
        let [lo, hi] = heights.map(|h| h as f32);
        for &[a, b, c, d, k] in &self.0 {
            let y = if b < 0. { lo } else { hi };
            if a * x as f32 + b * y + c * z as f32 + d + k * (size as f32) < -0.1 {
                return false;
            }
        }
        true
    }
}
pub fn visible(m: &Mat, x: i32, z: i32, size: i32, far: f32) -> bool {
    Frustum::new(m, far).intersects(x, z, size, [0, 96])
}

#[test]
fn every_footprint_covered_once() {
    let mut s = Stream::new(Terrain::classic(7), 6, 8 << 20);
    for d in [256, 512, 1024] {
        let mut h = Horizon::new(d);
        for center in [[0, 0], [-1, 0], [-4, -5], [5_500_000, -5_500_000]] {
            s.focus(center, [0., -1.], [0., 0.]);
            for _ in 0..180 {
                s.step();
            }
            h.sync(&s, |_| {});
            let mut count = 0;
            for p in &h.patches {
                let [x, z] = p.key.unwrap();
                for j in 0..16 {
                    let k = [x * 4 + j % 4, z * 4 + j / 4];
                    assert_eq!(p.mask & (1 << j) != 0, s.has(k));
                    count += (p.mask & (1 << j) != 0) as usize;
                }
            }
            assert_eq!(count + h.fallback, 169);
            // The entire requested distance must be populated even during a
            // guard-band refresh. Any deferred tile must lie strictly beyond it.
            let a = center.map(|v| v.div_euclid(4));
            let side = 2 * h.radius + 1;
            for z in a[1] - h.radius + 1..a[1] + h.radius {
                for x in a[0] - h.radius + 1..a[0] + h.radius {
                    let i = (z.rem_euclid(side) * side + x.rem_euclid(side)) as usize;
                    assert_eq!(h.patches[i].key, Some([x, z]));
                }
            }
            for _ in 0..4 * side {
                if h.deferred == 0 {
                    break;
                }
                h.sync(&s, |_| {});
            }
            assert_eq!(h.deferred, 0);
            let old = h.updates;
            h.sync(&s, |_| panic!("unnecessary upload"));
            assert_eq!(old, h.updates);
        }
    }
}
#[test]
fn conservative_culling() {
    let m = crate::camera::view([0., 42., 0.], 0., 0.);
    assert!(visible(&m, -16, -30, 16, 512.));
    assert!(!visible(&m, 0, 16, 16, 512.));
    assert!(!visible(&m, 200, -20, 16, 512.));
    assert!(visible(&m, 0, -520, 16, 512.));
}

#[test]
fn full_patch_strip_preserves_shapes_colors_and_diagonals() {
    for d in [256, 512, 1024] {
        let mut h = Horizon::new(d);
        h.rebuild(Terrain::classic(73), [-3, 7], 0);
        let v = h.patch(0);
        let key = |a: &FarVertex| (a.xyz, a.color);
        let mut a = Vec::new();
        for quad in v.chunks_exact(4) {
            for tri in [[0, 1, 2], [2, 1, 3]] {
                let mut points = tri.map(|i| key(&quad[i]));
                points.sort();
                a.push(points);
            }
        }
        let mut b = Vec::new();
        for tri in h.strip.windows(3) {
            let mut points = [0, 1, 2].map(|i| key(&v[tri[i] as usize]));
            points.sort();
            if points[0] != points[1] && points[1] != points[2] {
                b.push(points);
            }
        }
        a.sort();
        b.sort();
        assert_eq!(a, b);
    }
}

#[test]
fn cached_seam_samples_match_terrain_during_guard_updates() {
    let t = Terrain::classic(73);
    let mut s = Stream::new(t, 8, 8 << 20);
    for d in [256, 512, 1024] {
        let mut h = Horizon::new(d);
        for center in [[0, 0], [-1, -1], [-4, -5], [3, 7], [-5_500_000, 5_500_000]] {
            s.focus(center, [0., -1.], [0.; 2]);
            h.sync(&s, |_| {});
            let [x, z] = center.map(|c| c * 16);
            for u in (-128..=144).step_by(h.step as usize) {
                for v in (-128..=144).step_by(h.step as usize) {
                    assert_eq!(
                        h.node_height(x + u, z + v),
                        sample(t, x + u, z + v).0 as i32
                    );
                }
            }
        }
    }
}

#[test]
fn precomputed_planes_keep_all_boxes_with_visible_corners() {
    for (yaw, pitch) in [(0., -0.78), (1.3, 0.2), (-1.7, -1.3), (3.1, 0.01)] {
        let m = crate::camera::view([8., 65., 8.], yaw, pitch);
        let f = Frustum::new(&m, 512.);
        for x in (-640..640).step_by(16) {
            for z in (-640..640).step_by(16) {
                for size in [16, 64] {
                    let mut outside = [true; 6];
                    for u in [x, x + size] {
                        for v in [z, z + size] {
                            for h in [17., 45.] {
                                let [a, b, c] = core::array::from_fn(|i| {
                                    u as f32 * m[0][i] + h * m[1][i] + v as f32 * m[2][i] + m[3][i]
                                });
                                let a = a * 1.55 * 272. / 480.;
                                let b = b * 1.55;
                                for (i, k) in [a - c, -a - c, b - c, -b - c, -c, c + 512.]
                                    .into_iter()
                                    .enumerate()
                                {
                                    outside[i] &= k < 0.;
                                }
                            }
                        }
                    }
                    if !outside.into_iter().any(|p| p) {
                        assert!(f.intersects(x, z, size, [17, 45]));
                    }
                }
            }
        }
    }
}
