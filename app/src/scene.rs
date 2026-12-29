use crate::graphics as ge;
use alloc::vec::Vec;
use farcraft::{
    camera,
    edit::Edits,
    lod::{FarVertex, Frustum, Horizon},
    render::{self, Mesh, Vertex, Work, BATCH},
    stream::{Key, Stream},
    terrain::Terrain,
};
use psp::sys::*;
pub struct Scene {
    #[cfg(feature = "lab")]
    pub lab: Option<crate::lab::GamePipe>,
    #[cfg(feature = "lab")]
    pub view: farcraft_me::game::View,
    #[cfg(feature = "lab")]
    pub timing: [u32; 3],
    #[cfg(feature = "lab")]
    pub flags: u8,
    #[cfg(feature = "lab")]
    pub draw_flags: u8,
    #[cfg(feature = "lab")]
    pub reduced: [u32; 3],
    #[cfg(feature = "lab")]
    fan: Vec<u16>,
    #[cfg(feature = "lab")]
    pub packets: farcraft::packet::Table,
    #[cfg(feature = "lab")]
    pub groups: Option<farcraft::rings::Groups>,
    #[cfg(feature = "lab")]
    pub rings: Option<farcraft::rings::Rings>,
    #[cfg(feature = "lab")]
    view_cache: Option<([u32; 10], ([u64; 5], [u64; 71]))>,
    order: Vec<Key>,
    near: Vec<farcraft::clip::Near>,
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
    front_us: u32,
    pub profile: [u32; 4],
    pub edit_started: Option<u32>,
    pub edit_worst: u32,
    pub edit_batches: u32,
    pub chunks: Vec<(i32, i32, Mesh)>,
    indices: Vec<u16>,
    pixels: psp::Align16<[u8; 2048]>,
    palette: psp::Align16<[u32; 16]>,
}
impl Scene {
    #[inline(always)]
    fn options(&self) -> u8 {
        #[cfg(feature = "lab")]
        {
            self.flags
        }
        #[cfg(not(feature = "lab"))]
        {
            0
        }
    }
    pub fn new() -> Self {
        let palette = core::array::from_fn(|i| 0xff000000 | (150 + i as u32 * 7) * 0x010101);
        const PIXELS: [u8; 2048] = farcraft::voxel::atlas();
        Self {
            #[cfg(feature = "lab")]
            lab: None,
            #[cfg(feature = "lab")]
            view: Default::default(),
            #[cfg(feature = "lab")]
            timing: [0; 3],
            #[cfg(feature = "lab")]
            flags: 0,
            #[cfg(feature = "lab")]
            draw_flags: 0,
            #[cfg(feature = "lab")]
            reduced: [0; 3],
            #[cfg(feature = "lab")]
            fan: Vec::new(),
            #[cfg(feature = "lab")]
            packets: Default::default(),
            #[cfg(feature = "lab")]
            groups: None,
            #[cfg(feature = "lab")]
            rings: None,
            #[cfg(feature = "lab")]
            view_cache: None,
            chunks: Vec::new(),
            order: Vec::new(),
            near: Vec::with_capacity(farcraft::clip::MAX_VERTICES),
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
            front_us: 0,
            profile: [0; 4],
            edit_started: None,
            edit_worst: 0,
            edit_batches: 0,
            indices: render::indices(),
            pixels: psp::Align16(PIXELS),
            palette: psp::Align16(palette),
        }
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
        self.stream = None;
        self.marks = Default::default();
        self.horizon = None;
        #[cfg(feature = "lab")]
        {
            self.rings = None;
            self.view_cache = None;
            if self.groups.is_some() {
                self.groups = Some(Default::default());
            }
        }
        let mut stream = Stream::new(t, r, 8 << 20);
        #[cfg(feature = "lab")]
        {
            if self.draw_flags & 16 != 0 {
                self.packets = farcraft::packet::Table::new(stream.slots.len());
            }
            stream.occlude = self.draw_flags & 2 != 0;
        }
        stream.focus(center, [0., -1.], [0.; 2]);
        #[cfg(feature = "lab")]
        if let Some(l) = self.lab.as_mut() {
            l.reset_world();
        }
        while stream.pending() > 0 {
            #[cfg(feature = "lab")]
            if let Some(l) = self.lab.as_mut() {
                if let Some(i) = l.near(&mut stream, edits, self.view, true) {
                    ge::writeback(&stream.slots[i].mesh.vertices);
                }
                continue;
            }
            if let Some(i) = stream.step_with(edits) {
                ge::writeback(&stream.slots[i].mesh.vertices);
            }
        }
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
    pub unsafe fn extend(&mut self, distance: i32, cull: bool) {
        self.cull = cull && self.options() & 2 == 0;
        let mut h = if (matches!(crate::RENDER, "seams" | "balanced") || self.options() & 64 != 0)
            && cull
        {
            Horizon::cached(distance)
        } else {
            Horizon::new(distance)
        };
        #[cfg(feature = "lab")]
        {
            h.exact_delta = self.draw_flags & 32 != 0;
            h.perimeter = self.draw_flags & 64 != 0;
        }
        #[cfg(feature = "lab")]
        if let Some(l) = self.lab.as_mut() {
            l.horizon(self.stream.as_ref().unwrap(), &mut h, |v| ge::writeback(v));
        }
        h.sync(self.stream.as_ref().unwrap(), |v| ge::writeback(v));
        ge::writeback(&h.strip);
        #[cfg(feature = "lab")]
        if self.draw_flags & 12 != 0 {
            // Keep all boundary samples. The first index is the fan center.
            let m = 16 / h.spacing();
            let n = m * 4;
            let id = |x: i32, z: i32| {
                let (a, b) = (x.min(n - 1), z.min(n - 1));
                (((b / m * 4 + a / m) * m * m + b % m * m + a % m) * 4 + x - a + 2 * (z - b)) as u16
            };
            self.fan.clear();
            self.fan.push(id(n / 2, n / 2));
            for j in 0..4 * n + 1 {
                let k = j % n;
                let (x, z) = match j / n {
                    0 => (0, k),
                    1 => (k, n),
                    2 => (n, n - k),
                    3 => (n - k, 0),
                    _ => (0, 0),
                };
                self.fan.push(id(x, z));
            }
            ge::writeback(&self.fan);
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
        let stream = self.stream.as_mut().unwrap();
        stream.focus(center, forward, motion);
        // A nearby edit gets at most one completed chunk or 8 ms of work.
        let editing = self.edit_started.is_some();
        #[cfg(feature = "lab")]
        if let (Some(l), Some(h)) = (&mut self.lab, &mut self.horizon) {
            self.view.forward = forward;
            self.view.motion = motion;
            l.frame_cached(
                stream,
                h,
                edits,
                self.view,
                cache,
                |v| ge::writeback(v),
                |v| ge::writeback(v),
            );
            if self.flags & 4 != 0 {
                let rings = self.rings.get_or_insert_with(Default::default);
                rings.update(
                    stream,
                    h,
                    self.view.height,
                    |v| ge::writeback(v),
                    |v| ge::writeback(v),
                );
                l.stats.peak_bytes = l
                    .stats
                    .peak_bytes
                    .max(l.buffer_bytes() + stream.bytes() + h.bytes() + rings.bytes());
            }
            if self.marks.update(stream, edits, editing) {
                ge::writeback(&self.marks.vertices);
            }
            self.peak_fallback = self.peak_fallback.max(h.fallback);
            if !stream.slots.iter().any(|s| s.dirty_sections != 0) {
                self.edit_started = None;
            }
            if !stream.has(center) {
                self.gaps += 1;
            }
            if stream.pending() > 0 {
                self.late += 1;
            }
            return;
        }
        let overlap = self.horizon.is_some() && !editing;
        if overlap {
            if let Some(i) = stream.publish(edits) {
                ge::writeback(&stream.slots[i].mesh.vertices);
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
                ge::writeback(&stream.slots[i].mesh.vertices);
                if editing {
                    break;
                }
            }
            n += 1;
            if sliced && (n >= 6 || crate::clock().wrapping_sub(t) >= budget) {
                break;
            }
        }
        if let Some(h) = &mut self.horizon {
            let t0 = crate::clock();
            h.sync(stream, |v| ge::writeback(v));
            if self.marks.update(stream, edits, editing) {
                ge::writeback(&self.marks.vertices);
            }
            self.profile[2] = self.profile[2].wrapping_add(crate::clock().wrapping_sub(t0));
            self.peak_fallback = self.peak_fallback.max(h.fallback);
        }
        if let Some(start) = self.edit_started {
            if !stream.slots.iter().any(|s| s.dirty_sections != 0) {
                self.edit_started = None;
                self.edit_batches += 1;
                self.edit_worst = self.edit_worst.max(crate::clock().wrapping_sub(start));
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
        #[cfg(feature = "lab")]
        if let Some(l) = self.lab.as_mut() {
            if let (Some(s), Some(h)) = (&self.stream, &self.horizon) {
                l.ahead(s, h, &g.edits, self.view);
            }
            self.packets.prepare(|v| unsafe { ge::writeback(v) });
            return;
        }
        self.prepare_step(&g.edits, Some((g.origin, &g.tile)));
    }
    pub fn prepare_step(&mut self, edits: &Edits, cache: Option<(Key, &farcraft::terrain::Tile)>) {
        let s = self.stream.as_mut().unwrap();
        if self.edit_started.is_some() || s.pending() == 0 {
            return;
        }
        let start = crate::clock();
        let budget = env!("FC_BUDGET").parse::<u32>().unwrap() * 1000;
        for _ in 0..7 {
            let t0 = crate::clock();
            let index = if s.surveying() { 0 } else { 1 };
            s.prepare(edits, cache);
            self.profile[index] = self.profile[index].wrapping_add(crate::clock().wrapping_sub(t0));
            if s.ready() || crate::clock().wrapping_sub(start) >= budget {
                break;
            }
        }
        self.worst_step = self
            .worst_step
            .max(self.front_us + crate::clock().wrapping_sub(start));
    }
    fn meshes(&self) -> impl Iterator<Item = (i32, i32, &Mesh)> {
        let fixed = self.chunks.iter().map(|(x, z, m)| (*x, *z, m));
        fixed.chain(self.stream.iter().flat_map(move |s| {
            let n = 2 * s.radius + 1;
            s.slots.iter().enumerate().filter_map(move |(i, slot)| {
                let slot = if crate::RENDER == "order" || self.options() & 8 != 0 {
                    let [x, z] = self.order[i];
                    &s.slots[((z + s.center[1]).rem_euclid(n) * n + (x + s.center[0]).rem_euclid(n))
                        as usize]
                } else {
                    slot
                };
                let [x, z] = slot.key?;
                Some(((x - s.center[0]) * 16, (z - s.center[1]) * 16, &slot.mesh))
            })
        }))
    }
    pub unsafe fn frame(&mut self, eye: [f32; 3], yaw: f32, pitch: f32) -> (usize, usize) {
        let submission = crate::clock();
        #[cfg(feature = "lab")]
        {
            self.timing[0] = submission;
            ge::layout(self.draw_flags & 1 != 0);
        }
        let night = 15 - farcraft::light::sky(self.daylight);
        let sky = if night > 8 { 0xffaa8069 } else { 0xffe8d8b3 };
        let view = camera::view(eye, yaw, pitch);
        ge::begin(sky, view);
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
        #[cfg(feature = "lab")]
        let mut visible = ([0u64; 5], [0u64; 71]);
        #[cfg(feature = "lab")]
        {
            let before = crate::clock();
            if let (Some(h), Some(s)) = (&self.horizon, &self.stream) {
                let tag = [
                    eye[0].to_bits(),
                    eye[1].to_bits(),
                    eye[2].to_bits(),
                    yaw.to_bits(),
                    pitch.to_bits(),
                    s.center[0] as u32,
                    s.center[1] as u32,
                    s.stats.generated,
                    h.updates,
                    h.changes,
                ];
                if let Some((_, cached)) = self
                    .view_cache
                    .filter(|(old, _)| self.flags & 128 != 0 && *old == tag)
                {
                    visible = cached;
                } else {
                    for (i, (x, z, m)) in self.meshes().enumerate() {
                        if !self.cull || frustum.intersects(x, z, 16, [0, m.height]) {
                            visible.0[i / 64] |= 1 << (i % 64);
                        }
                    }
                    if let Some(groups) = self.groups.as_mut().filter(|_| self.cull) {
                        groups.visible(h, s.center, &frustum, self.rings.is_some(), &mut visible.1);
                    } else {
                        for (i, p) in h.patches.iter().enumerate() {
                            if p.mask == u16::MAX {
                                continue;
                            }
                            let [x, z] = p.key.unwrap();
                            if !self.cull
                                || frustum.intersects(
                                    x * 64 - s.center[0] * 16,
                                    z * 64 - s.center[1] * 16,
                                    64,
                                    if self.rings.is_some() {
                                        [0, 96]
                                    } else {
                                        p.heights
                                    },
                                )
                            {
                                visible.1[i / 64] |= 1 << (i % 64);
                            }
                        }
                    }
                    if self.flags & 128 != 0 {
                        self.view_cache = Some((tag, visible));
                    }
                }
            }
            self.timing[1] = crate::clock().wrapping_sub(before);
            self.timing[2] = visible
                .0
                .iter()
                .chain(&visible.1)
                .map(|x| x.count_ones())
                .sum();
        }
        if self.horizon.is_some() {
            ge::matrix(
                MatrixMode::Projection,
                camera::perspective(0.30, far + 100.),
            );
            sceGuFog(far * 0.34, far, sky);
        } else {
            sceGuFog(35., 95., sky);
        }
        if crate::VIEW != "faronly" {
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
                128,
                32,
                self.pixels.0.as_ptr().cast(),
            );
            sceGuTexScale(4., 1.);
            sceGuTexFlush();
        }
        #[cfg(feature = "lab")]
        let cover = self
            .stream
            .as_ref()
            .filter(|s| {
                s.occlude
                    && pitch < 0.
                    && eye[1] > 96.0
                    && (0.0..16.).contains(&eye[0])
                    && (0.0..16.).contains(&eye[2])
            })
            .map(farcraft::cover::mask);
        let mut reduced = [0u32; 3];
        #[cfg(feature = "lab")]
        let mut packets = core::mem::take(&mut self.packets);
        #[cfg(feature = "lab")]
        packets.begin();
        let mut near = core::mem::take(&mut self.near);
        near.clear();
        let mut calls = 0;
        let mut faces = 0;
        for (_ordinal, (x, z, mesh)) in self.meshes().enumerate() {
            if crate::VIEW == "faronly" {
                break;
            }
            #[cfg(feature = "lab")]
            if self.horizon.is_some() && visible.0[_ordinal / 64] & (1 << (_ordinal % 64)) == 0 {
                continue;
            }
            #[cfg(not(feature = "lab"))]
            if self.horizon.is_some()
                && self.cull
                && !frustum.intersects(x, z, 16, [0, mesh.height])
            {
                continue;
            }
            ge::matrix(
                MatrixMode::Model,
                camera::model(128., [x as f32, 0., z as f32]),
            );
            // Bound per-list command count even for heavily edited terrain.
            let selective = self.horizon.is_some() && self.cull && calls < 800;
            #[cfg(feature = "lab")]
            if selective
                && self.draw_flags & 16 != 0
                && self.options() & 16 != 0
                && self.chunks.is_empty()
                && mesh.vertices.len() <= 65536
                && eye[1] > farcraft::terrain::HEIGHT as f32 + 18.
            {
                // clip::repair can never emit a triangle at this altitude.
                let slot = _ordinal;
                let hidden = cover
                    .as_ref()
                    .is_some_and(|m| m[((z / 16 + 8) * 17 + x / 16 + 8) as usize] != 0);
                reduced[0] += hidden as u32;
                packets.scratch.begin();
                mesh.filtered(
                    [eye[0] - x as f32, eye[1], eye[2] - z as f32],
                    |i| {
                        !(hidden && i == 0)
                            && frustum.intersects(x, z, 16, [i as u8 * 16, (i as u8 + 1) * 16])
                    },
                    |v| {
                        packets.scratch.add(
                            v.as_ptr().offset_from(mesh.vertices.as_ptr()) as usize,
                            v.len(),
                        )
                    },
                );
                let mut send = |q: usize, idx: *const u16, v: *const Vertex| {
                    ge::draw(
                        GuPrimitive::Triangles,
                        VertexType::TEXTURE_8BIT
                            | VertexType::COLOR_5650
                            | VertexType::VERTEX_8BIT
                            | VertexType::INDEX_16BIT,
                        (q * 6) as i32,
                        idx.cast(),
                        v.cast(),
                    );
                    calls += 1;
                    faces += q;
                };
                if let Some(idx) = packets.lookup(slot) {
                    send(idx.len() / 6, idx.as_ptr(), mesh.vertices.as_ptr());
                } else {
                    for (base, size) in packets.scratch.parts() {
                        for chunk in mesh.vertices[base..base + size].chunks(BATCH * 4) {
                            send(chunk.len() / 4, self.indices.as_ptr(), chunk.as_ptr());
                        }
                    }
                }
                continue;
            }
            let mut submit = |v: &[Vertex]| {
                if self.horizon.is_some() {
                    farcraft::clip::repair(&mut near, v, x, z, eye, &view);
                }
                for chunk in v.chunks(BATCH * 4) {
                    crate::graphics::draw(
                        GuPrimitive::Triangles,
                        VertexType::TEXTURE_8BIT
                            | VertexType::COLOR_5650
                            | VertexType::VERTEX_8BIT
                            | VertexType::INDEX_16BIT,
                        (chunk.len() / 4 * 6) as i32,
                        self.indices.as_ptr().cast(),
                        chunk.as_ptr().cast(),
                    );
                    calls += 1;
                    faces += chunk.len() / 4;
                }
            };
            if selective {
                let local = [eye[0] - x as f32, eye[1], eye[2] - z as f32];
                if matches!(crate::RENDER, "sections" | "balanced") || self.options() & 16 != 0 {
                    #[cfg(feature = "lab")]
                    let hidden = cover
                        .as_ref()
                        .is_some_and(|m| m[((z / 16 + 8) * 17 + x / 16 + 8) as usize] != 0);
                    #[cfg(not(feature = "lab"))]
                    let hidden = false;
                    reduced[0] += hidden as u32;
                    mesh.filtered(
                        local,
                        |i| {
                            !(hidden && i == 0)
                                && frustum.intersects(x, z, 16, [i as u8 * 16, (i as u8 + 1) * 16])
                        },
                        submit,
                    );
                } else {
                    mesh.facing(local, submit);
                }
            } else {
                submit(&mesh.vertices);
            }
        }
        if !near.is_empty() {
            ge::writeback(&near);
            let identity = camera::model(1., [0.; 3]);
            ge::matrix(MatrixMode::View, identity);
            ge::matrix(MatrixMode::Model, identity);
            crate::graphics::draw(
                GuPrimitive::Triangles,
                VertexType::TEXTURE_32BITF | VertexType::COLOR_8888 | VertexType::VERTEX_32BITF,
                near.len() as i32,
                core::ptr::null(),
                near.as_ptr().cast(),
            );
            ge::matrix(MatrixMode::View, view);
            calls += 1;
        }
        self.vertex_count = near.len();
        self.near = near;
        #[cfg(feature = "lab")]
        {
            self.packets = packets;
        }
        sceGuDisable(GuState::Texture2D);
        if let Some(h) = self.horizon.as_ref().filter(|_| crate::VIEW != "nearonly") {
            let s = self.stream.as_ref().unwrap();
            let mut submit = |v: &[FarVertex], full: bool, indices: &[u16], quads: usize| {
                if full {
                    crate::graphics::draw(
                        if quads == 0 {
                            GuPrimitive::TriangleFan
                        } else {
                            GuPrimitive::TriangleStrip
                        },
                        VertexType::COLOR_5650 | VertexType::VERTEX_16BIT | VertexType::INDEX_16BIT,
                        indices.len() as i32,
                        indices.as_ptr().cast(),
                        v.as_ptr().cast(),
                    );
                    faces += if quads == 0 {
                        (indices.len() - 2) / 2
                    } else {
                        quads
                    };
                    calls += 1;
                    return;
                }
                for part in v.chunks(BATCH * 4) {
                    crate::graphics::draw(
                        GuPrimitive::Triangles,
                        VertexType::COLOR_5650 | VertexType::VERTEX_16BIT | VertexType::INDEX_16BIT,
                        (part.len() / 4 * 6) as i32,
                        self.indices.as_ptr().cast(),
                        part.as_ptr().cast(),
                    );
                    faces += part.len() / 4;
                    calls += 1;
                }
            };
            #[cfg(feature = "lab")]
            let patches = visible
                .1
                .iter()
                .enumerate()
                .flat_map(|(base, &word)| {
                    let mut bits = word;
                    core::iter::from_fn(move || {
                        if bits == 0 {
                            return None;
                        }
                        let j = bits.trailing_zeros() as usize;
                        bits &= bits - 1;
                        Some(base * 64 + j)
                    })
                })
                .map(|i| (i, &h.patches[i]));
            #[cfg(not(feature = "lab"))]
            let patches = h.patches.iter().enumerate();
            for (i, p) in patches {
                if p.mask == u16::MAX {
                    continue;
                }
                let [a, b] = p.key.unwrap();
                let (x, z) = (a * 64 - s.center[0] * 16, b * 64 - s.center[1] * 16);
                #[cfg(not(feature = "lab"))]
                if self.cull && !frustum.intersects(x, z, 64, p.heights) {
                    continue;
                }
                ge::matrix(
                    MatrixMode::Model,
                    camera::model(2048., [x as f32, 0., z as f32]),
                );
                #[cfg(feature = "lab")]
                if let Some(rings) = self.rings.as_ref().filter(|_| p.mask == 0) {
                    let (vertices, indices, quads) = rings.patch(h, i);
                    submit(vertices, true, indices, quads);
                    continue;
                }
                #[cfg(feature = "lab")]
                if p.mask == 0 && self.draw_flags & 12 != 0 {
                    let (dx, dz) = (x as f32 + 32. - eye[0], z as f32 + 32. - eye[2]);
                    let dy = eye[1] - p.heights[1] as f32;
                    let dist = dx * dx + dy * dy + dz * dz;
                    let water = self.draw_flags & 4 != 0
                        && p.heights == [23, 23]
                        && h.patch(i).iter().all(|v| v.color == h.patch(i)[0].color);
                    // At 211 px focal length a 64 m tile subtends about 40 px
                    // at 338 m. No topology change near masked terrain.
                    let projected = self.draw_flags & 8 != 0
                        && dist > 338. * 338.
                        && (p.heights[1] - p.heights[0]) <= 5;
                    if water || projected {
                        reduced[1] += water as u32;
                        reduced[2] += (!water) as u32;
                        submit(h.patch(i), true, &self.fan, 0);
                        continue;
                    }
                }
                let mut bits = !p.mask;
                while bits != 0 {
                    let begin = bits.trailing_zeros() as usize;
                    let len = (bits >> begin).trailing_ones() as usize;
                    submit(
                        &h.patch(i)[begin * h.count..(begin + len) * h.count],
                        p.mask == 0,
                        &h.strip,
                        h.count * 4,
                    );
                    bits &= !((((1u32 << len) - 1) << begin) as u16);
                }
            }
            ge::matrix(MatrixMode::Model, camera::model(2048., [0.; 3]));
            submit(&self.marks.vertices, false, &[], 0);
            if self.cull {
                if matches!(crate::RENDER, "seams" | "balanced") || self.options() & 64 != 0 {
                    ge::matrix(MatrixMode::Model, camera::model(2048., h.shift(s.center)));
                }
                h.visible_skirts(&frustum, |v| submit(v, false, &[], 0));
            } else {
                submit(&h.skirts, false, &[], 0);
            }
        }
        #[cfg(feature = "lab")]
        {
            self.reduced = reduced;
        }
        self.vertex_count += faces * 4;
        sceGuDisable(GuState::Fog);
        if night > 0 {
            crate::sky::dusk(night);
        }
        self.profile[3] = self.profile[3].wrapping_add(crate::clock().wrapping_sub(submission));
        (faces, calls)
    }
    pub fn index_bytes(&self) -> usize {
        self.indices.len() * 2 + self.horizon.as_ref().map_or(0, |h| h.strip.len() * 2)
    }
    pub fn vertex_bytes(&self) -> usize {
        self.meshes()
            .map(|(_, _, m)| m.vertices.len() * size_of::<Vertex>())
            .sum::<usize>()
            + self.horizon.as_ref().map_or(0, |h| {
                (h.geometry.len() + h.skirts.len() + self.marks.vertices.len())
                    * size_of::<FarVertex>()
            })
    }
}
