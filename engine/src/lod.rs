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
#[derive(Copy, Clone, Default, Debug, PartialEq, Eq)]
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
#[derive(Default)]
struct Segment {
    owner: Option<Key>,
    open: u8,
    data: Vec<FarVertex>,
}
pub struct Horizon {
    incremental: bool,
    #[cfg(feature = "me-lab")]
    pub async_guard: bool,
    #[cfg(feature = "me-lab")]
    pub exact_delta: bool,
    #[cfg(feature = "me-lab")]
    pub perimeter: bool,
    #[cfg(feature = "me-lab")]
    scratch: Vec<FarVertex>,
    segments: Vec<Segment>,
    origin: Key,
    guard: Vec<Key>,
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
    pub(crate) radius: i32,
    step: i32,
    anchor: Key,
    last: Option<(Key, u32)>,
}
pub(crate) fn sample(t: Terrain, x: i32, z: i32) -> (i16, u16) {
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
        assert!(
            matches!(distance, 256 | 512 | 1024) || (cfg!(feature = "me-lab") && distance == 2048)
        );
        let radius = distance / 64 + 1;
        let step = if distance >= 1024 { 16 } else { 8 };
        let len = ((radius * 2 + 1).pow(2)) as usize;
        let count = ((16 / step) * (16 / step) * 4) as usize;
        Self {
            incremental: false,
            #[cfg(feature = "me-lab")]
            async_guard: false,
            #[cfg(feature = "me-lab")]
            exact_delta: false,
            #[cfg(feature = "me-lab")]
            perimeter: false,
            #[cfg(feature = "me-lab")]
            scratch: Vec::new(),
            segments: Vec::new(),
            origin: [0, 0],
            guard: Vec::new(),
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
        #[cfg(feature = "me-lab")]
        let extra = self.scratch.capacity();
        #[cfg(not(feature = "me-lab"))]
        let extra = 0;
        (extra + self.geometry.capacity() + self.skirts.capacity()) * size_of::<FarVertex>()
            + self.patches.capacity() * size_of::<Patch>()
            + self.strip.capacity() * 2
            + self.edges.capacity() * size_of::<Edge>()
            + self.guard.capacity() * size_of::<Key>()
            + self.segments.capacity() * size_of::<Segment>()
            + self
                .segments
                .iter()
                .map(|b| b.data.capacity() * size_of::<FarVertex>())
                .sum::<usize>()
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
        let size = self.count * 16;
        self.patches[i] = Self::generate(
            t,
            k,
            self.step,
            &mut self.geometry[i * size..(i + 1) * size],
        );
        self.updates += 1;
    }
    /// Pure patch expansion. The caller owns the entire destination.
    pub fn generate(t: Terrain, k: Key, step: i32, dst: &mut [FarVertex]) -> Patch {
        assert!(matches!(step, 8 | 16));
        let mut nodes = [(0i16, 0u16); 81];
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
        let mut out = 0;
        for j in 0..16 {
            for dz in 0..n {
                for dx in 0..n {
                    for a in 0..4 {
                        let x = j % 4 * n + dx + (a & 1);
                        let z = j / 4 * n + dz + (a >> 1);
                        let (y, color) = nodes[(z * 9 + x) as usize];
                        dst[out] = FarVertex {
                            color,
                            xyz: [(x * step * 16) as i16, y, (z * step * 16) as i16],
                        };
                        out += 1;
                    }
                }
            }
        }
        Patch {
            key: Some(k),
            heights: [(low / 16) as u8, (high / 16) as u8],
            mask: 0,
        }
    }
    #[cfg(feature = "me-lab")]
    pub fn resident(&self, k: Key) -> bool {
        self.patches[self.patch_index(k)].key == Some(k)
    }
    #[cfg(feature = "me-lab")]
    pub fn inside(&self, center: Key, k: Key) -> bool {
        (0..2).all(|j| k[j].abs_diff(center[j].div_euclid(4)) <= self.radius as u32)
    }
    #[cfg(feature = "me-lab")]
    pub fn spacing(&self) -> i32 {
        self.step
    }
    // The previous sync can leave holes only at radius R. A one-patch
    // move may bring those to R-1. Preserve row-major order for priority ties.
    fn scan([x, z]: Key, r: i32, rings: bool, mut visit: impl FnMut(Key)) {
        for b in z - r..=z + r {
            if rings && (b - z).abs() < r - 1 {
                for a in [x - r, x - r + 1, x + r - 1, x + r] {
                    visit([a, b]);
                }
            } else {
                for a in x - r..=x + r {
                    visit([a, b]);
                }
            }
        }
    }
    #[cfg(feature = "me-lab")]
    fn near_masks(&mut self, s: &Stream, previous: Option<Key>) {
        let bounds = |center: Key| {
            center.map(|u| [(u - s.radius).div_euclid(4), (u + s.radius).div_euclid(4)])
        };
        let [[a, b], [c, d]] = bounds(s.center);
        if let Some(last) = previous.filter(|&k| k != s.center) {
            let [[u, v], [m, n]] = bounds(last);
            for z in m..=n {
                for x in u..=v {
                    if (a..=b).contains(&x) && (c..=d).contains(&z) {
                        continue;
                    }
                    let i = self.patch_index([x, z]);
                    let p = &mut self.patches[i];
                    if p.key == Some([x, z]) {
                        self.changes += p.mask.count_ones();
                        p.mask = 0;
                    }
                }
            }
        }
        for z in c..=d {
            for x in a..=b {
                let i = self.patch_index([x, z]);
                let p = &mut self.patches[i];
                debug_assert_eq!(p.key, Some([x, z]));
                let mut mask = 0;
                for j in 0..16 {
                    if s.has([x * 4 + j % 4, z * 4 + j / 4]) {
                        mask |= 1 << j;
                    }
                }
                self.changes += (mask ^ p.mask).count_ones();
                p.mask = mask;
            }
        }
    }
    #[cfg(feature = "me-lab")]
    pub fn missing(&self, center: Key, keys: &mut Vec<Key>) {
        keys.clear();
        let [a, b] = center.map(|v| v.div_euclid(4));
        if self.anchor == [a, b] && self.deferred == 0 {
            return;
        }
        let narrow = self.perimeter && (0..2).all(|i| self.anchor[i].abs_diff([a, b][i]) <= 1);
        Self::scan([a, b], self.radius, narrow, |k| {
            if !self.resident(k) {
                keys.push(k)
            }
        });
    }
    /// Only between the GE fence and sync(). Never overwrite an already resident patch.
    #[cfg(feature = "me-lab")]
    pub fn install(&mut self, center: Key, patch: Patch, src: &[FarVertex]) -> Option<usize> {
        let k = patch.key?;
        let i = self.patch_index(k);
        let n = 16 * self.count;
        if self.patches[i].key == Some(k)
            || src.len() != n
            || (0..2).any(|j| k[j].abs_diff(center[j].div_euclid(4)) > self.radius as u32)
        {
            return None;
        }
        self.geometry[i * n..(i + 1) * n].copy_from_slice(src);
        self.patches[i] = patch;
        self.last = None;
        self.updates += 1;
        Some(i)
    }
    pub fn cached(distance: i32) -> Self {
        Self {
            incremental: true,
            ..Self::new(distance)
        }
    }
    fn sides(s: &Stream, [x, z]: Key) -> u8 {
        let mut flags = 0;
        for (i, k) in [[x - 1, z], [x + 1, z], [x, z - 1], [x, z + 1]]
            .into_iter()
            .enumerate()
        {
            if !s.has(k) {
                flags |= 1 << i;
            }
        }
        flags
    }
    fn stitch(&self, stream: &Stream, center: Key, i: usize, open: u8, out: &mut Vec<FarVertex>) {
        let slot = &stream.slots[i];
        let [x, z] = slot.key.unwrap();
        for (side, (dx, dz)) in [(-1, 0), (1, 0), (0, -1), (0, 1)].into_iter().enumerate() {
            if open & (1 << side) == 0 {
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
                    out.push(FarVertex {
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
    }
    pub(crate) fn patch_index(&self, [a, b]: Key) -> usize {
        let side = 2 * self.radius + 1;
        (b.rem_euclid(side) * side + a.rem_euclid(side)) as usize
    }
    fn refresh(
        &mut self,
        s: &Stream,
        i: usize,
        force: bool,
        upload: &mut impl FnMut(&[FarVertex]),
    ) {
        let owner = s.slots[i].key;
        let open = owner.map_or(0, |k| Self::sides(s, k));
        let b = &mut self.segments[i];
        if !force && owner == b.owner && open == b.open {
            return;
        }
        b.owner = owner;
        b.open = open;
        b.data.clear();
        if open != 0 {
            let mut data = core::mem::take(&mut b.data);
            self.stitch(s, self.origin, i, open, &mut data);
            if !data.is_empty() {
                upload(&data);
            }
            self.segments[i].data = data;
        }
    }
    fn publish_tile(&mut self, s: &Stream, upload: &mut impl FnMut(&[FarVertex])) {
        let i = s.last_slot;
        let [x, z] = s.slots[i].key.unwrap();
        let pi = self.patch_index([x.div_euclid(4), z.div_euclid(4)]);
        let bit = 1 << (x.rem_euclid(4) + 4 * z.rem_euclid(4));
        if self.patches[pi].mask & bit == 0 {
            self.fallback -= 1;
            self.changes += 1;
            self.patches[pi].mask |= bit;
        }
        self.refresh(s, i, true, upload);
        for k in [[x - 1, z], [x + 1, z], [x, z - 1], [x, z + 1]] {
            let j = s.index(k);
            if s.slots[j].key == Some(k) {
                self.refresh(s, j, false, upload);
            }
        }
    }
    pub fn shift(&self, center: Key) -> [f32; 3] {
        if self.incremental {
            [
                (self.origin[0] - center[0]) as f32 * 16.,
                0.,
                (self.origin[1] - center[1]) as f32 * 16.,
            ]
        } else {
            [0.; 3]
        }
    }
    // One new slot with no change of origin. Rebuild its rim and the
    // four touching rims. Preserve the exact slot order, model matrix,
    // merged draws and integer coordinates of a full reconstruction.
    #[cfg(feature = "me-lab")]
    fn local_stitch(&mut self, s: &Stream) {
        let [x, z] = s.slots[s.last_slot].key.unwrap();
        let pi = self.patch_index([x.div_euclid(4), z.div_euclid(4)]);
        let bit = 1 << (x.rem_euclid(4) + 4 * z.rem_euclid(4));
        if self.patches[pi].mask & bit == 0 {
            self.fallback -= 1;
            self.changes += 1;
            self.patches[pi].mask |= bit;
        }
        let mut data = core::mem::take(&mut self.scratch);
        if data.capacity() < 256 {
            data.reserve(256);
        }
        for k in [[x, z], [x - 1, z], [x + 1, z], [x, z - 1], [x, z + 1]] {
            if !s.has(k) {
                continue;
            }
            let i = s.index(k);
            let at =
                |e: &Edge| s.index([s.center[0] + e.x as i32 / 16, s.center[1] + e.z as i32 / 16]);
            let pos = self.edges.partition_point(|e| at(e) < i);
            let found = self.edges.get(pos).is_some_and(|e| at(e) == i);
            let begin = if pos == 0 { 0 } else { self.edges[pos - 1].end };
            let end = if found { self.edges[pos].end } else { begin };
            data.clear();
            let open = Self::sides(s, k);
            if open != 0 {
                self.stitch(s, s.center, i, open, &mut data);
            }
            let next = begin + data.len();
            if end != next {
                let len = self.skirts.len();
                if next > end {
                    self.skirts.resize(len + next - end, FarVertex::default());
                }
                self.skirts.copy_within(end..len, next);
                self.skirts.truncate(len + next - end);
                for e in &mut self.edges[pos..] {
                    e.end = e.end + next - end;
                }
                if next == begin {
                    self.edges.remove(pos);
                } else if !found {
                    self.edges.insert(
                        pos,
                        Edge {
                            x: ((k[0] - s.center[0]) * 16) as i16,
                            z: ((k[1] - s.center[1]) * 16) as i16,
                            end: next,
                        },
                    );
                }
            }
            self.skirts[begin..next].copy_from_slice(&data);
        }
        self.scratch = data;
    }
    pub fn sync(&mut self, stream: &Stream, mut upload: impl FnMut(&[FarVertex])) {
        let tag = (stream.center, stream.stats.generated);
        let changed = self.last != Some(tag);
        if !changed && self.deferred == 0 {
            return;
        }
        let old = self.last;
        self.last = Some(tag);
        let center = stream.center;
        let anchor = center.map(|c| c.div_euclid(4));
        let r = self.radius;
        #[cfg(feature = "me-lab")]
        let external = self.async_guard;
        #[cfg(not(feature = "me-lab"))]
        let external = false;
        if !external && self.incremental && anchor == self.anchor && self.deferred != 0 {
            if let Some(k) = self.guard.pop() {
                let i = self.patch_index(k);
                self.rebuild(stream.terrain, k, i);
                upload(self.patch(i));
            }
            self.deferred = self.guard.len();
        } else if anchor != self.anchor || self.deferred > 0 {
            // Defer only the outer 64 m guard band. Never postpone visible patches.
            let cold = (0..2).any(|i| self.anchor[i].abs_diff(anchor[i]) > 1);
            self.guard.clear();
            self.deferred = 0;
            let mut budget = 1i32;
            self.anchor = anchor;
            let side = 2 * r + 1;
            #[cfg(feature = "me-lab")]
            let narrow = self.perimeter && !cold;
            #[cfg(not(feature = "me-lab"))]
            let narrow = false;
            Self::scan(anchor, r, narrow, |[x, z]| {
                let i = (z.rem_euclid(side) * side + x.rem_euclid(side)) as usize;
                if self.patches[i].key != Some([x, z]) {
                    if !cold
                        && (external || budget <= 0)
                        && (x - anchor[0]).abs().max((z - anchor[1]).abs()) == r
                    {
                        if self.incremental && !external {
                            self.guard.push([x, z]);
                        }
                        self.deferred += 1;
                        return;
                    }
                    budget -= 1;
                    self.rebuild(stream.terrain, [x, z], i);
                    upload(self.patch(i));
                }
            });
        }
        if !changed {
            return;
        }
        #[cfg(feature = "me-lab")]
        if self.exact_delta
            && !self.incremental
            && old.is_some_and(|(last, n)| last == center && n.wrapping_add(1) == tag.1)
        {
            self.local_stitch(stream);
            upload(&self.skirts);
            return;
        }
        if self.incremental && old.is_some_and(|(last, n)| last == center && n + 1 == tag.1) {
            self.publish_tile(stream, &mut upload);
            return;
        }
        self.fallback = stream.slots.iter().filter(|s| s.key.is_none()).count();
        #[cfg(feature = "me-lab")]
        let narrow = self.perimeter;
        #[cfg(not(feature = "me-lab"))]
        let narrow = false;
        if narrow {
            #[cfg(feature = "me-lab")]
            self.near_masks(stream, old.map(|t| t.0));
        } else {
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
        }
        if self.incremental {
            let rebase = self.segments.len() != stream.slots.len()
                || (0..2).any(|i| center[i].abs_diff(self.origin[i]) > 96);
            if rebase {
                self.origin = center;
                self.segments
                    .resize_with(stream.slots.len(), Default::default);
            }
            // A center jump can evict several slots. Preserve unchanged boundary
            // geometry. Multiple publications between syncs require a full check.
            let all = rebase || old.is_none_or(|(_, n)| tag.1.wrapping_sub(n) > 1);
            for i in 0..self.segments.len() {
                self.refresh(stream, i, all || i == stream.last_slot, &mut upload);
            }
            return;
        }
        self.skirts.clear();
        self.edges.clear();
        for slot in &stream.slots {
            let Some([x, z]) = slot.key else { continue };
            let start = self.skirts.len();
            let mut buffer = core::mem::take(&mut self.skirts);
            self.stitch(
                stream,
                center,
                stream.index([x, z]),
                Self::sides(stream, [x, z]),
                &mut buffer,
            );
            self.skirts = buffer;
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
        if self.incremental {
            let center = self.last.unwrap().0;
            for b in &self.segments {
                if b.data.is_empty() {
                    continue;
                }
                let [x, z] = b.owner.unwrap();
                if frustum.intersects((x - center[0]) * 16, (z - center[1]) * 16, 16, [0, 96]) {
                    submit(&b.data);
                }
            }
            return;
        }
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

#[test]
fn cached_edges_match_full_scan() {
    let mut s = Stream::new(Terrain::islands(7), 3, 8 << 20);
    let mut reference = Horizon::new(512);
    let mut delta = Horizon::cached(512);
    let mut transferred = [0; 2];
    for center in [
        [0, 0],
        [-1, 0],
        [-5, 2],
        [-5, 3],
        [-7, -9],
        [105, -3],
        [106, -3],
        [-90, 80],
    ] {
        s.focus(center, [0., -1.], [0., -1.]);
        for frame in 0..80 {
            for _ in 0..if frame == 0 { 17 } else { 6 } {
                if s.step().is_some() && frame != 0 {
                    break;
                }
            }
            reference.sync(&s, |v| transferred[0] += v.len());
            delta.sync(&s, |v| transferred[1] += v.len());
            assert_eq!(reference.fallback, delta.fallback);
            let mut it = reference.skirts.iter();
            let shift = delta.shift(center);
            for v in delta.segments.iter().flat_map(|b| &b.data) {
                let mut q = *v;
                for i in [0, 2] {
                    q.xyz[i] += shift[i] as i16 * 16;
                }
                assert_eq!(Some(&q), it.next());
            }
            assert!(it.next().is_none());
            for (a, b) in reference.patches.iter().zip(&delta.patches) {
                assert_eq!(a.mask, b.mask);
            }
            if s.pending() == 0 && delta.deferred == 0 && reference.deferred == 0 {
                break;
            }
        }
        assert!(delta.geometry == reference.geometry);
    }
    assert!(transferred[1] < transferred[0]);
}

#[test]
#[cfg(feature = "me-lab")]
fn local_stitch_is_byte_exact_after_edits_and_origin_changes() {
    use crate::edit::Edits;
    for (d, r) in [(256, 4), (512, 6), (1024, 6), (2048, 8)] {
        let t = Terrain::islands(73);
        let mut s = Stream::new(t, r, 8 << 20);
        let mut a = Horizon::new(d);
        let mut b = Horizon::new(d);
        b.exact_delta = true;
        b.perimeter = true;
        let mut edits = Edits::default();
        for key in [[0, 0], [-1, 0], [0, -1], [0, -1], [6, -4], [-4, 7]] {
            let k = [key[0] + r, key[1]];
            edits.set(t, [16 * k[0] + 15, 80, 16 * k[1]], 10);
            s.dirty(k);
            s.focus(key, [0., -1.], [0., -1.]);
            let mut frame = 0;
            while s.pending() > 0 || a.deferred > 0 {
                for _ in 0..if frame % 19 == 0 { 48 } else { 8 } {
                    if s.step_with(&edits).is_some() && frame % 19 != 0 {
                        break;
                    }
                }
                frame += 1;
                a.sync(&s, |_| {});
                b.sync(&s, |_| {});
                assert!(a.skirts == b.skirts);
                let edge = |e: &Edge| (e.x, e.z, e.end);
                assert!(a.edges.iter().map(edge).eq(b.edges.iter().map(edge)));
                assert_eq!((a.fallback, a.changes), (b.fallback, b.changes));
                assert!(a
                    .patches
                    .iter()
                    .zip(&b.patches)
                    .all(|(x, y)| x.mask == y.mask));
            }
        }
    }
}

#[test]
#[cfg(feature = "me-lab")]
fn deferred_perimeter_matches_every_missing_key_in_order() {
    let mut s = Stream::new(Terrain::islands(91), 6, 8 << 20);
    let mut a = Horizon::new(2048);
    let mut b = Horizon::new(2048);
    a.async_guard = true;
    b.async_guard = true;
    b.perimeter = true;
    let mut x = Vec::new();
    let mut y = Vec::new();
    for k in [
        [0, 0],
        [-1, 0],
        [-5, 4],
        [-8, 4],
        [-9, 0],
        [-9, -1],
        [-12, -5],
        [25, -9],
        [-210, 80],
        [1, 0],
    ] {
        s.focus(k, [1., 0.], [1., 0.]);
        a.sync(&s, |_| {});
        b.sync(&s, |_| {});
        assert_eq!((a.deferred, a.updates), (b.deferred, b.updates));
        assert!(a.geometry == b.geometry);
        for j in [k, [k[0] + 4, k[1] - 4], [k[0] - 9, k[1] + 12]] {
            a.missing(j, &mut x);
            b.missing(j, &mut y);
            assert_eq!(x, y);
        }
    }
}
