use crate::graphics as ge;
use alloc::vec::Vec;
use farcraft::{
    camera,
    edit::Edits,
    lod::{FarVertex, Frustum, Horizon},
    pages::Pages,
    render::{self, Mesh, Vertex, Work, BATCH},
    stream::{Key, Stream},
    terrain::Terrain,
};
use psp::sys::*;
// The dynamic Call-list trial always submits immutable GPU copies. CPU-side
// slots, patch data and their allocations can then change before the fence.
struct Copies {
    detail: Pages<Vertex>,
    patches: Pages<FarVertex>,
    skirts: Pages<FarVertex>,
    marks: Pages<FarVertex>,
}
impl Copies {
    fn new(slots: usize, patches: usize) -> Self {
        Self {
            detail: Pages::new(slots),
            patches: Pages::new(patches),
            skirts: Pages::new(1),
            marks: Pages::new(1),
        }
    }
}
unsafe fn detail_upload(copies: &mut Option<Copies>, s: &Stream, i: usize) {
    let data = &s.slots[i].mesh.vertices;
    if !crate::replay::COPIED {
        ge::writeback(data);
        if sharing_enabled() {
            if let Some(m) = s.slots[i].upload_upper() {
                ge::writeback(&m.vertices);
            }
            if let Some(layer) = s.slots[i].upper() {
                ge::writeback(layer.private_vertices());
            }
        }
        return;
    }
    ge::writeback(copies.as_mut().unwrap().detail.upload(i, data));
}
unsafe fn sync(h: &mut Horizon, s: &Stream, copies: &mut Option<Copies>) {
    if !crate::replay::COPIED {
        h.sync(s, |v| ge::writeback(v));
        return;
    }
    let c = copies.as_mut().unwrap();
    // The standard Horizon has fixed, contiguous patches. Its only other
    // upload is the complete seam buffer. No grouped or incremental path.
    let patches = h.geometry.as_ptr_range();
    let stride = 16 * h.count;
    h.sync(s, |v| {
        if patches.contains(&v.as_ptr()) {
            let offset = (v.as_ptr() as usize - patches.start as usize) / size_of::<FarVertex>();
            assert!(v.len() == stride && offset % stride == 0);
            ge::writeback(c.patches.upload(offset / stride, v));
        } else {
            ge::writeback(c.skirts.upload(0, v));
        }
    });
}
pub struct Scene {
    pub animals: farcraft::wild::model::Pool,
    pub parcels: farcraft::actor::Parcels,
    pub junction: Option<farcraft::rail::Junction>,
    pub kiln: Option<farcraft::life::Kiln>,
    pub harvester: Option<farcraft::farm::Harvester>,
    pub sorter: Option<farcraft::depot::Sorter>,
    pub seed_status: Option<(farcraft::edit::Cell, u32, u8, farcraft::farm::Growth)>,
    pub den: Option<(farcraft::edit::Cell, u32, farcraft::wild::DenInfo)>,
    pub detail_warning: bool,
    pub(crate) placement_hint: Option<crate::game::PlacementHint>,
    pub fleet: farcraft::rail::model::Fleet,
    pub guest_us: u32,
    pub peer_cart: Option<[i32; 3]>,
    pub depot_x: [i32; 2],
    pub depot_us: u32,
    copies: Option<Copies>,
    portals: farcraft::portals::Visibility,
    order: Vec<Key>,
    pub(crate) near: Vec<farcraft::clip::Near>,
    pub(crate) pool: farcraft::clip::Pool,
    #[cfg(feature = "shallows")]
    pub(crate) shallows: farcraft::clip::shallows::Shallows,
    pub horizon: Option<Horizon>,
    pub daylight: u32,
    pub cull: bool,
    pub peak_fallback: usize,
    marks: farcraft::landmarks::Landmarks,
    pub stream: Option<Stream>,
    pub vertex_count: usize,
    pub late: u32,
    pub gaps: u32,
    pub worst_step: u32,
    #[cfg(feature = "postwait")]
    extra: [u32; 4],
    #[cfg(feature = "postwait")]
    first_pass: u32,
    #[cfg(feature = "carry")]
    allowance: farcraft::stream::MeshBudget,
    frame_start: u32,
    front_us: u32,
    pub profile: [u32; 4],
    #[cfg(feature = "timeline")]
    pub horizon_us: u32,
    pub guard_us: u32,
    #[cfg(feature = "tower")]
    pub cutter_mask: u8,
    pub edit_started: Option<u32>,
    pub edit_worst: u32,
    pub edit_batches: u32,
    pub chunks: Vec<(i32, i32, Mesh)>,
    indices: Vec<u16>,
    linear: Vec<Vec<Vertex>>,
    pixels: psp::Align16<[u8; farcraft::voxel::BYTES]>,
    palette: psp::Align16<[u32; 16]>,
}
pub(crate) fn pool_walls_enabled() -> bool {
    crate::SCENE == "play" && env!("PV_LINK") == "0" && option_env!("FC_POOL") != Some("off")
}
impl Scene {
    #[cfg(feature = "timeline")]
    pub fn terrain_counters(&self) -> (Key, u32, u32, u32) {
        let stream = self.stream.as_ref().unwrap();
        let h = self.horizon.as_ref().unwrap();
        (stream.center, stream.stats.generated, h.updates, h.changes)
    }

    #[cfg(feature = "local-tiles")]
    pub unsafe fn with_local_tiles() -> Self {
        let mut scene = Self::new();
        crate::storage::terrain_tiles(&mut scene.pixels.0);
        scene
    }

    pub fn new() -> Self {
        let palette = core::array::from_fn(|i| 0xff000000 | (150 + i as u32 * 7) * 0x010101);
        const PIXELS: [u8; farcraft::voxel::BYTES] = farcraft::voxel::atlas();
        Self {
            animals: Default::default(),
            parcels: Default::default(),
            junction: None,
            kiln: None,
            harvester: None,
            sorter: None,
            seed_status: None,
            den: None,
            detail_warning: false,
            placement_hint: None,
            fleet: Default::default(),
            guest_us: 0,
            peer_cart: None,
            depot_x: [0; 2],
            depot_us: 0,
            copies: None,
            chunks: Vec::new(),
            portals: Default::default(),
            order: Vec::new(),
            near: Vec::with_capacity(farcraft::clip::MAX_VERTICES),
            pool: Default::default(),
            #[cfg(feature = "shallows")]
            shallows: Default::default(),
            horizon: None,
            daylight: 0,
            cull: true,
            peak_fallback: 0,
            marks: Default::default(),
            stream: None,
            vertex_count: 0,
            late: 0,
            gaps: 0,
            worst_step: 0,
            #[cfg(feature = "postwait")]
            extra: [0; 4],
            #[cfg(feature = "postwait")]
            first_pass: 0,
            #[cfg(feature = "carry")]
            allowance: Default::default(),
            frame_start: 0,
            front_us: 0,
            profile: [0; 4],
            #[cfg(feature = "timeline")]
            horizon_us: 0,
            guard_us: 0,
            #[cfg(feature = "tower")]
            cutter_mask: 0,
            edit_started: None,
            edit_worst: 0,
            edit_batches: 0,
            indices: render::indices(),
            linear: Vec::new(),
            pixels: psp::Align16(PIXELS),
            palette: psp::Align16(palette),
        }
    }
    pub fn release_after_wait(&mut self) {
        if let Some(c) = &mut self.copies {
            c.detail.complete();
            c.patches.complete();
            c.marks.complete();
            c.skirts.complete();
        }
    }
    pub fn page_bytes(&self) -> usize {
        self.copies.as_ref().map_or(0, |c| {
            c.detail.peak_bytes()
                + c.patches.peak_bytes()
                + c.marks.peak_bytes()
                + c.skirts.peak_bytes()
        })
    }
    pub unsafe fn load(&mut self, t: Terrain) {
        let mut w = Work::default();
        for z in -3..=1 {
            for x in -2..=2 {
                assert!(w.generate(t, x * 16, z * 16));
                ge::writeback(&w.mesh.vertices);
                self.chunks
                    .push((x * 16, z * 16, core::mem::take(&mut w.mesh)));
            }
        }
        self.upload();
    }
    unsafe fn upload(&self) {
        ge::writeback(&self.indices);
        ge::writeback(&self.palette.0);
        ge::writeback(&self.pixels.0);
    }
    pub unsafe fn preload(&mut self, t: Terrain, center: Key, r: i32) {
        self.preload_with(t, center, r, &Edits::default());
    }
    pub unsafe fn preload_with(&mut self, t: Terrain, center: Key, r: i32, edits: &Edits) {
        self.begin_preload(t, center, r);
        self.finish_preload(r, edits);
    }
    pub unsafe fn preload_restored(&mut self, t: Terrain, center: Key, r: i32, edits: &mut Edits) {
        self.begin_preload(t, center, r);
        // Decode must keep the previous island intact until validation.
        // Now that its large buffers have retired, place the edit records
        // before the new mesh allocations. Preserve the first-edit reserve.
        #[cfg(feature = "spans")]
        if sharing_enabled()
            && effective_allocation() == Some("spans")
            && edits.0.len() >= farcraft::edit::MAX_EDITS / 4
        {
            let mut records = Vec::new();
            if records.try_reserve_exact(edits.0.capacity()).is_ok() {
                records.extend_from_slice(&edits.0);
                edits.0 = records;
            }
        }
        self.finish_preload(r, edits);
    }
    unsafe fn finish_preload(&mut self, r: i32, edits: &Edits) {
        // begin_preload retired the old horizon. Keep the ordinary terrain
        // layout unless the detailed meshes actually need the reserve.
        if r == 6 && grid_reserve_enabled() {
            self.stream
                .as_mut()
                .unwrap()
                .preload_balanced(edits, |s, i| {
                    detail_upload(&mut self.copies, s, i);
                });
        } else {
            self.load_chunks(edits, usize::MAX);
        }
    }
    fn reset_overlays(&mut self) {
        self.seed_status = None;
        self.den = None;
        self.pool = Default::default();
        #[cfg(feature = "shallows")]
        {
            self.shallows = Default::default();
        }
        self.edit_started = None;
        self.copies = None;
        self.marks = Default::default();
        self.fleet = Default::default();
        self.horizon = None;
    }
    // Only use this after the previous frame has retired. The previous
    // scene must still belong to the local player, with no pending edits.
    pub unsafe fn retain_island(
        &mut self,
        t: Terrain,
        center: Key,
        r: i32,
        old: &Edits,
        new: &Edits,
        retain_far: bool,
    ) -> Option<usize> {
        let stream = self.stream.as_mut()?;
        if crate::replay::COPIED || stream.radius != r {
            return None;
        }
        let kept = stream.retain_natural(t, center, old, new)?;
        // No useful detail to reuse. A cold load can borrow the grid
        // reserve without a second pass through a dense island.
        if kept == 0 && retain_far && grid_reserve_enabled() {
            return None;
        }
        let far = if retain_far {
            self.horizon.take()
        } else {
            None
        };
        self.reset_overlays();
        self.horizon = far;
        Some(kept)
    }
    // The previous frame has retired. No old slot is used after this point.
    pub unsafe fn begin_preload(&mut self, t: Terrain, center: Key, r: i32) {
        self.stream = None;
        self.reset_overlays();
        // Only PPSSPP image comparisons use the larger reference budget.
        let budget = if env!("PV_LINK") == "0"
            && matches!(
                option_env!("FC_RESTORE_TRIAL"),
                Some("reference" | "frustum")
            ) {
            32 << 20
        } else {
            farcraft::stream::DETAIL_LIMIT
        };
        let mut stream = Stream::new(t, r, budget);
        use farcraft::stream::Allocation;
        stream.allocation = match effective_allocation() {
            Some("packed") => Allocation::Pack,
            Some("planned" | "repeat" | "reference" | "frustum") => Allocation::Plan,
            #[cfg(feature = "span-five")]
            Some("spans")
                if sharing_enabled() && option_env!("FC_RESTORE_TRIAL") == Some("early-five") =>
            {
                Allocation::FiveSpans
            }
            #[cfg(feature = "spans")]
            Some("spans") if sharing_enabled() => {
                if early_sharing() {
                    Allocation::EarlySpans
                } else {
                    Allocation::Spans
                }
            }
            Some("shared" | "windowed") if sharing_enabled() => Allocation::Shared,
            Some("reserve" | "shared" | "windowed" | "spans") => Allocation::Defer,
            _ => Allocation::Grow,
        };
        if crate::RENDER == "occlusion" {
            stream.occlusion = Some(alloc::boxed::Box::new(farcraft::occlusion::Field::new(r)));
        }
        stream.path = match crate::detail_renderer() {
            "portals" => farcraft::stream::Path::Portals,
            "patchbits" => farcraft::stream::Path::PatchBits,
            "materials" => farcraft::stream::Path::Materials,
            "masks" | "splice-fused" => farcraft::stream::Path::Masked,
            "splice-crest" | "splice-arrival-crest" | "splice-next-crest" => {
                farcraft::stream::Path::Crest
            }
            "buried" => farcraft::stream::Path::Buried,
            "slices" | "adaptive" | "adaptive-15" | "carry" => farcraft::stream::Path::Sliced,
            _ => farcraft::stream::Path::Standard,
        };
        stream.focus(center, [0., -1.], [0.; 2]);
        self.order.clear();
        for z in -r..=r {
            for x in -r..=r {
                self.order.push([x, z]);
            }
        }
        self.order.sort_unstable_by_key(|[x, z]| x * x + z * z);
        self.stream = Some(stream);
        self.upload();
    }
    // Stop only between whole chunks so a single mesh never spans
    // two incoming snapshots. The caller holds changes until first draw.
    pub unsafe fn load_chunks(&mut self, edits: &Edits, count: usize) -> usize {
        self.stream
            .as_mut()
            .unwrap()
            .preload_batch(edits, count, |stream, i| {
                if !crate::replay::COPIED {
                    detail_upload(&mut self.copies, stream, i);
                }
            })
    }
    // Call after load_chunks (or the full retry). A retained horizon
    // is private until its detail mask and boundaries have been replaced.
    pub unsafe fn restore_view(&mut self) -> usize {
        let stream = self.stream.as_ref().unwrap();
        if let Some(h) = &mut self.horizon {
            if h.retain_standard(stream) {
                self.cull = true;
                sync(h, stream, &mut self.copies);
                return h.patches.len();
            }
        }
        self.horizon = None;
        self.extend(512, true);
        0
    }
    pub unsafe fn extend(&mut self, distance: i32, cull: bool) {
        self.cull = cull;
        let reserved = self.stream.as_ref().unwrap().uses_grid_reserve();
        debug_assert!(!reserved || distance == 512 && grid_reserve_enabled());
        let mut h = if crate::RENDER == "gridfar" || reserved {
            Horizon::shared_grid(distance)
        } else if crate::RENDER == "tileedges" && cull {
            Horizon::tile_edges(distance, self.stream.as_ref().unwrap().terrain)
        } else if crate::RENDER == "border" && cull {
            Horizon::border(distance, self.stream.as_ref().unwrap().terrain)
        } else if crate::RENDER == "lattice" && cull {
            Horizon::lattice(distance)
        } else if matches!(crate::RENDER, "rim" | "guard") && cull {
            Horizon::rolling(distance)
        } else if matches!(crate::RENDER, "seams" | "balanced") && cull {
            Horizon::cached(distance)
        } else {
            Horizon::new(distance)
        };
        #[cfg(feature = "footprint")]
        if matches!(crate::RENDER, "footprint" | "splice-mask") && cull {
            h.enable_footprint();
        }
        #[cfg(any(feature = "fringe", feature = "splice"))]
        // Dense islands can trade patch vertices for detailed meshes.
        // The shared grid does not use the per-chunk corner layout.
        let horizon_mode = if reserved {
            "stable"
        } else {
            crate::horizon_renderer()
        };
        #[cfg(feature = "fringe")]
        if matches!(
            horizon_mode,
            "fringe"
                | "splice-fringe"
                | "splice-queue"
                | "splice-prepare"
                | "splice-columns"
                | "splice-lead"
                | "splice-strips"
                | "splice-lead-strips"
                | "splice-cross"
        ) && cull
        {
            h.enable_fringe();
        }
        #[cfg(feature = "splice")]
        if cull && (horizon_mode == "splice" || horizon_mode.starts_with("splice-")) {
            h.enable_splice();
            #[cfg(feature = "splice-pack")]
            if !matches!(
                horizon_mode,
                "splice" | "splice-mask" | "splice-rows" | "splice-fringe"
            ) {
                h.enable_packing();
            }
            #[cfg(feature = "splice-scroll")]
            if matches!(
                horizon_mode,
                "splice-scroll"
                    | "splice-retire"
                    | "splice-lattice"
                    | "splice-shade"
                    | "splice-queue"
                    | "splice-prepare"
                    | "splice-columns"
                    | "splice-lead"
                    | "splice-strips"
                    | "splice-lead-strips"
                    | "splice-cross"
            ) {
                h.enable_scroll_reuse(horizon_mode != "splice-scroll");
                #[cfg(feature = "splice-arrival")]
                if matches!(
                    crate::detail_renderer(),
                    "splice-arrival" | "splice-next" | "splice-arrival-crest" | "splice-next-crest"
                ) {
                    h.enable_arrival();
                }
            }
            #[cfg(feature = "splice-lattice")]
            if matches!(
                horizon_mode,
                "splice-lattice"
                    | "splice-shade"
                    | "splice-queue"
                    | "splice-prepare"
                    | "splice-columns"
                    | "splice-lead"
                    | "splice-strips"
                    | "splice-lead-strips"
                    | "splice-cross"
            ) {
                h.enable_patch_sampling(horizon_mode != "splice-lattice");
            }
            #[cfg(feature = "splice-columns")]
            if matches!(
                horizon_mode,
                "splice-columns"
                    | "splice-lead"
                    | "splice-strips"
                    | "splice-lead-strips"
                    | "splice-cross"
            ) {
                h.enable_columns();
                #[cfg(feature = "splice-perimeter")]
                if matches!(
                    crate::seam_renderer(),
                    "splice-perimeter" | "splice-neighbors" | "splice-corners" | "splice-slopes"
                ) {
                    h.enable_perimeter();
                }
                #[cfg(feature = "splice-strips")]
                if matches!(
                    horizon_mode,
                    "splice-strips" | "splice-lead-strips" | "splice-cross"
                ) {
                    h.enable_strips();
                }
            }
            #[cfg(feature = "splice-rows")]
            if matches!(
                crate::seam_renderer(),
                "splice-rows" | "splice-neighbors" | "splice-corners" | "splice-slopes"
            ) {
                h.enable_seam_rows();
                #[cfg(feature = "splice-corners")]
                if matches!(crate::seam_renderer(), "splice-corners" | "splice-slopes") {
                    h.enable_tile_edges();
                    #[cfg(feature = "splice-slopes")]
                    if crate::seam_renderer() == "splice-slopes" {
                        h.enable_linear_edges();
                    }
                }
            }
        }
        #[cfg(feature = "splice-xz")]
        if !reserved && matches!(crate::RENDER, "splice-xz" | "splice-quads") {
            h.keep_local_axes();
        }
        if matches!(crate::RENDER, "origin" | "batch") {
            h.group(crate::RENDER == "batch");
        }
        if matches!(crate::RENDER, "water" | "projected") {
            h.simplify_water();
            ge::writeback(&h.fan);
        }
        let stream = self.stream.as_ref().unwrap();
        if crate::replay::COPIED {
            self.copies = Some(Copies::new(stream.slots.len(), h.patches.len()));
            for i in 0..stream.slots.len() {
                detail_upload(&mut self.copies, stream, i);
            }
        }
        #[cfg(feature = "play-preview")]
        crate::emit(if reserved {
            "FC GRID SHARED\n"
        } else {
            "FC GRID PATCHES\n"
        });
        sync(&mut h, stream, &mut self.copies);
        ge::writeback(&h.strip);
        if let Some(grid) = &h.grid {
            ge::writeback(&grid.triangles);
        }
        if crate::RENDER == "linear" {
            // Immutable for the entire fixed-scene trial. Keep original quads
            // for identical slice selection and near-plane corrections.
            self.linear = self
                .meshes()
                .map(|(_, _, m, _)| {
                    let mut v = Vec::with_capacity(m.quads() * 6);
                    for q in m.vertices.chunks_exact(4) {
                        v.extend([0, 1, 2, 2, 1, 3].map(|i| q[i]));
                    }
                    ge::writeback(&v);
                    v
                })
                .collect();
        }
        if crate::VIEW == "fixed" {
            self.marks
                .update(self.stream.as_ref().unwrap(), &Edits::default(), true);
            ge::writeback(&self.marks.vertices);
        }
        self.horizon = Some(h);
    }
    pub unsafe fn update(
        &mut self,
        center: Key,
        forward: [f32; 2],
        motion: [f32; 2],
        sliced: bool,
        edits: &Edits,
        cache: Option<(Key, &farcraft::terrain::Tile)>,
    ) {
        let t = crate::clock();
        self.frame_start = t;
        let stream = self.stream.as_mut().unwrap();
        stream.focus(center, forward, motion);
        // One new mesh or 8 ms of work. The batch experiment can
        // additionally upload ready matches within this same budget.
        #[cfg(feature = "tower")]
        {
            self.cutter_mask = 0;
        }
        let editing = self.edit_started.is_some();
        // An edited mesh may be prepared privately after submission. The
        // preceding wait has retired the old mesh before this publish.
        let overlap = self.horizon.is_some() && (!editing || background_edit());
        if overlap {
            if let Some(i) = stream.publish(edits) {
                detail_upload(&mut self.copies, stream, i);
            }
        }
        let budget = if editing { 8000 } else { 4000 };
        let mut n = 0;
        while !overlap && stream.pending() > 0 {
            let t0 = crate::clock();
            let index = if stream.surveying() { 0 } else { 1 };
            let done = stream.step_cached(edits, cache);
            self.profile[index] = self.profile[index].wrapping_add(crate::clock().wrapping_sub(t0));
            if let Some(i) = done {
                detail_upload(&mut self.copies, stream, i);
                #[cfg(feature = "tower")]
                if crate::VIEW == "tower-lines" {
                    if let Some([x @ 0..=2, 0]) = stream.slots[i].key {
                        self.cutter_mask |= 1 << x;
                    }
                }
                if editing {
                    #[cfg(any(
                        feature = "tower-bank",
                        feature = "play-bank",
                        feature = "lava-batch"
                    ))]
                    let again = (cfg!(feature = "lava-batch")
                        || matches!(crate::RENDER, "sky-batch" | "sky-rims" | "sky-initial")
                        || (cfg!(feature = "play-bank")
                            && matches!(env!("FC_LIGHTING"), "batch" | "initial")))
                        && stream.next_is_retired(edits);
                    #[cfg(not(any(
                        feature = "tower-bank",
                        feature = "play-bank",
                        feature = "lava-batch"
                    )))]
                    let again = false;
                    if !again {
                        break;
                    }
                }
            }
            n += 1;
            if sliced && (n >= 6 || crate::clock().wrapping_sub(t) >= budget) {
                break;
            }
        }
        if let Some(h) = &mut self.horizon {
            let t0 = crate::clock();
            sync(h, stream, &mut self.copies);
            #[cfg(feature = "timeline")]
            {
                self.horizon_us = crate::clock().wrapping_sub(t0);
            }
            let changed = if matches!(crate::RENDER, "ranges" | "words")
                || (crate::SCENE == "play" && env!("PV_LINK") == "0")
            {
                self.marks.indexed(stream, edits, editing)
            } else {
                self.marks.update(stream, edits, editing)
            };
            if changed {
                if crate::replay::COPIED {
                    ge::writeback(
                        self.copies
                            .as_mut()
                            .unwrap()
                            .marks
                            .upload(0, &self.marks.vertices),
                    );
                } else {
                    ge::writeback(&self.marks.vertices);
                }
            }
            self.profile[2] = self.profile[2].wrapping_add(crate::clock().wrapping_sub(t0));
            self.peak_fallback = self.peak_fallback.max(h.fallback);
        }
        if let Some(start) = self.edit_started {
            if !stream.pending_edits() {
                self.edit_started = None;
                // A deferred replacement still has a dirty resident mesh.
                // Do not count that batch as successfully displayed.
                if !stream.detail_limited || stream.slots.iter().all(|s| s.dirty_sections == 0) {
                    self.edit_batches += 1;
                    self.edit_worst = self.edit_worst.max(crate::clock().wrapping_sub(start));
                }
            }
        }
        self.front_us = crate::clock().wrapping_sub(t);
        self.worst_step = self.worst_step.max(self.front_us);
        if stream.pending() > 0 {
            self.late += 1;
        }
        if !stream.has(center) {
            self.gaps += 1;
        }
    }
    /// One private mesh at most, between GU submission and the finish fence.
    pub fn prepare_next(&mut self, g: &farcraft::play::Game) {
        if crate::RENDER == "predict" && self.edit_started.is_none() {
            let s = self.stream.as_mut().unwrap();
            if !s.preparing() && !s.ready() {
                let start = crate::clock();
                s.predict(g.player.pos, g.player.velocity, &g.edits);
                self.profile[0] += crate::clock().wrapping_sub(start);
                // Count the survey against this frame by resuming next frame.
                return;
            }
        }
        let horizon_mode = if cfg!(feature = "play-preview")
            && self.horizon.as_ref().is_some_and(|h| h.grid.is_some())
        {
            "stable"
        } else {
            crate::horizon_renderer()
        };
        let lead = matches!(
            horizon_mode,
            "splice-lead" | "splice-lead-strips" | "splice-cross"
        );
        let guard = lead || matches!(horizon_mode, "guard" | "splice-prepare");
        let begin = if guard { crate::clock() } else { 0 };
        self.prepare_step(&g.edits, Some((g.origin, &g.tile)));
        if guard && self.edit_started.is_none() {
            if let Some(h) = self.horizon.as_mut().filter(|h| {
                if horizon_mode == "splice-cross" {
                    true
                } else if lead {
                    h.deferred == 0
                } else {
                    h.deferred > 0
                }
            }) {
                let t = crate::clock();
                let budget = env!("FC_BUDGET").parse::<u32>().unwrap() * 1000;
                // Prioritize detail. The queued lattice experiment may spend
                // spare time only when both budgets have a millisecond left.
                let room = budget.saturating_sub(t.wrapping_sub(begin));
                let allowed = if lead || horizon_mode == "splice-prepare" {
                    room >= 1_000 && t.wrapping_sub(self.frame_start) <= 14_500
                } else {
                    room >= 3_000
                };
                if allowed {
                    if lead {
                        // Include even the checks that predict no crossing.
                        #[cfg(feature = "splice-lead")]
                        if matches!(
                            crate::detail_renderer(),
                            "splice-next" | "splice-next-crest"
                        ) {
                            #[cfg(feature = "splice-prefix")]
                            if matches!(
                                crate::RENDER,
                                "splice-early" | "splice-xz" | "splice-quads"
                            ) {
                                h.predict_early(g.terrain, g.player);
                            } else {
                                h.predict_strip(g.terrain, g.player);
                            }
                            #[cfg(not(feature = "splice-prefix"))]
                            h.predict_next_tick(g.terrain, g.player);
                        } else if horizon_mode == "splice-cross" && h.deferred > 0 {
                            h.prepare_crossing(g.terrain, g.player);
                        } else {
                            h.anticipate(g.terrain, g.player);
                        }
                    } else {
                        h.prepare_guard(g.terrain);
                    }
                    self.guard_us += crate::clock().wrapping_sub(t);
                    self.worst_step = self
                        .worst_step
                        .max(self.front_us + crate::clock().wrapping_sub(begin));
                }
            }
        }
    }
    pub fn prepare_step(&mut self, edits: &Edits, cache: Option<(Key, &farcraft::terrain::Tile)>) {
        // A flight calls this once per frame, including after the queue drains.
        // Idle frames earn credit but cannot accumulate an unbounded burst.
        #[cfg(feature = "carry")]
        let credit = self
            .allowance
            .begin(env!("FC_BUDGET").parse::<u32>().unwrap() * 1000);
        #[cfg(feature = "carry")]
        if credit == 0 {
            return;
        }
        let s = self.stream.as_mut().unwrap();
        if (self.edit_started.is_some() && !background_edit()) || !s.preparing() {
            return;
        }
        let start = crate::clock();
        #[cfg(not(feature = "carry"))]
        let budget = env!("FC_BUDGET").parse::<u32>().unwrap() * 1000;
        #[cfg(feature = "carry")]
        let budget = credit;
        let sliced = s.path == farcraft::stream::Path::Sliced;
        let budget = if self.edit_started.is_some() && crate::SCENE == "play" {
            // PPSSPP comparisons only. A completed stage is the yield point,
            // so one expensive lighting pass can exceed the soft limit.
            #[cfg(feature = "play-timing")]
            let edit_limit = match option_env!("FC_EDIT_MS") {
                Some("2") => 2_000,
                Some("4") => 4_000,
                Some("6") => 6_000,
                _ => 8_000,
            };
            #[cfg(not(feature = "play-timing"))]
            let edit_limit = 8_000;
            budget.min(edit_limit)
        } else if matches!(crate::RENDER, "adaptive" | "adaptive-15" | "carry") {
            // PPSSPP bend trial only. A running stage may still overrun
            // the target before the next yield point.
            let target: u32 = if crate::RENDER == "adaptive-15" {
                15_000
            } else {
                15_500
            };
            let slack = target.saturating_sub(start.wrapping_sub(self.frame_start));
            // Never starve an old frontier under sustained pressure.
            let floor = match s.pending() {
                0..=3 => 2000,
                4..=10 => 4000,
                _ => 6000,
            };
            budget.min(slack.max(floor))
        } else {
            budget
        };
        for _ in 0..if sliced { 43 } else { 7 } {
            let t0 = crate::clock();
            let index = if s.surveying() { 0 } else { 1 };
            s.prepare(edits, cache);
            self.profile[index] = self.profile[index].wrapping_add(crate::clock().wrapping_sub(t0));
            if s.ready() {
                break;
            }
            let now = crate::clock();
            if now.wrapping_sub(start) >= budget {
                break;
            }
            #[cfg(feature = "play-preview")]
            if option_env!("FC_EDIT_MS") == Some("auto")
                && self.edit_started.is_some()
                && s.defer_next_edit(now.wrapping_sub(self.frame_start), now.wrapping_sub(t0))
            {
                break;
            }
        }
        let us = crate::clock().wrapping_sub(start);
        #[cfg(feature = "carry")]
        self.allowance.charge(us);
        self.worst_step = self.worst_step.max(self.front_us + us);
        #[cfg(feature = "postwait")]
        {
            self.first_pass = us;
        }
    }
    /// Publish a prepared mesh, then start at most one more private job.
    /// The next sync sees both publications if the second one completes.
    ///
    /// # Safety
    /// The finish fence must have retired all GE reads of the resident slots.
    #[cfg(feature = "postwait")]
    pub unsafe fn post_wait(&mut self, g: &farcraft::play::Game, fence: u32) {
        if !matches!(crate::RENDER, "postwait" | "postwait30") || self.edit_started.is_some() {
            return;
        }
        let elapsed = fence.wrapping_sub(self.frame_start);
        // Leave room for HUD, swap and the last indivisible stage.
        let room = if crate::RENDER == "postwait30" {
            // Quality only. Keep the combined preparation target at 14 ms
            // while allowing up to two refresh intervals for the whole frame.
            30_000u32
                .saturating_sub(elapsed)
                .min(14_000u32.saturating_sub(self.first_pass))
        } else {
            14_000u32.saturating_sub(elapsed)
        };
        let s = self.stream.as_mut().unwrap();
        if room < 2_500 || !s.ready() || s.pending() < 2 {
            return;
        }
        let begin = crate::clock();
        let Some(i) = s.publish(&g.edits) else { return };
        detail_upload(&mut self.copies, s, i);
        self.extra[0] += 1;
        for _ in 0..7 {
            let t = crate::clock();
            let survey = s.surveying();
            let allowance = if survey { 2_200 } else { 1_600 };
            if t.wrapping_sub(begin) + allowance > room {
                break;
            }
            s.prepare(&g.edits, Some((g.origin, &g.tile)));
            self.profile[usize::from(!survey)] += crate::clock().wrapping_sub(t);
            self.extra[1] += 1;
            if s.ready() {
                self.extra[2] += 1;
                break;
            }
            if s.surveying() {
                break;
            }
        }
        let extra = crate::clock().wrapping_sub(begin);
        self.extra[3] += extra;
        self.worst_step = self.worst_step.max(self.front_us + self.first_pass + extra);
    }
    #[cfg(feature = "postwait")]
    pub fn report_post_wait(&self) {
        use alloc::string::String;
        use core::fmt::Write;
        let [started, steps, ready, us] = self.extra;
        let mut line = String::new();
        writeln!(line, "FC POSTWAIT {started} {steps} {ready} {us}").unwrap();
        crate::emit(&line);
    }
    fn meshes(&self) -> impl Iterator<Item = (i32, i32, &Mesh, usize)> {
        let fixed = self.chunks.iter().map(|(x, z, m)| (*x, *z, m, 0));
        fixed.chain(self.stream.iter().flat_map(move |s| {
            let n = 2 * s.radius + 1;
            s.slots.iter().enumerate().filter_map(move |(i, slot)| {
                let slot = if crate::RENDER == "order" {
                    let [x, z] = self.order[i];
                    &s.slots[((z + s.center[1]).rem_euclid(n) * n + (x + s.center[0]).rem_euclid(n))
                        as usize]
                } else {
                    slot
                };
                let [x, z] = slot.key?;
                Some((
                    (x - s.center[0]) * 16,
                    (z - s.center[1]) * 16,
                    &slot.mesh,
                    i,
                ))
            })
        }))
    }
    pub unsafe fn frame(&mut self, eye: [f32; 3], yaw: f32, pitch: f32) -> (usize, usize) {
        self.draw_scene(
            eye,
            yaw,
            pitch,
            #[cfg(feature = "lava-current")]
            None,
        )
    }
    pub(crate) unsafe fn draw_scene(
        &mut self,
        eye: [f32; 3],
        yaw: f32,
        pitch: f32,
        #[cfg(feature = "lava-current")] game: Option<&farcraft::play::Game>,
    ) -> (usize, usize) {
        #[cfg(feature = "lava-current")]
        let mut scrolls = render::molten::LIMIT;
        let submission = crate::clock();
        let night = 15 - farcraft::light::sky(self.daylight);
        let sky = if night > 8 { 0xffaa8069 } else { 0xffe8d8b3 };
        let view = camera::view(eye, yaw, pitch);
        ge::begin(sky, view);
        let clip_view = if env!("FC_CLIP") == "ge" {
            camera::ge_view(view)
        } else {
            view
        };
        if self.horizon.is_some() {
            crate::sky::cycle(yaw, pitch, sky, self.daylight);
        }
        self.vertex_count = 0;
        if crate::VIEW == "sky" {
            self.profile[3] += crate::clock().wrapping_sub(submission);
            return (0, 0);
        }
        sceGuEnable(GuState::Fog);
        let far = self.horizon.as_ref().map_or(95., |h| h.distance as f32);
        let frustum = Frustum::new(&view, far);
        // The CPU repair pass must reach the same plane as the GE, even
        // for terrain triangles straddling the camera just above the pool.
        let clip_near = if pool_walls_enabled() {
            self.pool.projection_near()
        } else {
            0.30
        };
        if self.horizon.is_some() {
            ge::matrix(
                MatrixMode::Projection,
                camera::perspective(clip_near, far + 100.),
            );
            sceGuFog(far * 0.34, far, sky);
        } else {
            sceGuFog(35., 95., sky);
        }
        let draw_detail = crate::VIEW != "faronly" && crate::TERRAIN_PASS != "horizon";
        let draw_horizon = crate::VIEW != "nearonly" && crate::TERRAIN_PASS != "detail";
        if draw_detail {
            ge::texture(
                TexturePixelFormat::PsmT4,
                false,
                self.pixels.0.as_ptr().cast(),
                self.palette.0.as_ptr().cast(),
            );
            ge::counted_texture();
            sceGuTexImage(
                MipmapLevel::None,
                32,
                farcraft::voxel::HEIGHT as i32,
                32,
                self.pixels.0.as_ptr().cast(),
            );
            sceGuTexScale(4., 128. / farcraft::voxel::HEIGHT as f32);
            sceGuTexFlush();
        }
        if crate::RENDER == "occlusion" {
            let s = self.stream.as_mut().unwrap();
            s.occlusion
                .as_mut()
                .unwrap()
                .update(s.center, &s.slots, eye);
        }
        if crate::RENDER == "portals" {
            self.portals.update(self.stream.as_ref().unwrap(), eye[1]);
        }
        let mut clip_splits = 24;
        let mut near = core::mem::take(&mut self.near);
        near.clear();
        #[cfg(feature = "shallows")]
        let mut shallows = core::mem::take(&mut self.shallows);
        let mut calls = 0;
        let mut faces = 0;
        let mut extra = 0;
        let mut detail_format = ge::TerrainFormat::new(
            VertexType::TEXTURE_8BIT
                | VertexType::COLOR_5650
                | VertexType::VERTEX_8BIT
                | VertexType::INDEX_16BIT,
        );
        let mut detail_models = ge::TerrainModels::new(128.);
        // The second PPSSPP reference isolates the draw cost of splitting
        // ranges by applying exactly the same plane cuts without sharing.
        let clip_dense = option_env!("FC_RESTORE_TRIAL") == Some("frustum")
            || (sharing_enabled()
                && matches!(effective_allocation(), Some("windowed" | "spans"))
                && self.stream.as_ref().is_some_and(|s| s.shared_bytes() != 0));
        let window = matches!(
            crate::RENDER,
            "window"
                | "sky-window"
                | "sky-cycle"
                | "sky-shallows"
                | "sky-fair"
                | "sky-bank"
                | "sky-batch"
                | "sky-rims"
                | "sky-initial"
        );
        let by_section = window || matches!(crate::RENDER, "slabs" | "sky-slabs" | "occlusion");
        for (index, (x, z, mesh, slot_id)) in self.meshes().enumerate() {
            if !draw_detail {
                break;
            }
            let mut slabs = 63;
            let mut cuts = 0;
            if self.horizon.is_some() && self.cull {
                if (clip_dense || by_section || crate::RENDER == "crop") && calls < 800 {
                    if clip_dense || window {
                        (slabs, cuts) = frustum.window(x, z, mesh.height);
                    } else {
                        slabs = frustum.sections(x, z, mesh.height);
                    }
                    if crate::RENDER == "occlusion" {
                        slabs &= self
                            .stream
                            .as_ref()
                            .unwrap()
                            .occlusion
                            .as_ref()
                            .unwrap()
                            .sections(slot_id);
                    }
                    if slabs == 0 {
                        continue;
                    }
                } else if !frustum.intersects(x, z, 16, [0, mesh.height]) {
                    continue;
                }
            }
            detail_models.set([x as f32, 0., z as f32]);
            // Bound per-list command count even for heavily edited terrain.
            let selective = self.horizon.is_some() && self.cull && calls < 800;
            let mut raw = |v: &[Vertex]| {
                let v = if crate::replay::COPIED {
                    let c = self.copies.as_ref().unwrap();
                    let offset = (v.as_ptr() as usize - mesh.vertices.as_ptr() as usize)
                        / size_of::<Vertex>();
                    &c.detail.get(slot_id)[offset..offset + v.len()]
                } else {
                    v
                };
                for chunk in v.chunks(BATCH * 4) {
                    if crate::RENDER == "linear" {
                        let offset = (chunk.as_ptr() as usize - mesh.vertices.as_ptr() as usize)
                            / size_of::<Vertex>()
                            / 4
                            * 6;
                        let count = chunk.len() / 4 * 6;
                        let data = &self.linear[index][offset..offset + count];
                        sceGuDrawArray(
                            GuPrimitive::Triangles,
                            VertexType::TEXTURE_8BIT
                                | VertexType::COLOR_5650
                                | VertexType::VERTEX_8BIT,
                            count as i32,
                            core::ptr::null(),
                            data.as_ptr().cast(),
                        );
                        extra += count - chunk.len();
                    } else {
                        sceGuDrawArray(
                            GuPrimitive::Triangles,
                            detail_format.next(),
                            (chunk.len() / 4 * 6) as i32,
                            self.indices.as_ptr().cast(),
                            chunk.as_ptr().cast(),
                        );
                    }
                    calls += 1;
                    faces += chunk.len() / 4;
                }
            };
            let mut submit = |v: &[Vertex]| {
                if self.horizon.is_some() {
                    if env!("FC_CLIP") == "single" {
                        return farcraft::clip::repair_once(
                            &mut near,
                            v,
                            [x, z],
                            eye,
                            &clip_view,
                            clip_near,
                            &mut clip_splits,
                            &mut raw,
                        );
                    }
                    if env!("FC_CLIP") == "overlap" {
                        farcraft::clip::repair_with::<true>(
                            &mut near, v, x, z, eye, &clip_view, clip_near,
                        );
                    } else {
                        farcraft::clip::repair_with::<false>(
                            &mut near, v, x, z, eye, &clip_view, clip_near,
                        );
                    }
                }
                raw(v);
            };
            #[cfg(feature = "lava-current")]
            let lava = || {
                let g = game?;
                if x.abs() > 16 || z.abs() > 16 {
                    return None;
                }
                let slot = self.stream.as_ref()?.slots.get(slot_id)?;
                let key = slot.key?;
                if slot.dirty_sections != 0 {
                    return None;
                }
                let region = g.sim.regions.get(&key)?;
                if cfg!(feature = "lava-streams") && !render::molten::candidate(region) {
                    return None;
                }
                Some((g, key))
            };
            #[cfg(feature = "lava-streams")]
            let active = lava();
            #[cfg(feature = "lava-current")]
            let mut submit = |v: &[Vertex]| {
                use render::molten::{filter, Span};
                if scrolls == 0 {
                    return submit(v);
                }
                #[cfg(not(feature = "lava-streams"))]
                let active = lava();
                let Some((g, key)) = active else {
                    return submit(v);
                };
                filter(&g.sim, g.ticks, key, v, &mut scrolls, |span| match span {
                    Span::Resident(original) => submit(original),
                    Span::Moving(face) => {
                        // Stable, indexed PPSSPP trial only. Just like the
                        // actor vertices, this copy lives until list completion.
                        let storage =
                            sceGuGetMemory(size_of::<[Vertex; 4]>() as i32).cast::<[Vertex; 4]>();
                        storage.write(face);
                        submit(&*storage);
                    }
                });
            };
            #[cfg(feature = "shallows")]
            let mut submit =
                |v: &[Vertex]| shallows.filter(v, x, z, &clip_view, clip_near, &mut submit);
            if selective {
                let local = [eye[0] - x as f32, eye[1], eye[2] - z as f32];
                if clip_dense {
                    let mut visible = |m: &Mesh| {
                        if cuts != 0 {
                            m.cropped(
                                local,
                                slabs,
                                |i| frustum.window_limits(x, z, i, cuts),
                                &mut submit,
                            );
                        } else {
                            m.filtered(local, |i| slabs & (1 << i) != 0, &mut submit);
                        }
                    };
                    visible(mesh);
                    if let Some(m) = self.stream.as_ref().and_then(|s| s.slots[slot_id].upper()) {
                        m.visible(
                            local,
                            slabs,
                            cuts != 0,
                            |i| frustum.window_limits(x, z, i, cuts),
                            submit,
                        );
                    }
                } else if crate::RENDER == "crop" {
                    mesh.cropped(local, slabs, |i| frustum.plane_limits(x, z, i), submit);
                } else if window && cuts != 0 {
                    mesh.cropped(
                        local,
                        slabs,
                        |i| frustum.window_limits(x, z, i, cuts),
                        submit,
                    );
                } else if by_section {
                    mesh.filtered(local, |i| slabs & (1 << i) != 0, submit);
                } else if matches!(crate::RENDER, "sections" | "balanced" | "portals") {
                    let visible = if crate::RENDER == "portals" {
                        self.portals.sections(self.stream.as_ref().unwrap(), x, z)
                    } else {
                        63
                    };
                    mesh.filtered(
                        local,
                        |i| {
                            visible & (1 << i) != 0
                                && frustum.intersects(x, z, 16, [i as u8 * 16, (i as u8 + 1) * 16])
                        },
                        submit,
                    );
                } else {
                    mesh.facing(local, &mut submit);
                    if sharing_enabled() {
                        if let Some(m) = self.stream.as_ref().and_then(|s| s.slots[slot_id].upper())
                        {
                            m.visible(local, 63, false, |_| [[0.; 2]; 3], submit);
                        }
                    }
                }
            } else {
                submit(&mesh.vertices);
                if sharing_enabled() {
                    if let Some(m) = self.stream.as_ref().and_then(|s| s.slots[slot_id].upper()) {
                        m.all(submit);
                    }
                }
            }
        }
        detail_format.finish();
        if pool_walls_enabled() {
            faces += self.pool.submit(&mut near, &clip_view);
        }
        #[cfg(feature = "shallows")]
        {
            shallows.finish();
            self.shallows = shallows;
            let beds = &self.shallows.beds;
            if !beds.is_empty() {
                water_pass(beds, view, &self.shallows);
                calls += 1;
                extra += beds.len();
            }
            if !self.shallows.surfaces.is_empty() {
                calls += 1;
                extra += self.shallows.surfaces.len();
            }
        }
        if !near.is_empty() {
            ge::writeback(&near);
            let identity = camera::model(1., [0.; 3]);
            ge::matrix(MatrixMode::View, identity);
            ge::matrix(MatrixMode::Model, identity);
            sceGuDrawArray(
                GuPrimitive::Triangles,
                VertexType::TEXTURE_32BITF | VertexType::COLOR_8888 | VertexType::VERTEX_32BITF,
                near.len() as i32,
                core::ptr::null(),
                near.as_ptr().cast(),
            );
            ge::matrix(MatrixMode::View, view);
            calls += 1;
        }
        self.vertex_count = near.len() + extra;
        self.near = near;
        sceGuDisable(GuState::Texture2D);
        if let Some(h) = self.horizon.as_ref().filter(|_| draw_horizon) {
            let s = self.stream.as_ref().unwrap();
            let mut saved_vertices = 0;
            let mut far_format = ge::TerrainFormat::new(
                VertexType::COLOR_5650 | VertexType::VERTEX_16BIT | VertexType::INDEX_16BIT,
            );
            let mut far_models = ge::TerrainModels::new(2048.);
            let mut submit =
                |v: &[FarVertex], run: usize, fan: bool, tiles: Option<(usize, usize)>| {
                    if let Some((first, len)) = tiles {
                        let grid = h.grid.as_ref().unwrap();
                        let (indices, unique) = grid.run(first, len);
                        let (primitive, indices) = if len == 16 {
                            (GuPrimitive::TriangleStrip, &h.strip[..])
                        } else {
                            (GuPrimitive::Triangles, indices)
                        };
                        sceGuDrawArray(
                            primitive,
                            far_format.next(),
                            indices.len() as i32,
                            indices.as_ptr().cast(),
                            v.as_ptr().cast(),
                        );
                        faces += len * h.count / 4;
                        saved_vertices += len * h.count - unique;
                        calls += 1;
                        return;
                    }
                    if fan {
                        sceGuDrawArray(
                            GuPrimitive::TriangleFan,
                            far_format.next(),
                            h.fan.len() as i32,
                            h.fan.as_ptr().cast(),
                            v.as_ptr().cast(),
                        );
                        let equivalents = (h.fan.len() - 2) / 2;
                        faces += equivalents;
                        saved_vertices += 4 * equivalents - (h.fan.len() - 1);
                        calls += 1;
                        return;
                    }
                    if run != 0 {
                        sceGuDrawArray(
                            GuPrimitive::TriangleStrip,
                            far_format.next(),
                            h.strip_for(run).len() as i32,
                            h.strip.as_ptr().cast(),
                            v.as_ptr().cast(),
                        );
                        faces += v.len() / 4;
                        calls += 1;
                        return;
                    }
                    for part in v.chunks(BATCH * 4) {
                        sceGuDrawArray(
                            GuPrimitive::Triangles,
                            far_format.next(),
                            (part.len() / 4 * 6) as i32,
                            self.indices.as_ptr().cast(),
                            part.as_ptr().cast(),
                        );
                        faces += part.len() / 4;
                        calls += 1;
                    }
                };
            if matches!(crate::RENDER, "origin" | "batch") {
                let mut old = None;
                h.ranges(s.center, self.cull, &frustum, |shift, v, n| {
                    if old != Some(shift) {
                        ge::matrix(
                            MatrixMode::Model,
                            camera::model(2048., [shift[0] as f32, 0., shift[1] as f32]),
                        );
                        old = Some(shift);
                    }
                    submit(v, n, false, None);
                });
            } else {
                let sphere = farcraft::lod::Distance::new(eye, far);
                for (i, p) in h.patches.iter().enumerate() {
                    if p.mask == u16::MAX {
                        continue;
                    }
                    let [a, b] = p.key.unwrap();
                    let (x, z) = (a * 64 - s.center[0] * 16, b * 64 - s.center[1] * 16);
                    if crate::RENDER == "sphere" && self.cull && !sphere.includes(x, z, p.heights) {
                        continue;
                    }
                    if self.cull && !frustum.intersects(x, z, 64, p.heights) {
                        continue;
                    }
                    far_models.set([x as f32, 0., z as f32]);
                    let patch = if crate::replay::COPIED {
                        self.copies.as_ref().unwrap().patches.get(i)
                    } else {
                        h.patch(i)
                    };
                    let mut bits = !p.mask;
                    while bits != 0 {
                        let begin = bits.trailing_zeros() as usize;
                        let len = (bits >> begin).trailing_ones() as usize;
                        if h.grid.is_some() {
                            submit(patch, 0, false, Some((begin, len)));
                        } else {
                            submit(
                                &patch[begin * h.count..(begin + len) * h.count],
                                usize::from(p.mask == 0),
                                crate::RENDER == "water" && h.flat_water(i)
                                    || crate::RENDER == "projected" && p.small_relief(&view, x, z),
                                None,
                            );
                        }
                        bits &= !((((1u32 << len) - 1) << begin) as u16);
                    }
                }
            }
            ge::matrix(MatrixMode::Model, camera::model(2048., [0.; 3]));
            let marks = if crate::replay::COPIED {
                self.copies.as_ref().unwrap().marks.get(0)
            } else {
                &self.marks.vertices[..]
            };
            submit(marks, 0, false, None);
            if self.cull {
                if matches!(
                    crate::RENDER,
                    "seams" | "rim" | "guard" | "border" | "tileedges" | "lattice" | "balanced"
                ) {
                    ge::matrix(MatrixMode::Model, camera::model(2048., h.shift(s.center)));
                }
                h.visible_skirts(&frustum, |v| {
                    let v = if crate::replay::COPIED {
                        let c = self.copies.as_ref().unwrap();
                        let offset = (v.as_ptr() as usize - h.skirts.as_ptr() as usize)
                            / size_of::<FarVertex>();
                        &c.skirts.get(0)[offset..offset + v.len()]
                    } else {
                        v
                    };
                    submit(v, 0, false, None)
                });
            } else {
                submit(&h.skirts, 0, false, None);
            }
            far_format.finish();
            self.vertex_count += faces * 4 - saved_vertices;
        } else {
            self.vertex_count += faces * 4;
        }
        sceGuDisable(GuState::Fog);
        if night > 0 {
            crate::sky::dusk(night);
        }
        self.profile[3] = self.profile[3].wrapping_add(crate::clock().wrapping_sub(submission));
        (faces, calls)
    }
    pub fn index_bytes(&self) -> usize {
        self.indices.len() * 2
            + self.horizon.as_ref().map_or(0, |h| {
                (h.strip.len() + h.fan.len() + h.grid.as_ref().map_or(0, |g| g.triangles.len())) * 2
            })
    }
    pub fn vertex_bytes(&self) -> usize {
        self.linear
            .iter()
            .map(|v| v.len() * size_of::<Vertex>())
            .sum::<usize>()
            + self
                .meshes()
                .map(|(_, _, m, _)| m.vertices.len() * size_of::<Vertex>())
                .sum::<usize>()
            + self
                .stream
                .as_ref()
                .map_or(0, |s| s.shared_bytes() + s.local_upper_bytes())
            + self.horizon.as_ref().map_or(0, |h| {
                (h.geometry.len() + h.skirts.len() + self.marks.vertices.len())
                    * size_of::<FarVertex>()
            })
    }
}

#[cfg(feature = "shallows")]
unsafe fn water_pass(
    vertices: &[farcraft::clip::Near],
    view: camera::Mat,
    water: &farcraft::clip::shallows::Shallows,
) {
    if water.dirty {
        ge::writeback(vertices);
    }
    let identity = camera::model(1., [0.; 3]);
    if !water.direct {
        ge::matrix(MatrixMode::View, identity);
    }
    ge::matrix(MatrixMode::Model, identity);
    sceGuDrawArray(
        GuPrimitive::Triangles,
        VertexType::TEXTURE_32BITF | VertexType::COLOR_8888 | VertexType::VERTEX_32BITF,
        vertices.len() as i32,
        core::ptr::null(),
        vertices.as_ptr().cast(),
    );
    if !water.direct {
        ge::matrix(MatrixMode::View, view);
    }
}

#[cfg(feature = "shallows")]
impl Scene {
    pub unsafe fn water(&self, view: camera::Mat) {
        if self.shallows.surfaces.is_empty() {
            return;
        }
        // The actor pass uses vertex colours and leaves the terrain atlas bound.
        sceGuEnable(GuState::Texture2D);
        sceGuDepthMask(1);
        crate::sky::alpha_blend();
        water_pass(&self.shallows.surfaces, view, &self.shallows);
        sceGuDisable(GuState::Blend);
        sceGuDepthMask(0);
        sceGuDisable(GuState::Texture2D);
    }
}

pub(crate) fn early_sharing() -> bool {
    matches!(
        option_env!("FC_RESTORE_TRIAL"),
        Some("early" | "early-align" | "early-words" | "early-five")
    ) || (cfg!(feature = "play-preview") && option_env!("FC_MESH_ALLOC") == Some("early-words"))
}

fn effective_allocation() -> Option<&'static str> {
    match option_env!("FC_RESTORE_TRIAL") {
        _ if early_sharing() => Some("spans"),
        Some("off") if crate::SCENE == "play" && env!("PV_LINK") == "0" => {
            option_env!("FC_MESH_ALLOC")
        }
        trial => trial,
    }
}

fn sharing_enabled() -> bool {
    grid_reserve_enabled()
        && matches!(
            effective_allocation(),
            Some("shared" | "windowed" | "spans")
        )
}

fn grid_reserve_enabled() -> bool {
    env!("PV_LINK") == "0"
        && crate::SCENE == "play"
        && (crate::RENDER == "stable" || cfg!(feature = "play-preview"))
        && option_env!("FC_ROOM_TRACE") != Some("1")
        && matches!(
            effective_allocation(),
            Some("repeat" | "reserve" | "shared" | "windowed" | "spans")
        )
}

// Publish only on the next call to update, after the GE fence. Keep
// synchronous updates for the short PSPLink build and the default PBP.
fn background_edit() -> bool {
    env!("PV_LINK") == "0"
        && (matches!(crate::RENDER, "late" | "relight")
            || (crate::SCENE == "play" && env!("FC_LIGHTING") == "deferred"))
}
