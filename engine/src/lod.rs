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
#[cfg_attr(feature = "splice-align", repr(align(4)))]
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
impl Patch {
    /// Bound displacement between two height interpolants of the same patch.
    /// For the current 480x272 projection f=210.8px. A point in the visible
    /// cone has transverse/depth <= 1.31, so f*(1+1.31) < 512. Colour and
    /// fog interpolation have no such bound. Only for the LOD experiment.
    pub fn small_relief(&self, view: &Mat, x: i32, z: i32) -> bool {
        if self.mask != 0 {
            return false;
        }
        let [lo, hi] = self.heights.map(|h| h as f32);
        let nearest = -view[3][2]
            - view[0][2] * (x as f32 + if view[0][2] > 0. { 64. } else { 0. })
            - view[2][2] * (z as f32 + if view[2][2] > 0. { 64. } else { 0. })
            - view[1][2] * if view[1][2] > 0. { hi } else { lo };
        nearest >= 128. && 512. * (hi - lo) <= 2. * nearest
    }
}
#[test]
fn relief_limit_uses_nearest_depth_and_preserves_holes() {
    let mut p = Patch {
        heights: [21, 22],
        ..Default::default()
    };
    let m = crate::camera::view([0., 200., 0.], 0., 0.);
    assert!(!p.small_relief(&m, 0, -319));
    assert!(p.small_relief(&m, 0, -320));
    p.heights = [21, 23];
    assert!(!p.small_relief(&m, 0, -320));
    p.mask = 1;
    assert!(!p.small_relief(&m, 0, -1000));
    p.mask = 0;
    p.heights = [22, 22];
    assert!(!p.small_relief(&m, 0, -191));
    for pitch in [-1.45, -0.44, 0.72] {
        for yaw in [-2., 0., 1., 3.12] {
            let m = crate::camera::view([4., 200., 9.], yaw, pitch);
            p.heights = [24, 25];
            for x in (-576..576).step_by(64) {
                for z in (-576..576).step_by(64) {
                    if p.small_relief(&m, x, z) {
                        for u in [x, x + 64] {
                            for v in [z, z + 64] {
                                for y in [24., 25.] {
                                    let depth = -(m[0][2] * u as f32
                                        + m[1][2] * y
                                        + m[2][2] * v as f32
                                        + m[3][2]);
                                    assert!(depth >= 255.99);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
// The PSP build of memmove steps by one byte. Keep whole vertices
// aligned and read each source before writing a potentially overlapping
// destination. Sources to the right of their destinations move first.
#[cfg(any(test, feature = "splice-pack"))]
#[inline(never)]
fn move_seam(vertices: &mut [FarVertex], a: usize, b: usize, dest: usize) {
    #[cfg(not(feature = "splice-wide"))]
    vertices.copy_within(a..b, dest);
    #[cfg(feature = "splice-wide")]
    {
        // Each seam consists of complete quads. A move by whole quads
        // cannot overlap within one assignment. Keep the scalar path for
        // arbitrary ranges and for the comparison build.
        #[cfg(feature = "splice-quads")]
        if (a | b | dest) & 3 == 0 {
            let (quads, _) = vertices.as_chunks_mut::<4>();
            move_wide(quads, a / 4, b / 4, dest / 4);
            return;
        }
        move_wide(vertices, a, b, dest);
    }
}

#[cfg(feature = "splice-wide")]
#[inline(always)]
fn move_wide<T: Copy>(data: &mut [T], a: usize, b: usize, dest: usize) {
    if dest < a {
        for i in 0..b - a {
            data[dest + i] = data[a + i];
        }
    } else {
        for i in (0..b - a).rev() {
            data[dest + i] = data[a + i];
        }
    }
}

#[cfg(all(test, feature = "splice-quads"))]
#[test]
fn whole_quad_moves_leave_tail_and_both_sides_intact() {
    let source: [FarVertex; 263] = core::array::from_fn(|i| FarVertex {
        color: i as u16,
        xyz: [i as i16, -(i as i16), i as i16 * 2],
    });
    for (a, b, dest) in [
        (4, 260, 0),
        (0, 256, 4),
        (8, 248, 16),
        (32, 112, 176),
        (1, 260, 4),
    ] {
        let mut actual = source;
        let mut reference = source;
        reference.copy_within(a..b, dest);
        move_seam(&mut actual, a, b, dest);
        assert_eq!(actual, reference);
    }
}

#[test]
fn packed_moves_allow_overlaps_and_preserve_ge_layout() {
    assert_eq!(size_of::<FarVertex>(), 8);
    assert_eq!(
        core::mem::align_of::<FarVertex>(),
        if cfg!(feature = "splice-align") { 4 } else { 2 }
    );
    assert_eq!(core::mem::offset_of!(FarVertex, xyz), 2);
    let source: [FarVertex; 16] = core::array::from_fn(|i| FarVertex {
        color: i as u16 * 401,
        xyz: [i as i16, i as i16 - 4, -(i as i16)],
    });
    for n in 0..=source.len() {
        for a in 0..=source.len() - n {
            for dest in 0..=source.len() - n {
                let mut actual = source;
                move_seam(&mut actual, a, a + n, dest);
                let mut expected = source;
                expected[dest..dest + n].copy_from_slice(&source[a..a + n]);
                assert_eq!(actual, expected);
            }
        }
    }
}

// At most one published owner and its four neighbours. All positions
// refer to the original sorted edge list and the original vertex buffer.
#[cfg(any(test, feature = "splice-pack"))]
#[derive(Clone, Copy, Default)]
struct SeamEdit {
    slot: usize,
    pos: usize,
    from: usize,
    to: usize,
    src: usize,
    len: usize,
    x: i16,
    z: i16,
}

#[cfg(any(test, feature = "splice-pack"))]
impl Horizon {
    pub fn enable_packing(&mut self) {
        assert!(self.last.is_none());
        let work = self.replacement.as_mut().unwrap();
        // With n present neighbours, 4-n new sides and at most 3n old
        // sides remain open. Each side emits at most 16 quads.
        work.reserve_exact(12 * 16 * 4);
        self.pack_seams = true;
    }

    fn pack_edits(&mut self, edits: &mut [SeamEdit], work: &[FarVertex]) {
        // A missing owner may be inserted at the start of another change.
        // Sorting by the ring slot preserves their reference drawing order.
        edits.sort_unstable_by_key(|e| e.slot);
        let mut spans = [(0, 0, 0); 6];
        let (mut read, mut write) = (0, 0);
        for (span, e) in spans.iter_mut().zip(edits.iter()) {
            *span = (read, e.from, write);
            write += e.from - read + e.len;
            read = e.to;
        }
        let old = self.skirts.len();
        spans[edits.len()] = (read, old, write);
        let spans = &spans[..=edits.len()];
        let size = write + old - read;
        if size > old {
            self.skirts.resize(size, FarVertex::default());
        }

        // Sources and destinations are individually ordered and disjoint.
        // Move shrinking gaps from the left, growing gaps from the right.
        // Earlier rightward sources end before the current destination,
        // and later ones start beyond the end of the current source.
        for &(a, b, dest) in spans {
            if dest < a && a < b {
                move_seam(&mut self.skirts, a, b, dest);
            }
        }
        for &(a, b, dest) in spans.iter().rev() {
            if dest > a && a < b {
                move_seam(&mut self.skirts, a, b, dest);
            }
        }
        self.skirts.truncate(size);
        // Install replacements after every live source has been consumed.
        // Change edge indices back to front to preserve earlier positions.
        for (e, &(_, _, end)) in edits.iter().zip(&spans[1..]).rev() {
            self.skirts[end - e.len..end].copy_from_slice(&work[e.src..e.src + e.len]);
            let old = e.to - e.from;
            if e.len == 0 {
                self.edges.remove(e.pos);
            } else if old == 0 {
                self.edges.insert(
                    e.pos,
                    Edge {
                        x: e.x,
                        z: e.z,
                        end: e.from,
                    },
                );
            }
            if e.len != old {
                for edge in &mut self.edges[e.pos..] {
                    edge.end = edge.end - old + e.len;
                }
            }
        }
    }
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
type Samples = [(i16, u16); 81];
struct Guard {
    valid: bool,
    key: Key,
    terrain: Terrain,
    nodes: Samples,
    heights: [i16; 2],
}
fn grid(t: Terrain, k: Key, step: i32, nodes: &mut Samples) -> [i16; 2] {
    let (mut low, mut high) = (i16::MAX, 0);
    for v in 0..=64 / step {
        for u in 0..=64 / step {
            let node = sample(t, k[0] * 64 + u * step, k[1] * 64 + v * step);
            low = low.min(node.0);
            high = high.max(node.0);
            nodes[(v * 9 + u) as usize] = node;
        }
    }
    [low, high]
}
/// One shared row-major grid per patch. Tile runs retain exactly the
/// triangle order of the unshared 4-corner quads, even around holes.
pub struct SharedGrid {
    pub triangles: Vec<u16>,
    unique: [[u8; 16]; 16],
}
impl SharedGrid {
    fn new(n: usize, strip: &mut [u16]) -> Self {
        let index = |vertex: usize| {
            let cell = vertex / 4;
            let tile = cell / (n * n);
            let x = tile % 4 * n + cell % n + (vertex & 1);
            let z = tile / 4 * n + cell / n % n + (vertex / 2 & 1);
            (z * (4 * n + 1) + x) as u16
        };
        for v in strip {
            *v = index(*v as usize);
        }
        let mut grid = Self {
            triangles: (0..16 * n * n)
                .flat_map(|q| [0, 1, 2, 2, 1, 3].map(|i| index(q * 4 + i)))
                .collect(),
            unique: [[0; 16]; 16],
        };
        // Count referenced vertices per draw, not index fetches. A vertex
        // shared by two separate submissions counts once in each.
        for first in 0..16 {
            let mut touched = [false; 81];
            let mut count = 0;
            for tile in first..16 {
                for &i in &grid.triangles[tile * 6 * n * n..(tile + 1) * 6 * n * n] {
                    if !touched[i as usize] {
                        count += 1;
                        touched[i as usize] = true;
                    }
                }
                grid.unique[first][tile] = count;
            }
        }
        grid
    }
    pub fn run(&self, first: usize, len: usize) -> (&[u16], usize) {
        let size = self.triangles.len() / 16;
        (
            &self.triangles[first * size..(first + len) * size],
            self.unique[first][first + len - 1] as usize,
        )
    }
}

// One word per world row, with a zero border around the largest
// 17-by-17 detail square. Ring neighbors across an outer edge must
// never count as adjacent chunks.
#[cfg(any(test, feature = "splice-rows"))]
struct SeamRows {
    bits: [u32; 19],
    origin: Key,
}

#[cfg(any(test, feature = "splice-rows"))]
impl SeamRows {
    fn new(stream: &Stream) -> Self {
        debug_assert!((1..=8).contains(&stream.radius));
        let mut bits = [0u32; 19];
        let origin = stream.center.map(|v| v - 9);
        for slot in &stream.slots {
            if let Some([x, z]) = slot.key {
                bits[(z - origin[1]) as usize] |= 1 << (x - origin[0]);
            }
        }
        Self { bits, origin }
    }

    fn sides(&self, [x, z]: Key) -> u8 {
        let bit = 1u32 << (x - self.origin[0]);
        let row = (z - self.origin[1]) as usize;
        let left = self.bits[row] << 1;
        let right = self.bits[row] >> 1;
        let north = self.bits[row - 1];
        let south = self.bits[row + 1];
        if left & right & north & south & bit != 0 {
            return 0;
        }
        u8::from(left & bit == 0)
            | (u8::from(right & bit == 0) << 1)
            | (u8::from(north & bit == 0) << 2)
            | (u8::from(south & bit == 0) << 3)
    }
}

pub struct Horizon {
    pub grid: Option<alloc::boxed::Box<SharedGrid>>,
    stride: usize,
    #[cfg(any(test, feature = "splice-xz"))]
    keep_axes: bool,
    prepared: Option<alloc::boxed::Box<Guard>>,
    #[cfg(any(test, feature = "splice-prefix"))]
    upcoming: [Option<alloc::boxed::Box<Guard>>; 2],
    pub predictions: u32,
    pub reused: u32,
    group: usize,
    rolling: bool,
    lattice: bool,
    #[cfg(any(test, feature = "splice-lattice"))]
    skip_submerged: bool,
    #[cfg(any(test, feature = "splice-columns"))]
    columns: bool,
    #[cfg(any(test, feature = "splice-perimeter"))]
    trim_edges: bool,
    #[cfg(any(test, feature = "splice-strips"))]
    new_strips: bool,
    border: bool,
    tile_edges: bool,
    #[cfg(any(test, feature = "splice-slopes"))]
    linear_edges: bool,
    terrain: Option<Terrain>,
    pub shared_samples: u32,
    incremental: bool,
    segments: Vec<Segment>,
    origin: Key,
    guard: Vec<Key>,
    #[cfg(any(test, feature = "fringe"))]
    ordered_guard: bool,
    #[cfg(any(test, feature = "footprint"))]
    local_masks: bool,
    pub distance: i32,
    pub patches: Vec<Patch>,
    pub geometry: Vec<FarVertex>,
    pub strip: Vec<u16>,
    pub fan: Vec<u16>,
    water: Vec<bool>,
    pub skirts: Vec<FarVertex>,
    edges: Vec<Edge>,
    #[cfg(any(test, feature = "splice"))]
    replacement: Option<Vec<FarVertex>>,
    #[cfg(any(test, feature = "splice-rows"))]
    row_seams: bool,
    #[cfg(any(test, feature = "splice-pack"))]
    pack_seams: bool,
    #[cfg(any(test, feature = "splice-scroll"))]
    spare_edges: Option<Vec<Edge>>,
    #[cfg(any(test, feature = "splice-scroll"))]
    retire_missing: bool,
    #[cfg(any(test, feature = "splice-arrival"))]
    allow_arrival: bool,
    pub count: usize,
    pub changes: u32,
    pub fallback: usize,
    pub updates: u32,
    pub deferred: usize,
    radius: i32,
    step: i32,
    anchor: Key,
    last: Option<(Key, u32)>,
    focus_epoch: u32,
}
fn sample(t: Terrain, x: i32, z: i32) -> (i16, u16) {
    lit(t.ground(x, z), || t.ground(x + 5, z + 3).surface())
}
fn lit(c: crate::terrain::Column, other: impl FnOnce() -> i32) -> (i16, u16) {
    let m = c.visible();
    let light = if c.ground as i32 <= SEA {
        3
    } else {
        let other = other();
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
/// Prepare a fresh standard horizon one row at a time. An incomplete
/// horizon is never visible to the renderer, even if joining is cancelled.
#[derive(Default)]
pub struct HorizonLoad {
    pending: Option<(Terrain, Key, i32, Horizon)>,
}
impl HorizonLoad {
    pub fn next_row(
        &mut self,
        stream: &Stream,
        mut upload: impl FnMut(&[FarVertex]),
    ) -> Option<Horizon> {
        let t = stream.terrain;
        let anchor = stream.center.map(|c| c.div_euclid(4));
        if self
            .pending
            .as_ref()
            .is_none_or(|(terrain, base, _, _)| (*terrain, *base) != (t, anchor))
        {
            self.pending = None;
            self.pending = Some((t, anchor, 0, Horizon::new(512)));
        }
        let (_, _, row, h) = self.pending.as_mut()?;
        let z = anchor[1] - h.radius + *row;
        for x in anchor[0] - h.radius..=anchor[0] + h.radius {
            let k = [x, z];
            let i = h.patch_index(k);
            h.rebuild(t, k, i);
            upload(h.patch(i));
        }
        *row += 1;
        if *row <= 2 * h.radius {
            return None;
        }
        let (_, _, _, mut h) = self.pending.take()?;
        // The freshly built keys already match. Only masks and seams
        // depend on the final set of resident detail meshes.
        h.sync(stream, upload);
        Some(h)
    }
}

#[test]
fn initial_horizon_can_pause_without_exposing_partial_geometry() {
    let mut load = HorizonLoad::default();
    let mut stream = Stream::new(Terrain::classic(7), 6, 8 << 20);
    stream.focus([1, 1], [0., -1.], [0.; 2]);
    for _ in 0..6 {
        assert!(load.next_row(&stream, |_| {}).is_none());
    }
    for center in [[1, 1], [-4, -9], [4_999_999, -4_999_999]] {
        stream = Stream::new(Terrain::islands(7), 6, 8 << 20);
        stream.focus(center, [0., -1.], [0.; 2]);
        let mut actual = Vec::new();
        for _ in 0..18 {
            stream.preload_batch(&Default::default(), 3, |_, _| {});
            let row = load.next_row(&stream, |v| actual.extend_from_slice(v));
            assert!(row.is_none());
        }
        let built = load
            .next_row(&stream, |v| actual.extend_from_slice(v))
            .unwrap();
        let mut full = Horizon::new(512);
        let mut expected = Vec::new();
        full.sync(&stream, |v| expected.extend_from_slice(v));
        assert_eq!(actual.len(), expected.len());
        assert!(
            actual == expected && built.geometry == full.geometry && built.skirts == full.skirts
        );
        assert_eq!(built.fallback, full.fallback);
        for (a, b) in built.patches.iter().zip(&full.patches) {
            assert_eq!((a.key, a.mask, a.heights), (b.key, b.mask, b.heights));
        }
        // Change anchors halfway through the next preload.
        for _ in 0..7 {
            assert!(load.next_row(&stream, |_| {}).is_none());
        }
    }
}

impl Horizon {
    pub fn new(distance: i32) -> Self {
        Self::build(distance, false)
    }
    /// Select the compact update path before the first sync.
    #[cfg(any(test, feature = "splice"))]
    pub fn enable_splice(&mut self) {
        assert!(self.last.is_none() && !self.incremental && self.group == 0);
        self.replacement = Some(Vec::with_capacity(4 * 16 * 4));
    }
    #[cfg(any(test, feature = "splice-rows"))]
    pub fn enable_seam_rows(&mut self) {
        assert!(self.last.is_none() && self.replacement.is_some());
        self.row_seams = true;
    }
    #[cfg(any(test, feature = "splice-rows"))]
    pub fn enable_tile_edges(&mut self) {
        assert!(self.last.is_none() && self.row_seams && self.grid.is_none());
        self.tile_edges = true;
    }
    #[cfg(any(test, feature = "splice-slopes"))]
    pub fn enable_linear_edges(&mut self) {
        assert!(self.last.is_none() && self.tile_edges);
        self.linear_edges = true;
    }
    /// Remember the pending outer patches in standard scan order.
    #[cfg(any(test, feature = "fringe"))]
    pub fn enable_fringe(&mut self) {
        assert!(self.last.is_none() && !self.incremental);
        self.ordered_guard = true;
        // A turn during a previous refresh can leave all four sides pending.
        self.guard.reserve_exact(8 * self.radius as usize);
    }
    #[cfg(any(test, feature = "footprint"))]
    pub fn enable_footprint(&mut self) {
        assert!(self.last.is_none() && !self.incremental);
        self.local_masks = true;
    }
    pub fn shared_grid(distance: i32) -> Self {
        Self::build(distance, true)
    }
    fn build(distance: i32, shared: bool) -> Self {
        assert!(matches!(distance, 256 | 512 | 1024));
        let radius = distance / 64 + 1;
        let step = if distance == 1024 { 16 } else { 8 };
        let len = ((radius * 2 + 1).pow(2)) as usize;
        let count = ((16 / step) * (16 / step) * 4) as usize;
        let n = (16 / step) as usize;
        let mut strip = strip_indices(n);
        let grid = shared.then(|| alloc::boxed::Box::new(SharedGrid::new(n, &mut strip)));
        let stride = if shared {
            (4 * n + 1).pow(2)
        } else {
            16 * count
        };
        Self {
            grid,
            stride,
            #[cfg(any(test, feature = "splice-xz"))]
            keep_axes: false,
            prepared: None,
            #[cfg(any(test, feature = "splice-prefix"))]
            upcoming: [None, None],
            predictions: 0,
            reused: 0,
            group: 0,
            rolling: false,
            lattice: false,
            #[cfg(any(test, feature = "splice-lattice"))]
            skip_submerged: false,
            #[cfg(any(test, feature = "splice-columns"))]
            columns: false,
            #[cfg(any(test, feature = "splice-perimeter"))]
            trim_edges: false,
            #[cfg(any(test, feature = "splice-strips"))]
            new_strips: false,
            border: false,
            tile_edges: false,
            #[cfg(any(test, feature = "splice-slopes"))]
            linear_edges: false,
            terrain: None,
            shared_samples: 0,
            incremental: false,
            segments: Vec::new(),
            origin: [0, 0],
            guard: Vec::new(),
            #[cfg(any(test, feature = "fringe"))]
            ordered_guard: false,
            #[cfg(any(test, feature = "footprint"))]
            local_masks: false,
            distance,
            radius,
            deferred: 0,
            step,
            count,
            patches: vec![Patch::default(); len],
            geometry: vec![FarVertex::default(); len * stride],
            fan: Vec::new(),
            water: Vec::new(),
            strip,
            skirts: Vec::with_capacity(8192),
            edges: Vec::with_capacity(80),
            #[cfg(any(test, feature = "splice"))]
            replacement: None,
            #[cfg(any(test, feature = "splice-rows"))]
            row_seams: false,
            #[cfg(any(test, feature = "splice-pack"))]
            pack_seams: false,
            #[cfg(any(test, feature = "splice-scroll"))]
            spare_edges: None,
            #[cfg(any(test, feature = "splice-scroll"))]
            retire_missing: false,
            #[cfg(any(test, feature = "splice-arrival"))]
            allow_arrival: false,
            changes: 0,
            fallback: 0,
            updates: 0,
            anchor: [i32::MAX; 2],
            last: None,
            focus_epoch: 0,
        }
    }
    /// Keep every shared edge sample. A full flat patch needs only one
    /// interior vertex, regardless of the level of detail of its neighbours.
    pub fn simplify_water(&mut self) {
        assert!(
            self.last.is_none() && self.group == 0 && self.fan.is_empty() && self.grid.is_none()
        );
        self.water.resize(self.patches.len(), false);
        let n = 16 / self.step;
        let w = n * 4;
        let index = |x: i32, z: i32| {
            let (u, v) = (x.min(w - 1), z.min(w - 1));
            let cell = (v / n * 4 + u / n) * n * n + v % n * n + u % n;
            (cell * 4 + x - u + 2 * (z - v)) as u16
        };
        self.fan.reserve_exact((4 * w + 2) as usize);
        self.fan.push(index(w / 2, w / 2));
        for (x, z, dx, dz) in [(0, 0, 1, 0), (w, 0, 0, 1), (w, w, -1, 0), (0, w, 0, -1)] {
            for j in 0..w {
                self.fan.push(index(x + j * dx, z + j * dz));
            }
        }
        self.fan.push(self.fan[1]);
    }
    pub fn flat_water(&self, i: usize) -> bool {
        self.patches[i].mask == 0 && self.water.get(i) == Some(&true)
    }
    pub fn bytes(&self) -> usize {
        #[cfg(not(any(test, feature = "splice")))]
        let scratch = 0;
        #[cfg(any(test, feature = "splice"))]
        let scratch = self.replacement.as_ref().map_or(0, Vec::capacity) * size_of::<FarVertex>();
        #[cfg(any(test, feature = "splice-scroll"))]
        let scratch =
            scratch + self.spare_edges.as_ref().map_or(0, Vec::capacity) * size_of::<Edge>();
        #[cfg(any(test, feature = "splice-prefix"))]
        let scratch = scratch + self.upcoming.iter().flatten().count() * size_of::<Guard>();
        usize::from(self.prepared.is_some()) * size_of::<Guard>()
            + (self.geometry.capacity() + self.skirts.capacity()) * size_of::<FarVertex>()
            + self.patches.capacity() * size_of::<Patch>()
            + (self.strip.capacity() + self.fan.capacity()) * 2
            + self
                .grid
                .as_ref()
                .map_or(0, |g| size_of::<SharedGrid>() + 2 * g.triangles.capacity())
            + self.water.capacity()
            + self.edges.capacity() * size_of::<Edge>()
            + scratch
            + self.guard.capacity() * size_of::<Key>()
            + self.segments.capacity() * size_of::<Segment>()
            + self
                .segments
                .iter()
                .map(|b| b.data.capacity() * size_of::<FarVertex>())
                .sum::<usize>()
    }
    pub fn patch(&self, i: usize) -> &[FarVertex] {
        &self.geometry[i * self.stride..(i + 1) * self.stride]
    }
    // The near edge is always inside the resident grid, even with radius 8
    // at 256 m. Read the first vertex of the cell starting at this grid node.
    fn node_height(&self, x: i32, z: i32) -> i32 {
        let [a, b] = [x, z].map(|c| c.div_euclid(64));
        let side = 2 * self.radius + 1;
        let i = (b.rem_euclid(side) * side + a.rem_euclid(side)) as usize;
        debug_assert_eq!(self.patches[i].key, Some([a, b]));
        let [u, v] = [x, z].map(|c| c.rem_euclid(64));
        if self.grid.is_some() {
            let index = (v / self.step) * (64 / self.step + 1) + (u / self.step);
            return self.patch(i)[index as usize].xyz[1] as i32;
        }
        let tile = v / 16 * 4 + u / 16;
        let cell = v % 16 / self.step * (16 / self.step) + u % 16 / self.step;
        self.patch(i)[tile as usize * self.count + cell as usize * 4].xyz[1] as i32
    }
    /// Prepare only CPU samples for the next outer guard patch. No address in
    /// this scratch space is ever passed to the GE. A direction change can
    /// invalidate the prediction before publication.
    pub fn prepare_guard(&mut self, terrain: Terrain) {
        let Some(&key) = self.guard.last() else {
            return;
        };
        self.prepare_key(terrain, key);
    }

    /// A 16 m crossing can occur while the previous 64 m strip is still
    /// being drained. Move the next queued sample ahead only near that crossing.
    #[cfg(any(test, feature = "splice-columns"))]
    pub fn prepare_crossing(&mut self, t: Terrain, p: crate::simulation::Player) {
        self.crossing_in(t, p, 2. * crate::simulation::DT);
    }

    /// Limit lookahead to one tick when the two axes cross in quick succession.
    /// This may avoid preparing a sample on the first axis's scroll frame.
    #[cfg(any(test, feature = "splice-columns"))]
    pub fn predict_next_tick(&mut self, t: Terrain, p: crate::simulation::Player) {
        if self.deferred > 0 {
            self.crossing_in(t, p, crate::simulation::DT);
        } else {
            self.anticipate_in(t, p, crate::simulation::DT);
        }
    }

    #[cfg(any(test, feature = "splice-columns"))]
    fn crossing_in(&mut self, t: Terrain, p: crate::simulation::Player, seconds: f32) {
        if self.terrain == Some(t)
            && self.deferred > 0
            && [0, 2].into_iter().any(|a| {
                let next = p.pos[a] + p.velocity[a] * seconds;
                !(0.0..16.0).contains(&next)
            })
        {
            self.prepare_guard(t);
        }
    }

    /// Anticipate just the first outer patch of a 64 m crossing. Only a
    /// fully populated ring can use the first-strip shortcut. Leave rotations,
    /// edits, visibility, publication and all GE storage to the normal sync.
    #[cfg(any(test, feature = "splice-columns"))]
    pub fn anticipate(&mut self, t: Terrain, p: crate::simulation::Player) {
        self.anticipate_in(t, p, 2. * crate::simulation::DT);
    }

    #[cfg(any(test, feature = "splice-columns"))]
    fn anticipate_in(&mut self, t: Terrain, p: crate::simulation::Player, seconds: f32) {
        if let Some((key, _)) = self.first_strip(t, p, seconds) {
            self.prepare_key(t, key);
        }
    }

    /// Use up to two idle frames before the usual one-tick prediction.
    /// An outer strip is consumed in scan order. Prepare the third patch
    /// three ticks ahead, the second two ticks ahead and then the first.
    /// Never remove a queued patch or write geometry before the normal sync.
    #[cfg(any(test, feature = "splice-prefix"))]
    pub fn predict_strip(&mut self, t: Terrain, p: crate::simulation::Player) {
        use crate::simulation::DT;
        if self.deferred != 0 {
            self.predict_next_tick(t, p);
            return;
        }
        for offset in 0..=2 {
            if let Some(first) = self.first_strip(t, p, (offset + 1) as f32 * DT) {
                self.prepare_strip_key(t, first, offset);
                break;
            }
        }
    }

    /// Try the same three keys in consumption order, starting two ticks
    /// earlier. When the player turns, take the nearest crossing on the
    /// new path. Only a single patch may be sampled per call.
    #[cfg(any(test, feature = "splice-prefix"))]
    pub fn predict_early(&mut self, t: Terrain, p: crate::simulation::Player) {
        use crate::simulation::DT;
        if self.deferred != 0 {
            self.predict_next_tick(t, p);
            return;
        }
        let Some(far) = self.first_strip(t, p, 5. * DT) else {
            return;
        };
        let first = (1..5)
            .find_map(|n| self.first_strip(t, p, n as f32 * DT))
            .unwrap_or(far);
        let before = self.predictions;
        for offset in 0..=2 {
            self.prepare_strip_key(t, first, offset);
            if self.predictions != before {
                break;
            }
        }
    }

    #[cfg(any(test, feature = "splice-prefix"))]
    fn prepare_strip_key(&mut self, t: Terrain, (mut key, axis): (Key, usize), offset: usize) {
        if offset == 0 {
            self.prepare_key(t, key);
        } else {
            key[axis] += offset as i32;
            let slot = offset - 1;
            core::mem::swap(&mut self.prepared, &mut self.upcoming[slot]);
            self.prepare_key(t, key);
            core::mem::swap(&mut self.prepared, &mut self.upcoming[slot]);
        }
    }

    #[cfg(any(test, feature = "splice-columns"))]
    fn first_strip(
        &self,
        t: Terrain,
        p: crate::simulation::Player,
        seconds: f32,
    ) -> Option<(Key, usize)> {
        if self.deferred != 0
            || self.terrain != Some(t)
            || !self.columns
            || p.base.map(|c| c.div_euclid(4)) != self.anchor
        {
            return None;
        }
        let mut next = self.anchor;
        for (i, axis) in [(0, 0), (1, 2)] {
            // Work in local space so a sub-metre movement near LIMIT survives.
            let local = (p.base[i].rem_euclid(4) * 16) as f32 + p.pos[axis];
            let future = local + p.velocity[axis] * seconds;
            if future < 0. {
                next[i] -= 1;
            }
            if future >= 64. {
                next[i] += 1;
            }
        }
        if next == self.anchor {
            return None;
        }
        let [x, z] = next;
        let r = self.radius;
        // A new northern row precedes either side strip. When moving
        // south diagonally, the side strip starts above the new bottom row.
        Some(if z < self.anchor[1] {
            ([x - r, z - r], 0)
        } else if x != self.anchor[0] {
            ([x + (x - self.anchor[0]) * r, z - r], 1)
        } else {
            ([x - r, z + r], 0)
        })
    }

    #[cfg(any(test, feature = "splice-prefix"))]
    fn upcoming_slot(&self, t: Terrain, k: Key) -> Option<usize> {
        self.upcoming.iter().position(|slot| {
            slot.as_ref()
                .is_some_and(|p| p.valid && p.key == k && p.terrain == t)
        })
    }

    fn prepare_key(&mut self, terrain: Terrain, key: Key) {
        #[cfg(any(test, feature = "splice-prefix"))]
        if self.upcoming_slot(terrain, key).is_some() {
            return;
        }
        if self
            .prepared
            .as_ref()
            .is_some_and(|p| p.valid && p.key == key && p.terrain == terrain)
        {
            return;
        }
        let mut prep = self.prepared.take().unwrap_or_else(|| {
            alloc::boxed::Box::new(Guard {
                valid: true,
                key,
                terrain,
                nodes: [(0, 0); 81],
                heights: [0; 2],
            })
        });
        prep.valid = true;
        prep.key = key;
        prep.terrain = terrain;
        prep.heights = if self.lattice {
            self.lattice_grid(terrain, key, &mut prep.nodes)
        } else {
            grid(terrain, key, self.step, &mut prep.nodes)
        };
        self.prepared = Some(prep);
        self.predictions += 1;
    }
    // A patch stores each square in chunk-major order. Recover one copy
    // of a grid vertex, including the far edges of the last chunk.
    fn corner<const N: usize>(patch: &[FarVertex], x: usize, z: usize) -> (i16, u16) {
        let u = x.min(4 * N - 1);
        let v = z.min(4 * N - 1);
        let tile = v / N * 4 + u / N;
        let square = tile * N * N + v % N * N + u % N;
        let vertex = patch[square * 4 + (x - u) + 2 * (z - v)];
        (vertex.xyz[1], vertex.color)
    }
    // Reuse only already published neighbours with exact world coordinates.
    // Both height and colour depend solely on the seed, generator and world
    // sample position. No live vertex or per-patch cache is modified here.
    fn border_grid<const N: usize>(
        &self,
        t: Terrain,
        [x, z]: Key,
        nodes: &mut Samples,
    ) -> ([i16; 2], u32) {
        let w = 4 * N;
        let step = 16 / N as i32;
        self.copy_edges::<N>([x, z], nodes);
        let (mut low, mut high, mut shared) = (i16::MAX, 0, 0);
        for v in 0..=w {
            for u in 0..=w {
                let node = &mut nodes[v * 9 + u];
                // Heights include one block and are always positive.
                if node.0 == 0 {
                    *node = sample(t, x * 64 + u as i32 * step, z * 64 + v as i32 * step);
                } else {
                    shared += 1;
                }
                low = low.min(node.0);
                high = high.max(node.0);
            }
        }
        ([low, high], shared)
    }

    #[inline]
    fn copy_edges<const N: usize>(&self, [x, z]: Key, nodes: &mut Samples) -> ([i32; 4], [i16; 2]) {
        let w = 4 * N;
        let mut trim = [0; 4];
        let (mut low, mut high) = (i16::MAX, 0);
        for (edge, key) in [[x - 1, z], [x + 1, z], [x, z - 1], [x, z + 1]]
            .into_iter()
            .enumerate()
        {
            let i = self.patch_index(key);
            if self.patches[i].key != Some(key) {
                continue;
            }
            let patch = self.patch(i);
            for n in 0..=w {
                let (at, u, v) = match edge {
                    0 => (n * 9, w, n),
                    1 => (n * 9 + w, 0, n),
                    2 => (n, n, w),
                    _ => (w * 9 + n, n, 0),
                };
                nodes[at] = Self::corner::<N>(patch, u, v);
                low = low.min(nodes[at].0);
                high = high.max(nodes[at].0);
            }
            trim[edge] = 1;
        }
        (trim, [low, high])
    }

    #[cfg(any(test, feature = "splice-perimeter"))]
    pub fn enable_perimeter(&mut self) {
        assert!(self.last.is_none() && self.columns && self.grid.is_none());
        self.trim_edges = true;
    }
    #[cfg(any(test, feature = "splice-lattice"))]
    pub fn enable_patch_sampling(&mut self, skip_submerged: bool) {
        assert!(self.last.is_none() && self.retire_missing);
        self.lattice = true;
        self.skip_submerged = skip_submerged;
    }

    #[cfg(any(test, feature = "splice-columns"))]
    pub fn enable_columns(&mut self) {
        assert!(self.last.is_none() && self.skip_submerged && self.ordered_guard);
        self.columns = true;
    }

    #[cfg(any(test, feature = "splice-strips"))]
    pub fn enable_strips(&mut self) {
        assert!(self.last.is_none() && self.columns && self.ordered_guard);
        self.new_strips = true;
    }

    // A private prediction and a synchronous miss must use the same
    // sampling rules and pay for the same number of noise evaluations.
    #[inline]
    fn lattice_grid(&self, t: Terrain, k: Key, nodes: &mut Samples) -> [i16; 2] {
        let step = self.step;
        #[cfg(any(test, feature = "splice-perimeter"))]
        if self.trim_edges && self.terrain == Some(t) {
            let (trim, [mut low, mut high]) = if step == 8 {
                self.copy_edges::<2>(k, nodes)
            } else {
                self.copy_edges::<1>(k, nodes)
            };
            t.patch_rect(k, step, trim, |i, a, b| {
                let node = lit(a, || b.unwrap().surface());
                low = low.min(node.0);
                high = high.max(node.0);
                nodes[i] = node;
            });
            return [low, high];
        }
        let (mut low, mut high) = (i16::MAX, 0);
        let visit = |i: usize, a, b: Option<crate::terrain::Column>| {
            let node = lit(a, || b.unwrap().surface());
            low = low.min(node.0);
            high = high.max(node.0);
            nodes[i] = node;
        };
        #[cfg(any(test, feature = "splice-lattice"))]
        let skip = self.skip_submerged;
        #[cfg(not(any(test, feature = "splice-lattice")))]
        let skip = false;
        #[cfg(any(test, feature = "splice-columns"))]
        if self.columns {
            t.patch_columns(k, step, visit);
            return [low, high];
        }
        if skip {
            t.patch_samples::<true>(k, step, visit);
        } else {
            t.patch_samples::<false>(k, step, visit);
        }
        [low, high]
    }

    /// The ungrouped patch is positioned by its model matrix. Its local
    /// X and Z coordinates stay fixed across reassignments of a ring slot.
    #[cfg(any(test, feature = "splice-xz"))]
    pub fn keep_local_axes(&mut self) {
        assert!(self.last.is_none() && self.group == 0 && self.grid.is_none());
        self.keep_axes = true;
    }

    #[cfg(any(test, feature = "splice-xz"))]
    fn refresh_samples(vertices: &mut [FarVertex], nodes: &Samples, step: i32) {
        // Expand the 9- or 5-wide grid in the same chunk, cell and corner
        // order as a cold build. Both grids have a row pitch of 9 samples.
        const fn indices<const LEN: usize>(n: usize) -> [u8; LEN] {
            let mut map = [0; LEN];
            let mut i = 0;
            while i < LEN {
                let chunk = i / (4 * n * n);
                let x = (chunk % 4) * n + (i / 4) % n + (i & 1);
                let z = (chunk / 4) * n + (i / (4 * n)) % n + ((i / 2) & 1);
                map[i] = (9 * z + x) as u8;
                i += 1;
            }
            map
        }
        const NEAR: [u8; 256] = indices(2);
        const FAR: [u8; 64] = indices(1);
        let map: &[u8] = if step == 8 { &NEAR } else { &FAR };
        debug_assert_eq!(vertices.len(), map.len());
        for (vertex, &index) in vertices.iter_mut().zip(map) {
            let (height, color) = nodes[index as usize];
            vertex.xyz[1] = height;
            vertex.color = color;
        }
    }

    fn rebuild(&mut self, t: Terrain, k: Key, i: usize) {
        let mut nodes = [(0i16, 0u16); 81];
        let step = self.step;
        let n = 16 / step;
        #[cfg(any(test, feature = "splice-prefix"))]
        if let Some(slot) = self.upcoming_slot(t, k) {
            core::mem::swap(&mut self.prepared, &mut self.upcoming[slot]);
        }
        let [low, high] = if let Some(cache) = self
            .prepared
            .as_mut()
            .filter(|p| p.valid && p.key == k && p.terrain == t)
        {
            cache.valid = false;
            self.reused += 1;
            nodes.copy_from_slice(&cache.nodes);
            cache.heights
        } else if self.border && self.terrain == Some(t) {
            let (bounds, shared) = if step == 8 {
                self.border_grid::<2>(t, k, &mut nodes)
            } else {
                self.border_grid::<1>(t, k, &mut nodes)
            };
            self.shared_samples = self.shared_samples.wrapping_add(shared);
            bounds
        } else if self.lattice {
            self.lattice_grid(t, k, &mut nodes)
        } else {
            grid(t, k, step, &mut nodes)
        };
        let offset = if self.group == 0 {
            [0; 2]
        } else {
            k.map(|x| x.rem_euclid(16) * 64)
        };
        let mut out = i * self.stride;
        #[cfg(any(test, feature = "splice-xz"))]
        let refresh = self.keep_axes && self.group == 0 && self.patches[i].key.is_some();
        #[cfg(not(any(test, feature = "splice-xz")))]
        let refresh = false;
        if refresh {
            #[cfg(any(test, feature = "splice-xz"))]
            Self::refresh_samples(&mut self.geometry[out..out + self.stride], &nodes, step);
        } else if self.grid.is_some() {
            for z in 0..=n * 4 {
                for x in 0..=n * 4 {
                    let (y, color) = nodes[(z * 9 + x) as usize];
                    self.geometry[out] = FarVertex {
                        color,
                        xyz: [(x * step * 16) as i16, y, (z * step * 16) as i16],
                    };
                    out += 1;
                }
            }
        } else {
            for j in 0..16 {
                for dz in 0..n {
                    for dx in 0..n {
                        for a in 0..4 {
                            let x = j % 4 * n + dx + (a & 1);
                            let z = j / 4 * n + dz + (a >> 1);
                            let (y, color) = nodes[(z * 9 + x) as usize];
                            self.geometry[out] = FarVertex {
                                color,
                                xyz: [
                                    ((x * step + offset[0]) * 16) as i16,
                                    y,
                                    ((z * step + offset[1]) * 16) as i16,
                                ],
                            };
                            out += 1;
                        }
                    }
                }
            }
        }
        if !self.fan.is_empty() {
            let sea = ((SEA + 1) * 16) as i16;
            let blue = rgb565(shade(crate::terrain::WATER, 3));
            self.water[i] = low == sea
                && high == sea
                && (0..=n * 4).all(|z| (0..=n * 4).all(|x| nodes[(z * 9 + x) as usize].1 == blue));
        }
        self.patches[i] = Patch {
            key: Some(k),
            heights: [(low / 16) as u8, (high / 16) as u8],
            mask: 0,
        };
        self.updates += 1;
    }
    /// Tile islands of 16x16 patches share an immutable quantization origin.
    /// Every coordinate is in 0..=16384 and remains valid when the ring scrolls.
    pub fn group(&mut self, batch: bool) {
        assert!(self.last.is_none() && self.grid.is_none());
        self.group = if batch { 8 } else { 1 };
        let len = self.strip.len();
        for part in 1..self.group {
            let shift = (part * 16 * self.count) as u16;
            self.strip.push(*self.strip.last().unwrap());
            self.strip.push(shift);
            for i in 0..len {
                self.strip.push(self.strip[i] + shift);
            }
        }
    }
    pub fn strip_for(&self, run: usize) -> &[u16] {
        let stride = (self.strip.len() + 2) / self.group.max(1);
        &self.strip[..run * stride - 2]
    }
    pub fn ranges(
        &self,
        center: Key,
        cull: bool,
        frustum: &Frustum,
        mut draw: impl FnMut(Key, &[FarVertex], usize),
    ) {
        let mut i = 0;
        let visible = |p: &Patch| {
            let [a, b] = p.key.unwrap();
            p.mask != u16::MAX
                && (!cull
                    || frustum.intersects(
                        a * 64 - center[0] * 16,
                        b * 64 - center[1] * 16,
                        64,
                        p.heights,
                    ))
        };
        let base = |p: &Patch| p.key.unwrap().map(|v| v.div_euclid(16) * 1024);
        while i < self.patches.len() {
            let p = &self.patches[i];
            if !visible(p) {
                i += 1;
                continue;
            }
            let origin = base(p);
            let shift = [origin[0] - center[0] * 16, origin[1] - center[1] * 16];
            if p.mask == 0 {
                let mut n = 1;
                while n < self.group && i + n < self.patches.len() {
                    let q = &self.patches[i + n];
                    if q.mask != 0 || base(q) != origin || !visible(q) {
                        break;
                    }
                    n += 1;
                }
                let stride = 16 * self.count;
                draw(shift, &self.geometry[i * stride..(i + n) * stride], n);
                i += n;
            } else {
                let mut bits = !p.mask;
                while bits != 0 {
                    let begin = bits.trailing_zeros() as usize;
                    let len = (bits >> begin).trailing_ones() as usize;
                    draw(
                        shift,
                        &self.patch(i)[begin * self.count..(begin + len) * self.count],
                        0,
                    );
                    bits &= !((((1u32 << len) - 1) << begin) as u16);
                }
                i += 1;
            }
        }
    }
    pub fn tile_edges(distance: i32, terrain: Terrain) -> Self {
        Self {
            tile_edges: true,
            ..Self::border(distance, terrain)
        }
    }
    pub fn border(distance: i32, terrain: Terrain) -> Self {
        Self {
            border: true,
            terrain: Some(terrain),
            ..Self::rolling(distance)
        }
    }
    pub fn lattice(distance: i32) -> Self {
        Self {
            lattice: true,
            ..Self::rolling(distance)
        }
    }
    pub fn rolling(distance: i32) -> Self {
        Self {
            rolling: true,
            ..Self::cached(distance)
        }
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
    // The far tile behind the near chunk remains resident when its
    // visibility bit is masked. Its last quad already owns the endpoint,
    // including edges on the next patch. No adjacent lookup is needed.
    fn edge_heights(&self, [x, z]: Key, side: usize) -> [i32; 3] {
        let key = [x.div_euclid(4), z.div_euclid(4)];
        let i = self.patch_index(key);
        debug_assert_eq!(self.patches[i].key, Some(key));
        let tile = (z.rem_euclid(4) * 4 + x.rem_euclid(4)) as usize;
        let v = &self.patch(i)[tile * self.count..][..self.count];
        let h = |j: usize| v[j].xyz[1] as i32;
        // Each quad orders its corners by x, then z. The step is
        // 8 m (four quads per tile) or 16 m (one quad per tile).
        if self.step == 8 {
            match side {
                0 => [h(0), h(2), h(10)],
                1 => [h(5), h(7), h(15)],
                2 => [h(0), h(1), h(5)],
                _ => [h(10), h(11), h(15)],
            }
        } else {
            match side {
                0 => [h(0), h(2), 0],
                1 => [h(1), h(3), 0],
                2 => [h(0), h(1), 0],
                _ => [h(2), h(3), 0],
            }
        }
    }
    // Patch heights use sixteenths of a metre. At 8 and 16 m spacing
    // the per-metre increment is exact even on a descending slope.
    #[cfg(any(test, feature = "splice-slopes"))]
    fn stitch_line(
        &self,
        slot: &crate::stream::Slot,
        center: Key,
        side: usize,
        out: &mut Vec<FarVertex>,
    ) {
        let key = slot.key.unwrap();
        let h = self.edge_heights(key, side);
        let mut pos = [(key[0] - center[0]) * 256, (key[1] - center[1]) * 256];
        if side & 1 != 0 {
            pos[side / 2] += 256;
        }
        let along = 1 - side / 2;
        for (j, run) in slot.rim[side].chunks_exact(self.step as usize).enumerate() {
            let mut height = h[j];
            debug_assert_eq!((h[j + 1] - height) % self.step, 0);
            let slope = (h[j + 1] - height) / self.step;
            for &(ground, material) in run {
                let a = pos;
                pos[along] += 16;
                let b = pos;
                let top = i32::from(ground) * 16;
                let bottom = height;
                height += slope;
                if bottom == top && height == top {
                    continue;
                }
                let color = rgb565(shade(material, 1));
                let corner = |[x, z]: [i32; 2], y: i32| FarVertex {
                    color,
                    xyz: [x as i16, y as i16, z as i16],
                };
                out.extend_from_slice(&[
                    corner(a, top),
                    corner(b, top),
                    corner(a, bottom),
                    corner(b, height),
                ]);
            }
        }
    }
    fn stitch(&self, stream: &Stream, center: Key, i: usize, open: u8, out: &mut Vec<FarVertex>) {
        let slot = &stream.slots[i];
        let [x, z] = slot.key.unwrap();
        for (side, (dx, dz)) in [(-1, 0), (1, 0), (0, -1), (0, 1)].into_iter().enumerate() {
            if open & (1 << side) == 0 {
                continue;
            }
            #[cfg(any(test, feature = "splice-slopes"))]
            if self.linear_edges {
                self.stitch_line(slot, center, side, out);
                continue;
            }
            let edge = [x * 16 + dx.max(0) * 16, z * 16 + dz.max(0) * 16];
            let along = [dz.abs(), dx.abs()];
            let point = |i: i32| [edge[0] + i * along[0], edge[1] + i * along[1]];
            let [mut h0, mut h1, last] = if self.tile_edges {
                self.edge_heights([x, z], side)
            } else {
                [0; 3]
            };
            for i in 0..16 {
                if i % self.step == 0 {
                    if !self.tile_edges {
                        let [a, b] = point(i);
                        let [c, d] = point(i + self.step);
                        h0 = self.node_height(a, b);
                        h1 = self.node_height(c, d);
                    } else if i != 0 {
                        h0 = h1;
                        h1 = last;
                    }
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
    fn patch_index(&self, [a, b]: Key) -> usize {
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
    /// Evict only the outgoing strips of the old near square. The interior and
    /// the old and new edge vertices are independent of the camera origin.
    fn scroll(&mut self, s: &Stream, prev: Key, upload: &mut impl FnMut(&[FarVertex])) {
        let r = s.radius;
        for z in prev[1] - r..=prev[1] + r {
            let (lo, hi) = if z.abs_diff(s.center[1]) > r as u32 {
                (prev[0] - r, prev[0] + r)
            } else if prev[0] < s.center[0] {
                (prev[0] - r, s.center[0] - r - 1)
            } else {
                (s.center[0] + r + 1, prev[0] + r)
            };
            for x in lo..=hi {
                let i = s.index([x, z]);
                if self.segments[i].owner != Some([x, z]) {
                    continue;
                }
                let patch = self.patch_index([x.div_euclid(4), z.div_euclid(4)]);
                self.patches[patch].mask &= !(1 << (x.rem_euclid(4) + 4 * z.rem_euclid(4)));
                self.changes += 1;
                self.fallback += 1;
                let b = &mut self.segments[i];
                b.owner = None;
                b.open = 0;
                b.data.clear();
                for k in [[x - 1, z], [x + 1, z], [x, z - 1], [x, z + 1]] {
                    if s.has(k) {
                        self.refresh(s, s.index(k), false, upload);
                    }
                }
            }
        }
    }
    /// Trade the previous packed seam allocation for a second output buffer.
    /// Call before the first sync, after enabling packed single publications.
    #[cfg(any(test, feature = "splice-scroll"))]
    pub fn enable_scroll_reuse(&mut self, retire_missing: bool) {
        assert!(self.last.is_none() && self.pack_seams);
        let work = self.replacement.as_mut().unwrap();
        work.reserve_exact(self.skirts.capacity());
        self.spare_edges = Some(Vec::with_capacity(self.edges.capacity()));
        self.retire_missing = retire_missing;
    }

    /// A single publication at a crossing changes the rim of at most one
    /// owner. Its four neighbours may have lost an opening to that owner.
    #[cfg(any(test, feature = "splice-arrival"))]
    pub fn enable_arrival(&mut self) {
        assert!(self.last.is_none() && self.retire_missing);
        self.allow_arrival = true;
    }

    // Each missing slot either stayed empty or
    // lost its old owner. Invert the ring index in the *previous* square
    // to find that owner, including when several focus calls intervened.
    #[cfg(any(test, feature = "splice-scroll"))]
    fn retire_masks(&mut self, s: &Stream, prev: Key, arrival: Option<Key>) {
        let side = 2 * s.radius + 1;
        let [x0, z0] = prev.map(|v| v - s.radius);
        for (i, slot) in s.slots.iter().enumerate() {
            let replacing = arrival.is_some() && i == s.last_slot;
            if slot.key.is_some() && !replacing {
                continue;
            }
            let x = x0 + (i as i32 % side - x0).rem_euclid(side);
            let z = z0 + (i as i32 / side - z0).rem_euclid(side);
            // Same-key edits keep their previous coverage. A newly filled
            // hole at this key is marked below, after all evictions.
            if replacing && arrival == Some([x, z]) {
                continue;
            }
            let k = [x.div_euclid(4), z.div_euclid(4)];
            let patch = self.patch_index(k);
            debug_assert_eq!(self.patches[patch].key, Some(k));
            let mask = &mut self.patches[patch].mask;
            let bit = 1 << (x.rem_euclid(4) + 4 * z.rem_euclid(4));
            if *mask & bit != 0 {
                *mask &= !bit;
                self.fallback += 1;
                self.changes += 1;
            }
        }
        if let Some([x, z]) = arrival {
            let k = [x.div_euclid(4), z.div_euclid(4)];
            let patch = self.patch_index(k);
            debug_assert_eq!(self.patches[patch].key, Some(k));
            let mask = &mut self.patches[patch].mask;
            let bit = 1 << (x.rem_euclid(4) + 4 * z.rem_euclid(4));
            if *mask & bit == 0 {
                *mask |= bit;
                self.fallback -= 1;
                self.changes += 1;
            }
        }
    }

    #[cfg(any(test, feature = "splice-scroll"))]
    fn reuse_scroll(&mut self, s: &Stream, prev: Key, arrival: Option<Key>) {
        let mut out = self.replacement.take().unwrap();
        let mut edges = self.spare_edges.take().unwrap();
        out.clear();
        edges.clear();
        let [dx, dz] = [0, 1].map(|a| ((prev[a] - s.center[a]) * 256) as i16);

        // Apart from the optional publication, focus can only remove owners.
        // Surviving keys keep their slots and rims. An opening is new exactly
        // when the old patch mask still contains its missing neighbour.
        let mut old = self
            .edges
            .iter()
            .scan(0, |start, e| {
                let slot = s.index([prev[0] + i32::from(e.x) / 16, prev[1] + i32::from(e.z) / 16]);
                let range = *start..e.end;
                *start = e.end;
                Some((slot, range))
            })
            .peekable();
        // Reuse the same zero-bordered rows as the full pass. Always
        // rebuild the bits from the new owners, including the arrival.
        #[cfg(any(test, feature = "splice-rows"))]
        let rows = self.row_seams.then(|| SeamRows::new(s));
        for (i, slot) in s.slots.iter().enumerate() {
            let Some([x, z]) = slot.key else { continue };
            #[cfg(any(test, feature = "splice-rows"))]
            let open = rows
                .as_ref()
                .map_or_else(|| Self::sides(s, [x, z]), |r| r.sides([x, z]));
            #[cfg(not(any(test, feature = "splice-rows")))]
            let open = Self::sides(s, [x, z]);
            if open == 0 {
                continue;
            }
            while old.next_if(|(j, _)| *j < i).is_some() {}
            let original = old.next_if(|(j, _)| *j == i);
            let touches = arrival.is_some_and(|[a, b]| x.abs_diff(a) + z.abs_diff(b) <= 1);
            let changed = touches
                || [[x - 1, z], [x + 1, z], [x, z - 1], [x, z + 1]]
                    .into_iter()
                    .enumerate()
                    .any(|(side, [a, b])| {
                        if open & (1 << side) == 0 {
                            return false;
                        }
                        let k = [a.div_euclid(4), b.div_euclid(4)];
                        let patch = &self.patches[self.patch_index(k)];
                        debug_assert_eq!(patch.key, Some(k));
                        patch.mask & (1 << (a.rem_euclid(4) + 4 * b.rem_euclid(4))) != 0
                    });
            let start = out.len();
            if changed {
                self.stitch(s, s.center, i, open, &mut out);
            } else if let Some((_, range)) = original {
                // Preserve GE coordinates and ordering exactly. A flat edge
                // without any height difference has no previous range.
                out.extend(self.skirts[range].iter().map(|v| FarVertex {
                    color: v.color,
                    xyz: [v.xyz[0] + dx, v.xyz[1], v.xyz[2] + dz],
                }));
            }
            if out.len() != start {
                edges.push(Edge {
                    x: ((x - s.center[0]) * 16) as i16,
                    z: ((z - s.center[1]) * 16) as i16,
                    end: out.len(),
                });
            }
        }
        self.replacement = Some(core::mem::replace(&mut self.skirts, out));
        self.spare_edges = Some(core::mem::replace(&mut self.edges, edges));
    }

    // Keep the reference renderer's single ordered buffer and model matrix.
    // Each edge is contiguous and indexed by the owner's ring slot. Only a new
    // owner can change neighboring openings. A replacement only changes itself.
    #[cfg(any(test, feature = "splice"))]
    fn splice_tile(&mut self, s: &Stream, upload: &mut impl FnMut(&[FarVertex])) {
        let [x, z] = s.slots[s.last_slot].key.unwrap();
        let pi = self.patch_index([x.div_euclid(4), z.div_euclid(4)]);
        let bit = 1 << (x.rem_euclid(4) + 4 * z.rem_euclid(4));
        let added = self.patches[pi].mask & bit == 0;
        if added {
            self.patches[pi].mask |= bit;
            self.fallback -= 1;
            self.changes += 1;
        }
        let mut work = self.replacement.take().unwrap();
        #[cfg(any(test, feature = "splice-pack"))]
        let mut edits = [SeamEdit::default(); 5];
        #[cfg(any(test, feature = "splice-pack"))]
        let mut used = 0;
        #[cfg(any(test, feature = "splice-pack"))]
        let pack = self.pack_seams;
        #[cfg(not(any(test, feature = "splice-pack")))]
        let pack = false;
        work.clear();
        let capacity = self.skirts.capacity();
        let mut first = usize::MAX;
        let mut last = 0;
        for key in [[x, z], [x - 1, z], [x + 1, z], [x, z - 1], [x, z + 1]] {
            if key != [x, z] && (!added || !s.has(key)) {
                continue;
            }
            let slot = s.index(key);
            let sides = Self::sides(s, key);
            if !added && sides == 0 {
                break;
            }
            let found = self.edges.binary_search_by_key(&slot, |edge| {
                s.index([
                    s.center[0] + i32::from(edge.x) / 16,
                    s.center[1] + i32::from(edge.z) / 16,
                ])
            });
            let pos = found.unwrap_or_else(|at| at);
            let start = if pos == 0 { 0 } else { self.edges[pos - 1].end };
            let end = if found.is_ok() {
                self.edges[pos].end
            } else {
                start
            };
            if !pack {
                work.clear();
            }
            let src = work.len();
            if sides != 0 {
                self.stitch(s, s.center, slot, sides, &mut work);
            }
            if self.skirts[start..end] == work[src..] {
                continue;
            }
            let old = end - start;
            let count = work.len() - src;
            first = first.min(start);
            #[cfg(any(test, feature = "splice-pack"))]
            if pack {
                edits[used] = SeamEdit {
                    slot,
                    pos,
                    from: start,
                    to: end,
                    src,
                    len: count,
                    x: ((key[0] - s.center[0]) * 16) as i16,
                    z: ((key[1] - s.center[1]) * 16) as i16,
                };
                used += 1;
                last = if old == count {
                    last.max(end)
                } else {
                    usize::MAX
                };
                continue;
            }
            if count == old {
                self.skirts[start..end].copy_from_slice(&work);
                last = last.max(end);
                continue;
            }
            self.skirts.splice(start..end, work.iter().copied());
            last = usize::MAX;
            if count == 0 {
                self.edges.remove(pos);
            } else if found.is_err() {
                self.edges.insert(
                    pos,
                    Edge {
                        x: ((key[0] - s.center[0]) * 16) as i16,
                        z: ((key[1] - s.center[1]) * 16) as i16,
                        end: start,
                    },
                );
            }
            for edge in &mut self.edges[pos..] {
                edge.end = edge.end - old + count;
            }
        }
        #[cfg(any(test, feature = "splice-pack"))]
        if used > 0 {
            self.pack_edits(&mut edits[..used], &work);
        }
        self.replacement = Some(work);
        // A growth can relocate the allocation. Flush it in full in that
        // case, otherwise preserve the unmodified prefix, even after removal.
        if capacity != self.skirts.capacity() {
            upload(&self.skirts);
        } else if first < self.skirts.len() {
            upload(&self.skirts[first..last.min(self.skirts.len())]);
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
    /// Reuse only complete, natural 512 m geometry. Call after the old
    /// frame retires. A successful restore still needs a sync before draw:
    /// equal center and generation counts do not imply equal voxel rims.
    pub fn retain_standard(&mut self, stream: &Stream) -> bool {
        if self.distance != 512
            || self.incremental
            || self.grid.is_some()
            || self.group != 0
            || !self.water.is_empty()
            || self.deferred != 0
            || self.last.is_none()
            || self.terrain != Some(stream.terrain)
            || self.anchor != stream.center.map(|c| c.div_euclid(4))
        {
            return false;
        }
        let [x, z] = self.anchor;
        for b in z - self.radius..=z + self.radius {
            for a in x - self.radius..=x + self.radius {
                let k = [a, b];
                if self.patches[self.patch_index(k)].key != Some(k) {
                    return false;
                }
            }
        }
        self.last = None;
        true
    }
    #[inline]
    fn update_masks(&mut self, stream: &Stream, _old: Option<(Key, u32)>) {
        // The first sync, including after a retained island, has no
        // reliable previous centre. Clear any old masks with a full scan.
        #[cfg(any(test, feature = "footprint"))]
        if let Some((previous, _)) = _old.filter(|_| self.local_masks) {
            return self.update_footprint(stream, previous);
        }
        let center = stream.center;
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
    }

    /// The largest near square is 17 by 17 chunks. For every offset of
    /// its centre it fits exactly inside the middle 5 by 5 far patches.
    #[cfg(any(test, feature = "footprint"))]
    fn update_footprint(&mut self, s: &Stream, previous: Key) {
        debug_assert!((1..=8).contains(&s.radius));
        let prev = previous.map(|v| v.div_euclid(4));
        let [a, b] = self.anchor;
        if prev != self.anchor {
            // A jump may already have recycled an old slot. Only clear
            // a mask that still belongs to the departing world patch.
            for z in prev[1] - 2..=prev[1] + 2 {
                for x in prev[0] - 2..=prev[0] + 2 {
                    if x.abs_diff(a) <= 2 && z.abs_diff(b) <= 2 {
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
        let mut masks = [0u16; 25];
        let mut missing = 0;
        for slot in &s.slots {
            if let Some([x, z]) = slot.key {
                let u = (x - (a - 2) * 4) as usize;
                let v = (z - (b - 2) * 4) as usize;
                masks[5 * (v / 4) + u / 4] |= 1 << (4 * (v % 4) + u % 4);
            } else {
                missing += 1;
            }
        }
        self.fallback = missing;
        for (j, mask) in masks.into_iter().enumerate() {
            let key = [a - 2 + (j % 5) as i32, b - 2 + (j / 5) as i32];
            let i = self.patch_index(key);
            let p = &mut self.patches[i];
            debug_assert_eq!(p.key, Some(key));
            self.changes += (p.mask ^ mask).count_ones();
            p.mask = mask;
        }
    }

    pub fn sync(&mut self, stream: &Stream, mut upload: impl FnMut(&[FarVertex])) {
        if self.terrain.is_some_and(|t| t != stream.terrain) {
            self.patches.fill(Patch::default());
            self.anchor = [i32::MAX; 2];
            self.last = None;
        }
        self.terrain = Some(stream.terrain);
        // A single scroll accounts for one outgoing strip per axis.
        // On multiple moves the final center can hide other evictions,
        // even when a single new mesh was published in the meantime.
        if stream.focus_epoch.wrapping_sub(self.focus_epoch) > 1 {
            self.last = None;
        }
        self.focus_epoch = stream.focus_epoch;
        let tag = (stream.center, stream.stats.generated);
        let changed = self.last != Some(tag);
        if !changed && self.deferred == 0 {
            return;
        }
        let old = self.last;
        self.last = Some(tag);
        // A stationary edit can change the detail mesh and its lighting
        // without changing any input to the coverage masks or skirts.
        // Prove this for every publication since the last sync, including
        // batches. Never bypass a pending guard, arrival or restored view.
        #[cfg(feature = "static-rim")]
        if !self.incremental
            && self.deferred == 0
            && old.is_some_and(|(center, n)| {
                center == tag.0 && tag.1.wrapping_sub(n) <= u32::from(stream.unchanged_rims)
            })
        {
            return;
        }
        let center = stream.center;
        let anchor = center.map(|c| c.div_euclid(4));
        let r = self.radius;
        #[cfg(any(test, feature = "fringe"))]
        let queue = self.incremental || self.ordered_guard;
        #[cfg(not(any(test, feature = "fringe")))]
        let queue = self.incremental;
        if queue && anchor == self.anchor && self.deferred != 0 {
            if let Some(k) = self.guard.pop() {
                let i = self.patch_index(k);
                self.rebuild(stream.terrain, k, i);
                upload(self.patch(i));
            }
            self.deferred = self.guard.len();
        } else if anchor != self.anchor || self.deferred > 0 {
            // Defer only the outer 64 m guard band. Never postpone visible patches.
            let cold = (0..2).any(|i| self.anchor[i].abs_diff(anchor[i]) > 1);
            let previous = self.anchor;
            let stripes = self.rolling && !cold && self.deferred == 0;
            #[cfg(any(test, feature = "splice-strips"))]
            let complete = self.new_strips && !cold && self.deferred == 0;
            self.guard.clear();
            self.deferred = 0;
            let mut budget = 1i32;
            self.anchor = anchor;
            let side = 2 * r + 1;
            for z in anchor[1] - r..=anchor[1] + r {
                let xs = anchor[0] - r..=anchor[0] + r;
                // Preserve scan order, even at diagonal corners. In a
                // complete ring every overlapping slot already has its key.
                // A reversal while a queue is pending still needs a full scan.
                #[cfg(any(test, feature = "splice-strips"))]
                let xs = if complete && z.abs_diff(previous[1]) <= r as u32 {
                    if anchor[0] == previous[0] {
                        continue;
                    }
                    let x = anchor[0] + (anchor[0] - previous[0]) * r;
                    x..=x
                } else {
                    xs
                };
                for x in xs {
                    if stripes
                        && x.abs_diff(previous[0]) <= r as u32
                        && z.abs_diff(previous[1]) <= r as u32
                    {
                        continue;
                    }
                    let i = (z.rem_euclid(side) * side + x.rem_euclid(side)) as usize;
                    if self.patches[i].key != Some([x, z]) {
                        if !cold
                            && budget <= 0
                            && (x - anchor[0]).abs().max((z - anchor[1]).abs()) == r
                        {
                            if queue {
                                self.guard.push([x, z]);
                            }
                            self.deferred += 1;
                            continue;
                        }
                        budget -= 1;
                        self.rebuild(stream.terrain, [x, z], i);
                        upload(self.patch(i));
                    }
                }
            }
            // pop() must visit the same first missing patch as a new scan.
            // Incremental renderers keep their original reverse ordering.
            #[cfg(any(test, feature = "fringe"))]
            if self.ordered_guard {
                self.guard.reverse();
            }
        }
        if !changed {
            return;
        }
        #[cfg(any(test, feature = "splice"))]
        if self.replacement.is_some()
            && old.is_some_and(|(last, n)| last == center && tag.1.wrapping_sub(n) == 1)
        {
            self.splice_tile(stream, &mut upload);
            return;
        }
        if let Some((last, n)) = old.filter(|(last, n)| {
            self.rolling
                && tag.1.wrapping_sub(*n) <= 1
                && (0..2).all(|i| {
                    last[i].abs_diff(center[i]) <= 1 && self.origin[i].abs_diff(center[i]) <= 96
                })
        }) {
            if last != center {
                self.scroll(stream, last, &mut upload);
            }
            if n != tag.1 {
                self.publish_tile(stream, &mut upload);
            }
            return;
        }
        if self.incremental && old.is_some_and(|(last, n)| last == center && n + 1 == tag.1) {
            self.publish_tile(stream, &mut upload);
            return;
        }
        #[cfg(any(test, feature = "splice-arrival"))]
        let arrivals = self.allow_arrival;
        #[cfg(all(feature = "splice-scroll", not(any(test, feature = "splice-arrival"))))]
        let arrivals = false;
        #[cfg(any(test, feature = "splice-scroll"))]
        if let Some((prev, n)) = old.filter(|(prev, n)| {
            self.spare_edges.is_some()
                && (tag.1 == *n || (arrivals && tag.1.wrapping_sub(*n) == 1 && *prev != center))
                && (0..2).all(|a| prev[a].abs_diff(center[a]) <= 1)
        }) {
            // Read the prior coverage before updating it. Guard band writes
            // above are disjoint from the ring and its immediate neighbours.
            // A pre-scroll publication can itself have been evicted.
            let arrival = if n == tag.1 {
                None
            } else {
                stream.slots[stream.last_slot].key
            };
            self.reuse_scroll(stream, prev, arrival);
            if self.retire_missing {
                self.retire_masks(stream, prev, arrival);
            } else {
                self.update_masks(stream, old);
            }
            upload(&self.skirts);
            return;
        }
        self.update_masks(stream, old);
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
        #[cfg(any(test, feature = "splice-rows"))]
        let rows = self.row_seams.then(|| SeamRows::new(stream));
        for (_slot_id, slot) in stream.slots.iter().enumerate() {
            let Some([x, z]) = slot.key else { continue };
            let scan = || (stream.index([x, z]), Self::sides(stream, [x, z]));
            #[cfg(any(test, feature = "splice-rows"))]
            let (index, open) = if let Some(map) = &rows {
                let sides = map.sides([x, z]);
                if sides == 0 {
                    continue;
                }
                (_slot_id, sides)
            } else {
                scan()
            };
            #[cfg(not(any(test, feature = "splice-rows")))]
            let (index, open) = scan();
            let start = self.skirts.len();
            let mut buffer = core::mem::take(&mut self.skirts);
            self.stitch(stream, center, index, open, &mut buffer);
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

/// Sphere enclosing the entire horizontal draw cylinder. Account for
/// altitude before culling, so looking down never reduces horizontal range.
pub struct Distance {
    eye: [f32; 3],
    squared: f32,
}
impl Distance {
    pub fn new(eye: [f32; 3], far: f32) -> Self {
        let vertical = eye[1]
            .abs()
            .max((eye[1] - crate::terrain::HEIGHT as f32).abs());
        Self {
            eye,
            squared: far * far + vertical * vertical + 1.0,
        }
    }
    pub fn includes(&self, x: i32, z: i32, height: [u8; 2]) -> bool {
        let dx = self.eye[0] - self.eye[0].clamp(x as f32, (x + 64) as f32);
        let dz = self.eye[2] - self.eye[2].clamp(z as f32, (z + 64) as f32);
        let dy = self.eye[1] - self.eye[1].clamp(height[0] as f32, height[1] as f32);
        dx * dx + dz * dz + dy * dy <= self.squared
    }
}

#[test]
fn altitude_cannot_reduce_horizontal_range() {
    for y in [-1., 30., 200., 384.] {
        for far in [256., 512., 1024.] {
            for eye in [[0., y, 0.], [15.9, y, 8.5]] {
                let test = Distance::new(eye, far);
                for a in -18..=18 {
                    for b in -18..=18 {
                        let (x, z) = (a * 64, b * 64);
                        for [u, v] in [
                            [x, z],
                            [x + 64, z],
                            [x, z + 64],
                            [x + 64, z + 64],
                            [x + 32, z + 32],
                        ] {
                            let (dx, dz) = (u as f32 - eye[0], v as f32 - eye[2]);
                            if dx * dx + dz * dz <= far * far {
                                for h in [0, 22, 64, 96] {
                                    assert!(test.includes(x, z, [h, h]));
                                }
                            }
                        }
                    }
                }
                assert!(!test.includes(1408, 1408, [30, 40]));
                assert!(test.includes(far as i32, 0, [0, 96]));
            }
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
    /// A vertical stack has the same horizontal support point for all its
    /// sections. Each plane can remove only a prefix or a suffix of the stack.
    /// Preserve the multiply/add order and margin of intersects at each cut.
    pub fn sections(&self, x: i32, z: i32, height: u8) -> u8 {
        self.section_mask::<false>(x, z, height).0
    }
    /// Return visible sections and the subset of planes that can clip them.
    pub fn window(&self, x: i32, z: i32, height: u8) -> (u8, u8) {
        self.section_mask::<true>(x, z, height)
    }
    fn section_mask<const CUT: bool>(&self, x: i32, z: i32, height: u8) -> (u8, u8) {
        let mut cuts = 0;
        debug_assert!(height <= 96 && height % 16 == 0);
        if height == 0 {
            return (0, 0);
        }
        let mut first = 0u8;
        let mut end = height / 16;
        for (plane, &[a, b, c, d, k]) in self.0.iter().enumerate() {
            let x = a * x as f32;
            let z = c * z as f32;
            let outside = |i: u8| x + b * (16 * i) as f32 + z + d + k * 16. < -0.1;
            if b < 0. {
                if outside(first) {
                    return (0, 0);
                }
                while end > first + 1 && outside(end - 1) {
                    end -= 1;
                }
            } else {
                if outside(end) {
                    return (0, 0);
                }
                while end > first + 1 && outside(first + 1) {
                    first += 1;
                }
            }
            if CUT {
                // Lowest possible support among remaining sections.
                // If even subtracting a full section on the steepest
                // axis cannot clip, this plane cannot shorten any run.
                let section = if b < 0. { end - 1 } else { first };
                let min = x + b * (16 * section) as f32 + z + d + (b.max(0.) + k) * 16. + 0.25;
                if min < 16. * a.abs().max(b.abs()).max(c.abs()) {
                    cuts |= 1 << plane;
                }
            }
        }
        ((1u8 << end) - (1u8 << first), cuts)
    }
    /// Local plane coordinates that could still touch the frustum in
    /// this section. For each axis maximize the other two independently.
    /// One extra quarter metre protects near-tangencies and GE rounding.
    pub fn plane_limits(&self, x: i32, z: i32, section: usize) -> [[f32; 2]; 3] {
        self.limits::<false>(x, z, section, 63)
    }
    pub fn window_limits(&self, x: i32, z: i32, section: usize, mask: u8) -> [[f32; 2]; 3] {
        self.limits::<true>(x, z, section, mask)
    }
    fn limits<const SKIP: bool>(&self, x: i32, z: i32, section: usize, mask: u8) -> [[f32; 2]; 3] {
        let y = (section * 16) as f32;
        let mut limits = [[0f32, 16.]; 3];
        for (plane, &[a, b, c, d, k]) in self.0.iter().enumerate() {
            if SKIP && mask & (1 << plane) == 0 {
                continue;
            }
            let max = a * x as f32 + b * y + c * z as f32 + d + (b.max(0.) + k) * 16. + 0.25;
            for (l, coeff) in limits.iter_mut().zip([a, b, c]) {
                if coeff > 0. && 16. * coeff > max {
                    l[0] = l[0].max(16. - max / coeff);
                } else if coeff < 0. && -16. * coeff > max {
                    l[1] = l[1].min(-max / coeff);
                }
            }
        }
        limits[1][0] += y;
        limits[1][1] += y;
        limits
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
fn vertical_cut_matches_each_section_including_grazing_planes() {
    for altitude in [0., 15.999, 16., 40., 90., 200., 384.] {
        for yaw in [0., -1.57, 0.77, 2.34] {
            for pitch in [-1.5, -0.78, 0., 0.75, 1.51] {
                let view = crate::camera::view([15.999, altitude, 0.01], yaw, pitch);
                let f = Frustum::new(&view, 512.);
                for a in -8..=8 {
                    for b in -8..=8 {
                        let (x, z) = (16 * a, 16 * b);
                        assert_eq!(f.sections(x, z, 0), 0);
                        let mut mask = 0;
                        for i in 0..6 {
                            let y = i * 16;
                            if f.intersects(x, z, 16, [y, y + 16]) {
                                mask |= 1 << i;
                            }
                            assert_eq!(f.sections(x, z, y + 16), mask);
                        }
                    }
                }
            }
        }
    }
}
#[cfg(feature = "static-rim")]
#[test]
fn skip_only_unbroken_runs_of_stationary_edits_with_identical_rims() {
    use crate::edit::Edits;
    let t = Terrain::islands(7);
    let center = [-3, -1];
    let mut s = Stream::new(t, 1, 8 << 20);
    let focus = |s: &mut Stream, k| s.focus(k, [0., 1.], [0.; 2]);
    focus(&mut s, center);
    let mut edits = Edits::default();
    s.preload_batch(&edits, usize::MAX, |_, _| {});
    let mut h = Horizon::new(512);
    let check = |h: &mut Horizon, s: &Stream, refresh| {
        let mut uploaded = false;
        h.sync(s, |_| uploaded = true);
        assert_eq!(uploaded, refresh);
        let mut full = Horizon::new(512);
        full.sync(s, |_| {});
        assert_eq!(h.fallback, full.fallback);
        assert_eq!(h.skirts, full.skirts);
        assert_eq!(h.geometry, full.geometry);
        let edges = |v: &Horizon| {
            v.edges
                .iter()
                .map(|e| (e.x, e.z, e.end))
                .collect::<Vec<_>>()
        };
        assert_eq!(edges(h), edges(&full));
        for (a, b) in h.patches.iter().zip(&full.patches) {
            assert_eq!((a.key, a.mask, a.heights), (b.key, b.mask, b.heights));
        }
    };
    check(&mut h, &s, true);
    let publish = |s: &mut Stream, edits: &mut Edits, x, m| {
        assert!(edits.set(t, [x, 90, -9], m));
        s.dirty(crate::stream::key(x, -9));
        focus(s, center);
        assert_eq!(s.preload_batch(edits, usize::MAX, |_, _| {}), 0);
    };
    for x in [-58, -42, -26] {
        publish(&mut s, &mut edits, x, 12);
    }
    check(&mut h, &s, false);
    // A later interior update in a batch must not hide the earlier edge.
    // Recolour at the same height before removing the edge entirely.
    for material in [3, 5, 0] {
        publish(&mut s, &mut edits, -64, material);
        publish(&mut s, &mut edits, -42, material);
        check(&mut h, &s, true);
    }
    focus(&mut s, [-2, -1]);
    focus(&mut s, center);
    check(&mut h, &s, true);
    assert!(h.fallback > 0);
    s.preload_batch(&edits, usize::MAX, |_, _| {});
    publish(&mut s, &mut edits, -42, 12);
    check(&mut h, &s, true);
    assert_eq!(h.fallback, 0);
    publish(&mut s, &mut edits, -42, 0);
    assert!(h.retain_standard(&s));
    check(&mut h, &s, true);
}

#[test]
fn retained_horizon_rebuilds_masks_and_rims_even_when_counters_match() {
    let t = Terrain::islands(7);
    let mut warm = Horizon::new(512);
    let mut previous = Vec::new();
    for (idx, center) in [[-4, -4], [-4, -4], [-1, -3], [-1, -3]]
        .into_iter()
        .enumerate()
    {
        let mut s = Stream::new(t, 6, 8 << 20);
        s.focus(center, [0., -1.], [0.; 2]);
        let mut edits = crate::edit::Edits::default();
        if idx % 2 == 1 {
            // Change the outermost column while retaining all natural heights.
            assert!(edits.set(t, [(center[0] - 6) * 16, 90, center[1] * 16], 3));
        }
        assert_eq!(s.preload_batch(&edits, usize::MAX, |_, _| {}), 0);
        assert_eq!(s.stats.generated, 169);
        assert_eq!(warm.retain_standard(&s), idx > 0);
        let mut uploads = Vec::new();
        warm.sync(&s, |v| uploads.push(v.len()));
        let mut cold = Horizon::new(512);
        cold.sync(&s, |_| {});
        assert_eq!(warm.geometry, cold.geometry);
        assert_eq!(warm.skirts, cold.skirts);
        assert_eq!(warm.fallback, 0);
        let edges = |h: &Horizon| {
            h.edges
                .iter()
                .map(|e| (e.x, e.z, e.end))
                .collect::<Vec<_>>()
        };
        assert_eq!(edges(&warm), edges(&cold));
        for (a, b) in warm.patches.iter().zip(&cold.patches) {
            assert_eq!((a.key, a.mask, a.heights), (b.key, b.mask, b.heights));
        }
        if idx > 0 {
            assert_eq!(uploads, [cold.skirts.len()]);
            assert_ne!(previous, warm.skirts);
        }
        previous.clone_from(&warm.skirts);
    }
}
#[test]
fn retained_horizon_rejects_other_islands_missing_keys_and_pending_guard() {
    let t = Terrain::islands(7);
    let mut s = Stream::new(t, 6, 8 << 20);
    let mut h = Horizon::new(512);
    h.sync(&s, |_| {});
    for other in [Terrain::classic(7), Terrain::islands(77)] {
        assert!(!h.retain_standard(&Stream::new(other, 6, 8 << 20)));
    }
    s.focus([-1, 0], [0., -1.], [0.; 2]);
    assert!(!h.retain_standard(&s));
    h.sync(&s, |_| {});
    assert!(h.deferred > 0);
    assert!(!h.retain_standard(&s));
    while h.deferred > 0 {
        h.sync(&s, |_| {});
    }
    assert!(h.retain_standard(&s));
    h.sync(&s, |_| {});
    h.patches[0].key = None;
    assert!(!h.retain_standard(&s));
    for mut alt in [Horizon::rolling(512), Horizon::new(1024)] {
        alt.sync(&s, |_| {});
        assert!(!alt.retain_standard(&s));
    }
}

#[test]
fn two_publications_between_draws_cover_the_grid_after_turns() {
    let e = crate::edit::Edits::default();
    for r in [6, 8] {
        let t = Terrain::classic(7);
        let mut s = Stream::new(t, r, 8 << 20);
        let mut h = Horizon::new(512);
        s.focus([0, 0], [0., -1.], [0.; 2]);
        s.preload_batch(&e, s.slots.len(), |_, _| {});
        h.sync(&s, |_| {});
        let mut doubles = 0;
        let mut partial = 0;
        let mut previous = s.stats.generated;
        for frame in 0..72 {
            let center = match frame {
                0..=4 => [0, -1],
                5..=9 => [-1, -2],
                10..=18 => [-2, -1],
                _ => [-1, -1],
            };
            s.focus(center, [0., -1.], [0.; 2]);
            s.publish(&e);
            h.sync(&s, |_| {});
            let published = s.stats.generated - previous;
            assert!(published <= 2);
            doubles += usize::from(published == 2);
            previous = s.stats.generated;
            assert_eq!(h.fallback, s.pending());
            for z in center[1] - r..=center[1] + r {
                for x in center[0] - r..=center[0] + r {
                    let key = [x.div_euclid(4), z.div_euclid(4)];
                    let p = &h.patches[h.patch_index(key)];
                    let bit = 1 << (x.rem_euclid(4) + 4 * z.rem_euclid(4));
                    assert_eq!(p.key, Some(key));
                    assert_eq!(p.mask & bit != 0, s.has([x, z]));
                }
            }

            // While the GE still owns this draw, only private work may change.
            let resident = |s: &Stream| {
                s.slots
                    .iter()
                    .map(|slot| {
                        (
                            slot.key,
                            slot.mesh.vertices.as_ptr(),
                            slot.mesh.vertices.len(),
                        )
                    })
                    .collect::<Vec<_>>()
            };
            let before = resident(&s);
            for _ in 0..7 {
                if s.ready() || s.pending() == 0 {
                    break;
                }
                s.prepare(&e, None);
            }
            assert_eq!(resident(&s), before);

            // Simulate a completed fence, with different remaining time on
            // successive frames. A turn may discard an unfinished private job.
            if s.ready() && s.pending() > 1 {
                assert!(s.publish(&e).is_some());
                for _ in 0..[7, 1, 3][frame % 3] {
                    s.prepare(&e, None);
                    if s.ready() {
                        break;
                    }
                }
                partial += usize::from(!s.ready());
            }
        }
        assert!(doubles > 0 && partial > 0);
        assert_eq!((s.stats.rejected, s.pending(), h.fallback), (0, 0, 0));
        let mut expected = Stream::new(t, r, 8 << 20);
        expected.focus(s.center, [0., -1.], [0.; 2]);
        expected.preload_batch(&e, expected.slots.len(), |_, _| {});
        for (a, b) in s.slots.iter().zip(&expected.slots) {
            assert!(a.key == b.key && a.mesh.vertices == b.mesh.vertices && a.rim == b.rim);
        }
        let mut reference = Horizon::new(512);
        reference.sync(&expected, |_| {});
        assert_eq!(h.skirts, reference.skirts);
    }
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
fn ordered_guard_matches_each_scan_when_turning_or_changing_islands() {
    verify_ordered_updates(true);
}
#[test]
fn local_footprint_counts_sparse_and_full_masks_at_every_alignment() {
    // Isolate coverage from mesh construction. Slots follow the real ring
    // indexing, but exercise every offset, radius and interior hole pattern.
    let mut full = Horizon::new(512);
    let mut fast = Horizon::new(512);
    fast.enable_footprint();
    let mut prev = None;
    for radius in 1..=8 {
        let mut s = Stream::new(Terrain::classic(7), radius, 8 << 20);
        for x in -4..0 {
            for z in -4..0 {
                let center = [x, z];
                s.focus(center, [0., -1.], [0.; 2]);
                for slot in &mut s.slots {
                    slot.key = None;
                }
                for h in [&mut full, &mut fast] {
                    h.anchor = [-1, -1];
                    for j in -10..=8 {
                        for i in -10..=8 {
                            let k = [i, j];
                            let pos = h.patch_index(k);
                            h.patches[pos].key = Some(k);
                        }
                    }
                }
                for stage in 0..=2 {
                    for j in z - radius..=z + radius {
                        for i in x - radius..=x + radius {
                            if stage == 1 && (i + 3 * j).rem_euclid(5) == 0 || stage == 2 {
                                let pos = s.index([i, j]);
                                s.slots[pos].key = Some([i, j]);
                            }
                        }
                    }
                    let rows = SeamRows::new(&s);
                    for key in s.slots.iter().filter_map(|slot| slot.key) {
                        assert_eq!(rows.sides(key), Horizon::sides(&s, key));
                    }
                    full.update_masks(&s, prev);
                    fast.update_masks(&s, prev);
                    assert_eq!((fast.fallback, fast.changes), (full.fallback, full.changes));
                    assert!(fast
                        .patches
                        .iter()
                        .zip(&full.patches)
                        .all(|(a, b)| a.mask == b.mask));
                    if stage == 2 {
                        assert_eq!(fast.fallback, 0);
                    }
                    prev = Some((center, 0));
                }
            }
        }
    }
}
#[test]
fn local_footprint_matches_each_scan_when_turning_or_changing_islands() {
    verify_ordered_updates(false);
}
#[cfg(test)]
fn verify_ordered_updates(fringe: bool) {
    // Include cache writeback destinations: two patches can have equal vertices.
    fn step(h: &mut Horizon, s: &Stream) -> Vec<(Option<usize>, Vec<FarVertex>)> {
        let mut uploads = Vec::new();
        let grid = h.geometry.as_ptr_range();
        h.sync(s, |vertices| {
            let address = vertices.as_ptr();
            let offset = grid
                .contains(&address)
                .then(|| (address as usize - grid.start as usize) / size_of::<FarVertex>());
            uploads.push((offset, vertices.to_vec()));
        });
        uploads
    }
    for (distance, near) in [(256, 4), (512, 6), (1024, 8)] {
        let mut s = Stream::new(Terrain::classic(7), near, 8 << 20);
        let mut scan = Horizon::new(distance);
        let mut queue = Horizon::new(distance);
        if fringe {
            queue.enable_fringe();
        } else {
            queue.enable_footprint();
        }
        let bytes = queue.bytes();
        assert_eq!(
            bytes - scan.bytes(),
            if fringe {
                8 * queue.radius as usize * size_of::<Key>()
            } else {
                0
            }
        );
        let mut pending = 0;
        for (i, center) in [
            [1, 1],
            [-1, -1],
            [-2, -3],
            [-5, -5],
            [-1, -1],
            [1, -1],
            [5, -5],
            [9, -8],
            [9, -9],
            [5_500_000, -5_500_000],
            [5_499_999, -5_500_001],
            [5_499_999, -5_500_001],
        ]
        .into_iter()
        .enumerate()
        {
            if i == 11 {
                assert_ne!(queue.deferred, 0);
                s = Stream::new(Terrain::islands(11), near, 8 << 20);
            }
            s.focus(center, [0., -1.], [0., 0.]);
            let rounds = if i == 5 || i == 8 {
                8 * queue.radius + 1
            } else {
                3
            };
            for n in 0..rounds {
                if n == 0 || n == 2 {
                    for _ in 0..9 {
                        s.step();
                    }
                }
                assert_eq!(step(&mut scan, &s), step(&mut queue, &s));
                assert_eq!(
                    (queue.deferred, queue.updates, queue.changes, queue.fallback),
                    (scan.deferred, scan.updates, scan.changes, scan.fallback)
                );
                if fringe {
                    assert_eq!(queue.deferred, queue.guard.len());
                }
                pending += queue.deferred;
                assert!(queue.patches.iter().zip(&scan.patches).all(|(a, b)| (
                    a.key, a.heights, a.mask
                ) == (
                    b.key, b.heights, b.mask
                )));
                assert!(queue.geometry == scan.geometry);
                assert!(queue.skirts == scan.skirts);
            }
            if rounds > 3 {
                assert_eq!(queue.deferred, 0);
            }
        }
        assert!(pending > 0);
        assert_eq!(queue.bytes(), bytes);
    }
}

#[test]
fn spliced_seams_match_every_ordered_vertex_and_upload() {
    verify_splices(None);
}

#[test]
fn spliced_seams_with_local_masks_match_after_scroll_and_multi_publish() {
    verify_splices(Some(Horizon::enable_footprint));
}

#[test]
fn packed_seams_match_rebuilding_five_ranges_with_and_without_gaps() {
    // Include insertions sharing an index with a removal, and both
    // directions of overlap within a single buffer.
    let mut h = Horizon::new(256);
    let sizes = [(0, 2), (2, 0), (1, 3), (3, 1), (1, 1)];
    let vertex = |color: u16| FarVertex { color, xyz: [0; 3] };
    for gap in [false, true] {
        for mut code in 0..sizes.len().pow(5) {
            h.skirts.clear();
            h.edges.clear();
            let mut edits = [SeamEdit::default(); 5];
            let mut work = Vec::new();
            let mut expected = Vec::new();
            let mut ends = Vec::new();
            for (i, change) in edits.iter_mut().enumerate() {
                let (old, len) = sizes[code % sizes.len()];
                code /= sizes.len();
                let x = i as i16 * 2;
                let start = h.skirts.len();
                *change = SeamEdit {
                    slot: i,
                    pos: h.edges.len(),
                    from: start,
                    to: start + old,
                    src: work.len(),
                    len,
                    x,
                    z: 0,
                };
                if old > 0 {
                    h.skirts.resize(start + old, vertex(i as u16));
                    h.edges.push(Edge {
                        x,
                        z: 0,
                        end: h.skirts.len(),
                    });
                }
                let value = vertex(10 + i as u16);
                work.resize(work.len() + len, value);
                if len > 0 {
                    expected.resize(expected.len() + len, value);
                    ends.push((x, expected.len()));
                }
                if gap || i == 4 {
                    let v = vertex(20 + i as u16);
                    h.skirts.push(v);
                    h.edges.push(Edge {
                        x: x + 1,
                        z: 0,
                        end: h.skirts.len(),
                    });
                    expected.push(v);
                    ends.push((x + 1, expected.len()));
                }
            }
            edits.reverse();
            h.pack_edits(&mut edits, &work);
            assert_eq!(h.skirts, expected);
            assert!(h.edges.iter().map(|e| (e.x, e.end)).eq(ends));
        }
    }
}

#[test]
fn spliced_seams_with_packed_edits_preserve_order_and_uploads() {
    verify_splices(Some(Horizon::enable_packing));
}

#[test]
fn spliced_seams_with_ordered_guard_preserve_order_and_uploads() {
    verify_splices(Some(Horizon::enable_fringe));
}

#[test]
fn spliced_seams_with_row_neighbors_preserve_order_and_uploads() {
    verify_splices(Some(Horizon::enable_seam_rows));
}

#[test]
fn focus_round_trips_cannot_leave_evicted_detail_in_far_masks() {
    let edits = crate::edit::Edits::default();
    let mut s = Stream::new(Terrain::islands(7), 2, 8 << 20);
    let base = [-1, -1];
    // Cross the wrapping counter during the first round trip.
    s.focus_epoch = u32::MAX - 2;
    s.focus(base, [1., 0.], [0.; 2]);
    s.preload_batch(&edits, 25, |_, _| {});
    assert_eq!(s.pending(), 0);
    for (end, publications) in [(base, 0), (base, 1), ([0, 0], 0), ([0, 0], 1)] {
        s.focus(base, [1., 0.], [0.; 2]);
        s.preload_batch(&edits, 25, |_, _| {});
        let mut compact = Horizon::new(256);
        compact.enable_splice();
        compact.enable_packing();
        compact.enable_scroll_reuse(true);
        let mut horizons = [
            Horizon::new(256),
            Horizon::cached(256),
            Horizon::rolling(256),
            compact,
        ];
        for h in &mut horizons {
            h.sync(&s, |_| {});
        }
        // Evict a row and a column, then reverse between two calls to
        // sync. Returning to the old center does not bring the meshes back.
        s.focus([-2, -2], [-1., 0.], [0.; 2]);
        s.focus(end, [1., 0.], [0.; 2]);
        if publications > 0 {
            s.preload_batch(&edits, publications, |_, _| {});
        }
        let absent = s.slots.iter().filter(|slot| slot.key.is_none()).count();
        assert!(absent >= 8);
        let mut reference = Horizon::new(256);
        reference.sync(&s, |_| {});
        for (i, h) in horizons.iter_mut().enumerate() {
            h.sync(&s, |_| {});
            assert_eq!(
                h.fallback, absent,
                "renderer {i}, end {end:?}, published {publications}"
            );
            for p in &h.patches {
                let key = p.key.unwrap();
                let expected = &reference.patches[reference.patch_index(key)];
                if expected.key == Some(key) {
                    assert_eq!(p.mask, expected.mask);
                } else {
                    assert_eq!(p.mask, 0);
                }
            }
            if h.incremental {
                for (slot, b) in s.slots.iter().zip(&h.segments) {
                    assert_eq!(b.owner, slot.key);
                    assert_eq!(b.open, slot.key.map_or(0, |k| Horizon::sides(&s, k)));
                    if b.owner.is_none() {
                        assert!(b.data.is_empty());
                    }
                }
            } else {
                assert_eq!(h.skirts, reference.skirts);
            }
        }
    }
}

#[test]
fn moving_and_publishing_together_preserves_order_counters_and_ge_bytes() {
    verify_splices(Some(|h| {
        h.enable_packing();
        h.enable_scroll_reuse(true);
        h.enable_arrival();
    }));
}

#[test]
fn complete_strips_preserve_uploads_through_interruptions() {
    verify_splices(Some(|h| {
        h.enable_packing();
        h.enable_scroll_reuse(true);
        h.enable_patch_sampling(true);
        h.enable_fringe();
        h.enable_columns();
        h.enable_strips();
    }));
}

#[test]
fn scrolling_with_row_bits_and_an_arrival_keeps_the_original_masks() {
    verify_splices(Some(|h| {
        h.enable_packing();
        h.enable_scroll_reuse(true);
        h.enable_arrival();
        h.enable_patch_sampling(true);
        h.enable_fringe();
        h.enable_columns();
        h.enable_strips();
        h.enable_perimeter();
        h.enable_seam_rows();
    }));
}

#[test]
fn advancing_each_edge_by_exact_slopes_preserves_every_vertex_and_upload() {
    verify_splices(Some(|h| {
        h.enable_packing();
        h.enable_scroll_reuse(true);
        h.enable_arrival();
        h.enable_patch_sampling(true);
        h.enable_fringe();
        h.enable_columns();
        h.enable_strips();
        h.enable_perimeter();
        h.enable_seam_rows();
        h.enable_tile_edges();
        h.enable_linear_edges();
    }));
}
#[test]
fn reusing_patch_coordinates_preserves_all_vertices_and_uploads() {
    verify_splices(Some(Horizon::keep_local_axes));
}

#[test]
fn skipping_resident_perimeters_preserves_ordered_uploads() {
    verify_splices(Some(|h| {
        h.enable_packing();
        h.enable_scroll_reuse(true);
        h.enable_arrival();
        h.enable_patch_sampling(true);
        h.enable_fringe();
        h.enable_columns();
        h.enable_strips();
        h.enable_perimeter();
    }));
}

#[test]
fn column_interpolation_preserves_every_ordered_upload() {
    verify_splices(Some(|h| {
        h.enable_packing();
        h.enable_scroll_reuse(true);
        h.enable_patch_sampling(true);
        h.enable_fringe();
        h.enable_columns();
    }));
}

#[test]
fn packed_scroll_reuses_unchanged_edges_in_ring_order() {
    verify_splices(Some(|h| {
        h.enable_packing();
        h.enable_scroll_reuse(false);
    }));
}

#[test]
fn packed_scroll_retiring_only_missing_detail_matches_every_upload() {
    verify_splices(Some(|h| {
        h.enable_packing();
        h.enable_scroll_reuse(true);
    }));
}

#[test]
fn reused_patch_samples_preserve_seams_above_and_below_sea_level() {
    for compare in [false, true] {
        let mut s = Stream::new(Terrain::islands(7), 6, 8 << 20);
        for d in [256, 512, 1024] {
            let mut full = Horizon::new(d);
            let mut fast = Horizon::new(d);
            fast.enable_splice();
            fast.enable_packing();
            fast.enable_scroll_reuse(true);
            fast.enable_patch_sampling(compare);
            for center in [[-1, -1], [0, 0], [4, 3], [4, 4], [-1300, 1099]] {
                s.focus(center, [0., -1.], [0.; 2]);
                for n in [0, 1, 7, 0] {
                    if n > 0 {
                        s.preload_batch(&crate::edit::Edits::default(), n, |_, _| {});
                    }
                    full.sync(&s, |_| {});
                    fast.sync(&s, |_| {});
                    assert_eq!(fast.geometry, full.geometry);
                    assert_eq!(fast.skirts, full.skirts);
                    assert_eq!(fast.deferred, full.deferred);
                    assert!(fast.patches.iter().zip(&full.patches).all(|(a, b)| (
                        a.key, a.heights, a.mask
                    ) == (
                        b.key, b.heights, b.mask
                    )));
                }
            }
        }
    }
}

#[test]
fn retiring_aliases_handles_all_ring_sizes_and_previous_holes() {
    let mut full = Horizon::new(256);
    let mut fast = Horizon::new(256);
    for z in -5..=5 {
        for x in -5..=5 {
            let k = [x, z];
            let i = full.patch_index(k);
            full.patches[i].key = Some(k);
            fast.patches[i].key = Some(k);
        }
    }
    for r in 1..=8 {
        let side = 2 * r + 1;
        let mut s = Stream::new(Terrain::classic(7), r, 8 << 20);
        for offset in 0..side {
            let prev = [offset - r, r - offset];
            for [dx, dz] in [
                [1, 0],
                [-1, 0],
                [0, 1],
                [0, -1],
                [1, -1],
                [-1, 1],
                [1, 1],
                [-1, -1],
            ] {
                s.focus(prev, [0., -1.], [0.; 2]);
                for z in prev[1] - r..=prev[1] + r {
                    for x in prev[0] - r..=prev[0] + r {
                        let i = s.index([x, z]);
                        s.slots[i].key = ((x + 2 * z).rem_euclid(5) != 0).then_some([x, z]);
                    }
                }
                full.update_masks(&s, None);
                fast.update_masks(&s, None);
                // Cross the opposite boundary before the observed move.
                s.focus([prev[0] - dx, prev[1] - dz], [0., -1.], [0.; 2]);
                s.focus([prev[0] + dx, prev[1] + dz], [0., -1.], [0.; 2]);
                full.update_masks(&s, None);
                fast.retire_masks(&s, prev, None);
                assert_eq!((fast.changes, fast.fallback), (full.changes, full.fallback));
                assert!(fast
                    .patches
                    .iter()
                    .zip(&full.patches)
                    .all(|(a, b)| a.mask == b.mask));
            }
        }
    }
}

#[cfg(test)]
fn verify_splices(extra: Option<fn(&mut Horizon)>) {
    let edits = crate::edit::Edits::default();
    for (d, r) in [(256, 4), (512, 6), (1024, 8)] {
        let mut s = Stream::new(Terrain::islands(7), r, 8 << 20);
        let mut full = Horizon::new(d);
        let mut fast = Horizon::new(d);
        fast.enable_splice();
        if let Some(enable) = extra {
            enable(&mut fast);
        }
        assert_eq!(
            fast.bytes(),
            full.bytes()
                + (if fast.spare_edges.is_some() {
                    8192 * size_of::<FarVertex>() + 80 * size_of::<Edge>()
                } else {
                    (if fast.pack_seams { 768 } else { 256 }) * size_of::<FarVertex>()
                })
                + fast.guard.capacity() * size_of::<Key>()
        );
        // Force reallocations. Apply only the actual cache writeback spans
        // to an independent buffer to detect stale or relocated vertices.
        let scroll = fast.spare_edges.is_some();
        fast.skirts = Vec::new();
        let mut ge = Vec::new();
        let mut partial = 0;
        let mut check = |s: &Stream| {
            let mut writes = Vec::new();
            let capacity = fast.skirts.capacity();
            let allocation = fast.skirts.as_ptr();
            let reuse = scroll
                && s.focus_epoch.wrapping_sub(fast.focus_epoch) == 1
                && fast.last.is_some_and(|(last, n)| {
                    last != s.center
                        && (n == s.stats.generated
                            || (fast.allow_arrival && s.stats.generated.wrapping_sub(n) == 1))
                        && (0..2).all(|i| last[i].abs_diff(s.center[i]) <= 1)
                        && fast.terrain == Some(s.terrain)
                });
            full.sync(s, |_| {});
            fast.sync(s, |v| writes.push((v.as_ptr() as usize, v.to_vec())));
            if reuse && !fast.skirts.is_empty() {
                assert_ne!(allocation, fast.skirts.as_ptr());
            }
            if capacity != fast.skirts.capacity() || allocation != fast.skirts.as_ptr() {
                ge.clear();
            }
            ge.resize(fast.skirts.len(), FarVertex::default());
            for (p, v) in writes {
                if !v.is_empty()
                    && !(fast
                        .geometry
                        .as_ptr_range()
                        .contains(&(p as *const FarVertex)))
                {
                    let begin = (p - fast.skirts.as_ptr() as usize) / size_of::<FarVertex>();
                    ge[begin..begin + v.len()].copy_from_slice(&v);
                    partial += usize::from(v.len() < ge.len());
                }
            }
            assert_eq!(ge, full.skirts);
            assert_eq!(fast.updates, full.updates);
            assert_eq!(fast.geometry, full.geometry);
            assert_eq!(fast.skirts, full.skirts);
            let edge = |b: &Edge| (b.x, b.z, b.end);
            assert!(fast.edges.iter().map(edge).eq(full.edges.iter().map(edge)));
            assert_eq!(
                (fast.changes, fast.deferred, fast.fallback),
                (full.changes, full.deferred, full.fallback)
            );
            let patch = |p: &Patch| (p.key, p.mask, p.heights);
            assert!(fast
                .patches
                .iter()
                .map(patch)
                .eq(full.patches.iter().map(patch)));
        };
        for center in [[0, 0], [-1, -1], [0, 0], [4, 3], [4, 4], [-1300, 1099]] {
            if scroll && center == [-1, -1] {
                // Retire both strips, wrap through zero with holes, then
                // skip one sync. Evictions can occur on either side.
                for key in [[-1, -1], [0, -1], [0, 0], [1, 0], [2, 1], [1, 2]] {
                    s.focus(key, [0., -1.], [0.; 2]);
                    check(&s);
                    s.preload_batch(&edits, 3, |_, _| {});
                    check(&s);
                }
                s.focus([-1, 2], [0., -1.], [0.; 2]);
                s.focus([1, 1], [0., -1.], [0.; 2]);
                check(&s);
            }
            s.focus(center, [0., -1.], [0.; 2]);
            if extra.is_some() && center != [0, 0] {
                // A move and a publication share a sync. A single-patch
                // update cannot account for all evicted owners here.
                s.preload_batch(&edits, 1, |_, _| {});
            }
            check(&s);
            let mut n = 0;
            while s.pending() > 0 {
                n += 1;
                s.preload_batch(&edits, if n % 9 == 0 { 3 } else { 1 }, |_, _| {});
                check(&s);
            }
            // An interior edit has no seam. Replace an outer row with
            // a material and height change, then restore the original.
            for key in [center, [center[0] - r, center[1]]] {
                let slot = s.index(key);
                let original = s.slots[slot].rim[0];
                for rim in [[(89, 10); 16], original] {
                    s.last_slot = slot;
                    s.stats.generated += 1;
                    s.slots[slot].rim[0] = rim;
                    check(&s);
                }
            }
        }
        assert!(partial > 0);
    }
}

#[test]
fn shared_grid_preserves_every_tile_run_strip_and_seam() {
    for d in [256, 512, 1024] {
        let mut s = Stream::new(Terrain::islands(7), 3, 8 << 20);
        let mut full = Horizon::new(d);
        let mut compact = Horizon::shared_grid(d);
        let raw = full.count * 16;
        assert_eq!(compact.stride, if d == 1024 { 25 } else { 81 });
        assert!(compact.bytes() < full.bytes());
        for center in [[-4, 3], [-5, 4], [-4, 3], [0, -1], [101, -85], [0, 0]] {
            s.focus(center, [0., -1.], [1., -1.]);
            for _ in 0..8 {
                for _ in 0..41 {
                    if s.pending() == 0 {
                        break;
                    }
                    s.step();
                }
                let mut old = Vec::new();
                let mut new = Vec::new();
                full.sync(&s, |v| old.push(v.len()));
                compact.sync(&s, |v| new.push(v.len()));
                assert_eq!(old.len(), new.len());
                for (a, b) in old.into_iter().zip(new) {
                    assert!(a == b || (a == raw && b == compact.stride));
                }
                assert_eq!(full.skirts, compact.skirts);
                assert_eq!(
                    (full.changes, full.deferred, full.fallback),
                    (compact.changes, compact.deferred, compact.fallback)
                );
                if s.pending() == 0 && compact.deferred == 0 {
                    break;
                }
            }
            let grid = compact.grid.as_ref().unwrap();
            for i in 0..full.patches.len() {
                let (a, b) = (&full.patches[i], &compact.patches[i]);
                assert_eq!((a.key, a.heights, a.mask), (b.key, b.heights, b.mask));
                let (v, w) = (full.patch(i), compact.patch(i));
                assert_eq!(full.strip.len(), compact.strip.len());
                for (&p, &q) in full.strip.iter().zip(&compact.strip) {
                    assert_eq!(v[p as usize], w[q as usize]);
                }
                for (triangle, q) in grid.triangles.chunks_exact(6).zip(v.chunks_exact(4)) {
                    for (&id, corner) in triangle.iter().zip([0, 1, 2, 2, 1, 3]) {
                        assert_eq!(q[corner], w[id as usize]);
                    }
                }
            }
        }
        let grid = compact.grid.as_ref().unwrap();
        for first in 0..16 {
            for len in 1..=16 - first {
                let (indices, count) = grid.run(first, len);
                assert_eq!(indices.len(), len * full.count / 4 * 6);
                let mut unique = indices.to_vec();
                unique.sort_unstable();
                unique.dedup();
                assert_eq!(unique.len(), count);
                assert!((unique.last().copied().unwrap() as usize) < compact.stride);
            }
        }
    }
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
    check_edges(Horizon::cached(512));
    check_edges(Horizon::rolling(512));
    check_edges(Horizon::lattice(512));
    check_edges(Horizon::border(512, Terrain::islands(7)));
}

#[test]
fn masked_tiles_match_neighbor_sampling_at_all_distances() {
    for distance in [256, 512, 1024] {
        check_edges(Horizon::tile_edges(distance, Terrain::islands(7)));
    }
}
#[cfg(test)]
fn check_edges(mut delta: Horizon) {
    let mut s = Stream::new(Terrain::islands(7), 3, 8 << 20);
    let mut reference = Horizon::new(delta.distance);

    let mut transferred = [0; 2];
    for center in [
        [0, 0],
        [-1, 0],
        [-2, -1],
        [-1, 0],
        [0, 1],
        [0, 0],
        [-5, 2],
        [-5, 3],
        [-7, -9],
        [105, -3],
        [106, -3],
        [-90, 80],
    ] {
        s.focus(center, [0., -1.], [0., -1.]);
        for frame in 0..80 {
            for _ in 0..if frame == 0 && center[0] == -5 { 17 } else { 6 } {
                if s.step().is_some() && (frame != 0 || center[0] != -5) {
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
fn shared_origin_preserves_every_visible_world_vertex() {
    let t = Terrain::classic(7);
    let mut s = Stream::new(t, 2, 8 << 20);
    let mut h = Horizon::new(512);
    let mut b = Horizon::new(512);
    b.group(true);
    for center in [[0, 0], [-1, 0], [15, -15], [64, 0], [-129, 96]] {
        s.focus(center, [0., -1.], [0.; 2]);
        for _ in 0..42 {
            s.step();
        }
        h.sync(&s, |_| {});
        b.sync(&s, |_| {});
        let f = Frustum::new(&crate::camera::perspective(0.25, 720.), 512.);
        let mut expected = Vec::new();
        let mut actual = Vec::new();
        let world = |v: &FarVertex, shift: Key| {
            (
                [
                    v.xyz[0] as i32 + 16 * shift[0],
                    v.xyz[1] as i32,
                    v.xyz[2] as i32 + 16 * shift[1],
                ],
                v.color,
            )
        };
        for (i, p) in h.patches.iter().enumerate() {
            let [a, z] = p.key.unwrap();
            let origin = [a * 64 - center[0] * 16, z * 64 - center[1] * 16];
            for (j, cell) in h.patch(i).chunks(h.count).enumerate() {
                if (1 << j) & p.mask == 0 {
                    expected.extend(cell.iter().map(|v| world(v, origin)));
                }
            }
        }
        b.ranges(center, false, &f, |origin, v, n| {
            actual.extend(v.iter().map(|a| world(a, origin)));
            if n > 0 {
                let indices = b.strip_for(n);
                assert!(indices.iter().all(|&x| (x as usize) < v.len()));
                let triangles = indices
                    .windows(3)
                    .filter(|q| q[0] != q[1] && q[0] != q[2] && q[1] != q[2])
                    .count();
                assert_eq!(triangles, v.len() / 2);
            }
        });
        assert!(actual == expected);
    }
}

#[test]
fn flat_water_fan_retains_boundary_and_area() {
    for d in [256, 512, 1024] {
        let mut h = Horizon::new(d);
        h.simplify_water();
        let t = Terrain::classic(7);
        let mut wet = false;
        let mut land = false;
        for x in -32..32 {
            for z in -8..8 {
                h.rebuild(t, [x, z], 0);
                if !h.flat_water(0) {
                    land = true;
                    continue;
                }
                wet = true;
                let v = h.patch(0);
                assert!(v
                    .iter()
                    .all(|p| p.xyz[1] == v[0].xyz[1] && p.color == v[0].color));
                let mut area = 0;
                let mut rim = alloc::collections::BTreeSet::new();
                for edge in h.fan[1..].windows(2) {
                    let [a, b] = [0, 1].map(|i| v[edge[i] as usize].xyz);
                    assert!(a[0] == 0 || a[0] == 1024 || a[2] == 0 || a[2] == 1024);
                    assert!(rim.insert(a));
                    assert_eq!(
                        (a[0] - b[0]).abs() + (a[2] - b[2]).abs(),
                        h.step as i16 * 16
                    );
                    let det = (a[0] as i32 - 512) * (b[2] as i32 - 512)
                        - (a[2] as i32 - 512) * (b[0] as i32 - 512);
                    assert!(det > 0);
                    area += det;
                }
                assert_eq!(area, 2 * 1024 * 1024);
                h.patches[0].mask = 1;
                assert!(!h.flat_water(0));
                break;
            }
            if land && wet {
                break;
            }
        }
        assert!(land && wet);
    }
}

#[test]
fn predicting_three_patches_keeps_upload_order_and_ignores_a_wrong_island() {
    check_predicted_strip(false);
}

#[test]
fn predicting_in_consumption_order_never_samples_more_than_one_patch_per_tick() {
    check_predicted_strip(true);
}

#[cfg(test)]
fn check_predicted_strip(early: bool) {
    use crate::simulation::Player;
    let t = Terrain::islands(7);
    for distance in [512, 1024] {
        let mut s = Stream::new(t, 6, 8 << 20);
        let (mut normal, mut lead) = (Horizon::new(distance), Horizon::new(distance));
        for h in [&mut normal, &mut lead] {
            h.enable_splice();
            h.enable_packing();
            h.enable_scroll_reuse(true);
            h.enable_patch_sampling(true);
            h.enable_fringe();
            h.enable_columns();
            h.enable_strips();
            h.enable_perimeter();
        }
        let mut anchor = [-3, 1];
        for [dx, dz] in [
            [0, 1],
            [1, 0],
            [-1, 0],
            [0, -1],
            [1, 1],
            [1, -1],
            [-1, -1],
            [-1, 1],
        ] {
            let mut player = Player::on_ground(anchor.map(|v| 4 * v), [0.25, 200., 0.25]);
            if dx > 0 {
                player.base[0] += 3;
            }
            if dz > 0 {
                player.base[1] += 3;
            }
            player.velocity = [dx as f32 * 20., 0., dz as f32 * 20.];
            s.focus(player.base, [0., -1.], [0.; 2]);
            loop {
                for h in [&mut normal, &mut lead] {
                    h.sync(&s, |_| {});
                }
                if lead.deferred == 0 {
                    break;
                }
            }
            let (made, used) = (lead.predictions, lead.reused);
            let samples = [1.5, 1.2, 0.8, 0.5, 0.25];
            let start = if early { 0 } else { 2 };
            for (step, &pos) in samples[start..].iter().enumerate() {
                player.pos[0] = if dx > 0 { 16. - pos } else { pos };
                player.pos[2] = if dz > 0 { 16. - pos } else { pos };
                if early {
                    lead.predict_early(Terrain::islands(11), player);
                    lead.predict_early(t, player);
                    assert_eq!(lead.predictions - made, (step as u32 + 1).min(3));
                } else {
                    lead.predict_strip(Terrain::islands(11), player);
                    lead.predict_strip(t, player);
                    lead.predict_strip(t, player);
                }
                assert_eq!(lead.geometry, normal.geometry);
                assert_eq!(lead.guard, normal.guard);
            }
            assert_eq!(lead.predictions, made + 3);
            assert_eq!(lead.bytes(), normal.bytes() + 3 * size_of::<Guard>());
            for p in lead.upcoming.iter().flatten() {
                assert!(lead.upcoming_slot(Terrain::islands(11), p.key).is_none());
            }
            anchor[0] += dx;
            anchor[1] += dz;
            s.focus(
                [player.base[0] + dx, player.base[1] + dz],
                [0., -1.],
                [0.; 2],
            );
            for n in 1..=4 {
                let (mut a, mut b) = (Vec::new(), Vec::new());
                normal.sync(&s, |v| a.push(v.to_vec()));
                lead.sync(&s, |v| b.push(v.to_vec()));
                assert_eq!(lead.reused, used + n.min(3));
                assert_eq!(a, b);
                assert_eq!(lead.geometry, normal.geometry);
                assert_eq!(lead.skirts, normal.skirts);
                assert_eq!(lead.guard, normal.guard);
                if n < 3 {
                    lead.prepare_guard(t);
                    assert_eq!(lead.predictions, made + 3);
                }
            }
        }
    }
}

#[test]
fn first_strip_prediction_matches_all_directions_and_rejects_stale_samples() {
    use crate::simulation::Player;
    for distance in [256, 512, 1024] {
        let t = Terrain::islands(7);
        let mut s = Stream::new(t, 6, 8 << 20);
        let mut normal = Horizon::new(distance);
        let mut lead = Horizon::new(distance);
        for h in [&mut normal, &mut lead] {
            h.enable_splice();
            h.enable_packing();
            h.enable_scroll_reuse(true);
            h.enable_patch_sampling(true);
            h.enable_fringe();
            h.enable_columns();
        }
        lead.enable_strips();
        lead.enable_perimeter();
        let mut anchor = [-2, 1];
        for (index, [dx, dz]) in [
            [0, 1],
            [1, 0],
            [-1, 0],
            [0, -1],
            [1, 1],
            [1, -1],
            [-1, -1],
            [-1, 1],
            [0, 1],
        ]
        .into_iter()
        .enumerate()
        {
            let mut p = Player::on_ground(anchor.map(|c| 4 * c), [0.25, 200., 0.25]);
            for (i, axis, d) in [(0, 0, dx), (1, 2, dz)] {
                if d > 0 {
                    p.base[i] += 3;
                    p.pos[axis] = 15.75;
                }
                p.velocity[axis] = d as f32 * 20.;
            }
            s.focus(p.base, [0., -1.], [0.; 2]);
            loop {
                normal.sync(&s, |_| {});
                lead.sync(&s, |_| {});
                if lead.deferred == 0 {
                    break;
                }
                lead.anticipate(t, p);
            }
            let (before, used) = (lead.predictions, lead.reused);
            let mut still = p;
            still.velocity = [0.; 3];
            lead.anticipate(t, still);
            lead.anticipate(Terrain::islands(8), p);
            assert_eq!(lead.predictions, before);
            let mut two_ticks = p;
            for axis in [0, 2] {
                two_ticks.pos[axis] = if p.velocity[axis] > 0. { 15.5 } else { 0.5 };
            }
            lead.predict_next_tick(t, two_ticks);
            assert_eq!(lead.predictions, before);
            // Last crossing takes a different axis after the prediction.
            let changed_course = index == 8;
            let mut forecast = p;
            if changed_course {
                forecast.velocity = [-20., 0., 0.];
            }
            if index % 2 == 0 {
                lead.predict_next_tick(t, forecast);
            } else {
                lead.anticipate(t, forecast);
            }
            lead.anticipate(t, forecast);
            assert_eq!(lead.predictions, before + 1);
            assert_eq!(normal.geometry, lead.geometry);
            assert_eq!(normal.guard, lead.guard);
            anchor[0] += dx;
            anchor[1] += dz;
            s.focus([p.base[0] + dx, p.base[1] + dz], [0., -1.], [0.; 2]);
            let mut a = Vec::new();
            let mut b = Vec::new();
            normal.sync(&s, |v| a.push(v.to_vec()));
            lead.sync(&s, |v| b.push(v.to_vec()));
            assert_eq!(lead.reused, used + u32::from(!changed_course));
            assert_eq!(a, b);
            assert_eq!(normal.geometry, lead.geometry);
            assert_eq!(normal.guard, lead.guard);
            assert_eq!(normal.fallback, lead.fallback);
            assert_eq!(normal.skirts, lead.skirts);
            let n = lead.predictions;
            lead.prepare_crossing(t, still);
            lead.predict_next_tick(t, two_ticks);
            assert_eq!(lead.predictions, n);
            if index % 2 == 0 {
                lead.predict_next_tick(t, p);
            } else {
                lead.prepare_crossing(t, p);
            }
            assert_eq!(lead.predictions, n + 1);
            a.clear();
            b.clear();
            normal.sync(&s, |v| a.push(v.to_vec()));
            lead.sync(&s, |v| b.push(v.to_vec()));
            assert_eq!(a, b);
            assert_eq!(lead.reused, used + u32::from(!changed_course) + 1);
        }
    }
}
#[test]
fn ordered_sample_preparation_keeps_private_data_out_of_uploads() {
    for distance in [256, 512, 1024] {
        let mut s = Stream::new(Terrain::islands(7), 6, 8 << 20);
        let mut immediate = Horizon::new(distance);
        let mut queued = Horizon::new(distance);
        for h in [&mut immediate, &mut queued] {
            h.enable_splice();
            h.enable_packing();
            h.enable_scroll_reuse(true);
            h.enable_patch_sampling(true);
        }
        queued.enable_fringe();
        let base = queued.bytes();
        let mut skipped = false;
        for center in [
            [0, 0],
            [-1, -1],
            [0, 0],
            [-1, 0],
            [4, 3],
            [4, 4],
            [-1300, 1099],
        ] {
            s.focus(center, [0., -1.], [0.; 2]);
            for i in 0..6 {
                if i % 3 != 0 {
                    s.step();
                }
                let mut expected = Vec::new();
                let mut actual = Vec::new();
                immediate.sync(&s, |v| expected.push(v.to_vec()));
                let used = queued.reused;
                queued.sync(&s, |v| actual.push(v.to_vec()));
                if skipped {
                    assert_eq!(queued.reused, used);
                }
                assert_eq!(actual, expected);
                assert_eq!(queued.deferred, immediate.deferred);
                assert_eq!(queued.fallback, immediate.fallback);
                assert_eq!(queued.guard.len(), immediate.deferred);
                skipped = i == 2;
                if queued.deferred > 0 && !skipped {
                    // A different island must not count as a hit.
                    let t = if i == 3 {
                        Terrain::islands(8)
                    } else {
                        s.terrain
                    };
                    queued.prepare_guard(t);
                    let n = queued.predictions;
                    queued.prepare_guard(t);
                    assert_eq!(queued.predictions, n);
                    assert_eq!(queued.bytes(), base + size_of::<Guard>());
                    skipped = t != s.terrain;
                }
                assert_eq!(queued.geometry, immediate.geometry);
                assert_eq!(queued.skirts, immediate.skirts);
                assert!(queued.patches.iter().zip(&immediate.patches).all(|(a, b)| (
                    a.key, a.mask, a.heights
                ) == (
                    b.key, b.mask, b.heights
                )));
            }
        }
        assert!(queued.reused > 0 && queued.predictions > queued.reused);
    }
}

#[test]
fn guard_preparation_cannot_write_to_live_geometry_or_publish_stale_slots() {
    for distance in [256, 512, 1024] {
        let mut s = Stream::new(Terrain::classic(7), 3, 8 << 20);
        let mut baseline = Horizon::rolling(distance);
        let mut trial = Horizon::rolling(distance);
        for center in [
            [0, 0],
            [-1, 0],
            [-1, -1],
            [0, 0],
            [4, 4],
            [-64, 35],
            [-65, 35],
        ] {
            s.focus(center, [0., -1.], [0., -1.]);
            for _ in 0..4 {
                s.step();
                baseline.sync(&s, |_| {});
                trial.sync(&s, |_| {});
                trial.prepare_guard(s.terrain);
                trial.prepare_guard(s.terrain);
                assert_eq!(trial.geometry, baseline.geometry);
                assert_eq!(trial.guard, baseline.guard);
                assert_eq!(trial.fallback, baseline.fallback);
                assert_eq!(trial.updates, baseline.updates);
                assert!(trial
                    .patches
                    .iter()
                    .zip(&baseline.patches)
                    .all(|(a, b)| a.mask == b.mask && a.key == b.key && a.heights == b.heights));
            }
        }
        assert!(trial.reused > 0 && trial.predictions > trial.reused);
        let old = trial.reused;
        trial.prepare_guard(Terrain::classic(11));
        trial.sync(&s, |_| {});
        baseline.sync(&s, |_| {});
        assert_eq!(trial.reused, old);
        assert_eq!(trial.geometry, baseline.geometry);
    }
}

#[test]
fn border_cache_matches_each_publication_including_wrap_and_seed_changes() {
    for distance in [256, 512, 1024] {
        let mut trial = Horizon::border(distance, Terrain::classic(7));
        for terrain in [
            Terrain::classic(7),
            Terrain::islands(7),
            Terrain::islands(999),
        ] {
            let mut reference = Horizon::rolling(distance);
            let mut s = Stream::new(terrain, 3, 8 << 20);
            for center in [
                [0, 0],
                [-1, 0],
                [-1, -1],
                [0, 0],
                [4, -4],
                [117, -302],
                [-358, 74],
                [0, 0],
            ] {
                s.focus(center, [0., 1.], [0., 1.]);
                let before = trial.shared_samples;
                for frame in 0..64 {
                    s.step();
                    let mut uploaded = Vec::new();
                    let mut compared = Vec::new();
                    reference.sync(&s, |v| uploaded.extend_from_slice(v));
                    trial.sync(&s, |v| compared.extend_from_slice(v));
                    assert_eq!(uploaded, compared);
                    assert!(reference.geometry == trial.geometry);
                    assert_eq!(reference.guard, trial.guard);
                    assert_eq!(reference.fallback, trial.fallback);
                    for (a, b) in reference.patches.iter().zip(&trial.patches) {
                        assert_eq!((a.key, a.mask, a.heights), (b.key, b.mask, b.heights));
                    }
                    // Interrupt the guard, reverse, and also drain it fully.
                    if trial.deferred == 0 || (center == [-1, 0] && frame == 3) {
                        break;
                    }
                }
                if reference.anchor == [0, 0] && center == [0, 0] {
                    assert!(trial.shared_samples > before);
                }
            }
        }
    }
}

#[test]
fn cropped_groups_keep_every_quad_not_separated_by_a_frustum_plane() {
    use crate::{camera, render::Work};
    let mut w = Work::default();
    let mut before = 0;
    let mut after = 0;
    let mut old_calls = 0;
    let mut new_calls = 0;
    for (i, terrain) in [
        Terrain::classic(7),
        Terrain::islands(7),
        Terrain::islands(42),
    ]
    .into_iter()
    .enumerate()
    {
        for [ox, oz] in [[0, 0], [-16, 16], [208, -112]] {
            assert!(w.generate(terrain, ox, oz));
            for eye in [
                [0., 0.1, 0.],
                [15.99, 34., 8.],
                [8., 78.5, 8.],
                [7.5, 200., 11.],
                [4., 16., 16.],
            ] {
                for (yaw, pitch) in [
                    (0., 0.),
                    (1.57079, 0.125),
                    (-2.98, -0.51),
                    (1.4, -1.23),
                    (0.6, 0.57),
                ] {
                    let view = camera::view(eye, yaw, pitch);
                    let frustum = Frustum::new(&view, 512.);
                    let alt = Frustum::new(&camera::ge_view(view), 512.);
                    for x in (-6..=6).map(|x| 16 * x) {
                        for z in (-6..=6).map(|z| 16 * z) {
                            let mask = frustum.sections(x, z, w.mesh.height);
                            let (visible, cuts) = frustum.window(x, z, w.mesh.height);
                            assert_eq!(visible, mask);
                            if mask == 0 {
                                continue;
                            }
                            for i in 0..6 {
                                if mask & (1 << i) != 0 {
                                    assert_eq!(
                                        frustum.plane_limits(x, z, i),
                                        frustum.window_limits(x, z, i, cuts)
                                    );
                                }
                            }
                            let local = [eye[0] - x as f32, eye[1], eye[2] - z as f32];
                            let mut keep = Vec::new();
                            let mut old = Vec::new();
                            let index = |v: &[crate::render::Vertex]| {
                                (v.as_ptr() as usize - w.mesh.vertices.as_ptr() as usize)
                                    / size_of::<crate::render::Vertex>()
                                    / 4
                            };
                            w.mesh.filtered(
                                local,
                                |j| mask & (1 << j) != 0,
                                |v| {
                                    let start = index(v);
                                    old.extend(start..start + v.len() / 4);
                                    old_calls += 1;
                                },
                            );
                            w.mesh.cropped(
                                local,
                                mask,
                                |s| frustum.plane_limits(x, z, s),
                                |v| {
                                    let start = index(v);
                                    keep.extend(start..start + v.len() / 4);
                                    new_calls += 1;
                                },
                            );
                            before += old.len();
                            after += keep.len();
                            let mut visible = keep.into_iter().peekable();
                            for q in old {
                                if visible.peek() == Some(&q) {
                                    visible.next();
                                    continue;
                                }
                                let vertices = &w.mesh.vertices[q * 4..q * 4 + 4];
                                for camera in [&frustum, &alt] {
                                    assert!(
                                        camera.0.iter().any(|&[a, b, c, d, _]| vertices
                                            .iter()
                                            .all(|v| {
                                                let [u, h, w] = v.xyz.map(|t| t as f32);
                                                a * (u + x as f32) + b * h + c * (w + z as f32) + d
                                                    < -0.1
                                            })),
                                        "{i} {x} {z} {yaw} {pitch} {vertices:?}"
                                    );
                                }
                            }
                            assert!(visible.next().is_none());
                        }
                    }
                }
            }
        }
    }
    assert!(after > 0 && before > after && old_calls > 0 && new_calls > 0);
    extern crate std;
    std::println!("submitted quads {before} -> {after}, draws {old_calls} -> {new_calls}");
}

#[test]
fn publication_before_or_after_a_crossing_updates_only_the_surviving_owner() {
    use crate::edit::Edits;
    let t = Terrain::islands(7);
    let edits = Edits::default();
    let mut s = Stream::new(t, 2, 8 << 20);
    s.focus([0, 0], [0., 1.], [0.; 2]);
    s.preload_batch(&edits, 25, |_, _| {});
    let mut full = Horizon::new(256);
    let mut fast = Horizon::new(256);
    fast.enable_splice();
    fast.enable_packing();
    fast.enable_scroll_reuse(true);
    fast.enable_arrival();
    let mut check = |s: &Stream, swapped: bool| {
        let ptr = fast.skirts.as_ptr();
        let mut first = Vec::new();
        let mut second = Vec::new();
        full.sync(s, |v| first.push(v.to_vec()));
        fast.sync(s, |v| second.push(v.to_vec()));
        if swapped {
            assert_ne!(ptr, fast.skirts.as_ptr());
        }
        assert_eq!(fast.geometry, full.geometry);
        assert_eq!(fast.skirts, full.skirts);
        assert_eq!(first, second);
        assert_eq!((fast.fallback, fast.changes), (full.fallback, full.changes));
        assert!(fast
            .patches
            .iter()
            .zip(&full.patches)
            .all(|(a, b)| (a.mask, a.key) == (b.mask, b.key)));
    };
    check(&s, false);
    // Emulate a replacement on the outgoing side of the old square. The
    // slot is already empty when sync runs, so it cannot add any mask bit.
    s.last_slot = s.index([-2, 0]);
    s.stats.generated += 1;
    s.focus([1, 0], [0., 1.], [0.; 2]);
    assert!(s.slots[s.last_slot].key.is_none());
    check(&s, true);
    s.preload_batch(&edits, 25, |_, _| {});
    check(&s, false);
    // A rim edit that stays covered must not change the bit count.
    s.last_slot = s.index([0, 2]);
    s.slots[s.last_slot].rim[3] = [(89, 10); 16];
    s.stats.generated += 1;
    s.focus([0, 0], [0., 1.], [0.; 2]);
    check(&s, true);
    s.preload_batch(&edits, 25, |_, _| {});
    check(&s, false);
    // New key replaces another owner in the same ring slot.
    s.focus([-1, 0], [0., 1.], [0.; 2]);
    s.preload_batch(&edits, 1, |_, _| {});
    check(&s, true);
    // More than one publication invalidates the shortcut.
    s.focus([-1, -1], [0., 1.], [0.; 2]);
    s.preload_batch(&edits, 2, |_, _| {});
    check(&s, false);
}

#[test]
fn every_neighbour_pattern_replaces_private_scratch_and_preserves_extrema() {
    for distance in [512, 1024] {
        let t = Terrain::islands(73);
        let mut h = Horizon::new(distance);
        h.enable_splice();
        h.enable_packing();
        h.enable_scroll_reuse(true);
        h.enable_patch_sampling(true);
        h.enable_fringe();
        h.enable_columns();
        h.enable_perimeter();
        h.terrain = Some(t);
        let w = 64 / h.step as usize;
        for [x, z] in [[-4, -1], [3, 5], [-11, 19]] {
            let k = [x, z];
            let mut expected = [(0, 0); 81];
            let range = grid(t, k, h.step, &mut expected);
            let adjacent = [[x - 1, z], [x + 1, z], [x, z - 1], [x, z + 1]];
            for key in adjacent {
                h.rebuild(t, key, h.patch_index(key));
            }
            for mask in 0..16 {
                for (bit, key) in adjacent.into_iter().enumerate() {
                    let slot = h.patch_index(key);
                    h.patches[slot].key = (mask & (1 << bit) != 0).then_some(key);
                }
                let mut actual = [(-1, 0xffff); 81];
                assert_eq!(h.lattice_grid(t, k, &mut actual), range);
                for j in 0..=w {
                    let r = j * 9..=j * 9 + w;
                    assert_eq!(actual[r.clone()], expected[r]);
                }
            }
            // Same coordinates, different seed: old patch values cannot leak in.
            let other = Terrain::islands(8);
            let mut actual = [(0, 0); 81];
            let mut target = [(0, 0); 81];
            assert_eq!(
                h.lattice_grid(other, k, &mut actual),
                grid(other, k, h.step, &mut target)
            );
            assert_eq!(actual, target);
        }
    }
}
