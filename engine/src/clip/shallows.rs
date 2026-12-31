//! Bounded, above-water surface experiment. Terrain and actor buffers stay
//! immutable. Replace a complete greedy top or submit the original unchanged.
use super::{polygon, Mat, Near};
use crate::{
    edit::Cell,
    fluid::{STREAM, WATER},
    meshing::Face,
    motion::OPEN,
    play::Game,
    render::Vertex,
    terrain::{Terrain, HEIGHT},
    voxel,
};
use alloc::vec::Vec;
use core::array::from_fn;

const DROP: usize = 8;
const DEPTH: usize = 3;
const LAYERS: usize = DROP + DEPTH + 2;
const LIMIT: usize = 4096;
const SPLITS: usize = 48;

#[derive(Clone, Copy, Default)]
struct Column {
    // Descend from the eye cell, retaining one row under the deepest bed.
    blocks: [u8; LAYERS],
    start: usize,
    depth: usize,
    #[cfg(feature = "ripples")]
    flow: [i8; 2],
    #[cfg(feature = "water-grade")]
    drop_eighths: u8,
    #[cfg(feature = "water-grade")]
    held: bool,
}
impl Column {
    fn classify(&mut self) {
        let blocks = &self.blocks;
        for start in 1..=DROP + 1 {
            if blocks[start - 1] != 0 || !water(blocks[start]) {
                continue;
            }
            for depth in 1..=DEPTH {
                let bed = blocks[start + depth];
                if !water(bed) {
                    if !matches!(bed, 0 | OPEN) && !crate::fluid::hot(bed) {
                        self.start = start;
                        self.depth = depth;
                    }
                    break;
                }
            }
            break;
        }
    }
}

fn water(id: u8) -> bool {
    matches!(id, WATER | STREAM)
}

// A visible point on a unit quad 1.5 m below the eye is at least
// 1.5 / 0.65 m deep. Even the farthest corner (sqrt(2) m away)
// stays ahead of the near plane and inside the GE guard band.
// Keep the CPU clipper for lower viewpoints and longer spans.
const CLEARANCE: f32 = 1.50;

struct Cached {
    origin: [i32; 2],
    face: [Vertex; 4],
    end: [usize; 2],
}

#[derive(Default)]
pub struct Shallows {
    key: Option<(Terrain, Cell, i32)>,
    columns: Vec<Column>,
    side: i32,
    center: Cell,
    eye: [f32; 3],
    radius: i32,
    splits: usize,
    #[cfg(feature = "ripples")]
    phase: u8,
    #[cfg(feature = "water-falls")]
    falling: bool,
    waiting: bool,
    cached: Vec<Cached>,
    pub direct: bool,
    pub dirty: bool,
    pub beds: Vec<Near>,
    pub surfaces: Vec<Near>,
    pub fallbacks: usize,
}

impl Shallows {
    // Only after the previous GE fence. Dropping the cache also forgets
    // edits that may happen while the player uses the opaque path.
    pub fn disable(&mut self) {
        if self.key.is_some() {
            *self = Self::default();
        }
    }

    // Call after the previous GE fence and before draining edited sections.
    pub fn begin(&mut self, g: &Game, base: [i32; 2], eye: [f32; 3], radius: i32) {
        self.sample(g, base, eye, radius, None);
        #[cfg(feature = "ripples")]
        self.refresh_currents(g, base);
    }

    // After dirty sections have been marked and any replacements
    // published, keep the water and the bank on the same mesh revision.
    #[cfg(feature = "water-grade")]
    pub fn begin_resident(
        &mut self,
        g: &Game,
        base: [i32; 2],
        eye: [f32; 3],
        radius: i32,
        stream: &crate::stream::Stream,
        edited: bool,
    ) {
        self.waiting |= edited;
        self.sample(g, base, eye, radius, Some(stream));
        self.refresh_currents(g, base);
    }

    #[cfg(feature = "ripples")]
    fn refresh_currents(&mut self, g: &Game, base: [i32; 2]) {
        if self.radius == 0 {
            return;
        }
        // One half texel every three simulation ticks. The horizontal
        // repeat is 32 texels, independent of camera and chunk rebasing.
        let phase = ((g.ticks / 3) % 64) as u8;
        let [x, y, z] = self.center;
        let edge = self.side / 2;
        let mut changed = false;
        for (index, c) in self.columns.iter_mut().enumerate() {
            if c.depth == 0 || c.blocks[c.start] != STREAM {
                continue;
            }
            #[cfg(feature = "water-grade")]
            if c.held {
                continue;
            }
            // A pressure update can reverse the flow without changing
            // the mesh or invalidating the sampled blocks.
            let i = index as i32;
            let p = [
                base[0] * 16 + x + i % self.side - edge,
                y - c.start as i32,
                base[1] * 16 + z + i / self.side - edge,
            ];
            let flow = match g.current(p) {
                Some(q) if q[1] == p[1] => [(q[0] - p[0]) as i8, (q[2] - p[2]) as i8],
                _ => [0, 0],
            };
            changed |= flow != c.flow || (flow != [0, 0] && phase != self.phase);
            c.flow = flow;
            #[cfg(feature = "water-grade")]
            {
                // A blocked outlet can still be shallow. Keep columns
                // falling into another layer full to meet their side faces.
                let drop = if c.depth == 1 {
                    match g.sim.node(p).map(crate::fluid::strength) {
                        Some(level @ 1..=6) => 7 - level,
                        _ => 0,
                    }
                } else {
                    0
                };
                changed |= c.drop_eighths != drop;
                c.drop_eighths = drop;
            }
        }
        self.phase = phase;
        if changed && !self.cached.is_empty() {
            self.cached.clear();
            self.beds.clear();
            self.surfaces.clear();
        }
    }

    fn sample(
        &mut self,
        g: &Game,
        base: [i32; 2],
        eye: [f32; 3],
        radius: i32,
        resident: Option<&crate::stream::Stream>,
    ) {
        let stationary = self.eye == eye;
        self.splits = 0;
        self.eye = eye;
        self.center = eye.map(|v| libm::floorf(v) as i32);
        let [u, y, v] = self.center;
        let x = u + 16 * base[0];
        let z = v + 16 * base[1];
        let key = (g.terrain, [x, y, z], radius);
        let same = self.key == Some(key);
        let fresh = same && g.pending.is_empty() && !self.waiting;
        self.dirty = false;
        if fresh && stationary && self.direct {
            return;
        }
        self.cached.clear();
        self.beds.clear();
        self.surfaces.clear();
        if fresh {
            self.direct = self.clearance();
            return;
        }
        self.key = Some(key);
        self.radius = 0;
        #[cfg(feature = "water-falls")]
        {
            self.falling = false;
        }
        self.waiting = false;
        if !matches!(radius, 4 | 8) || !(2..=HEIGHT + DROP as i32).contains(&y) {
            self.columns.clear();
            self.side = 0;
            return;
        }
        // The last stream cell is six steps from a source. Extending
        // geometry to that distance keeps a short channel from rising
        // back to an opaque cube in front of a drifting player. The
        // transparency radius stays unchanged, as do seas without nodes.
        let span = if cfg!(feature = "water-grade") && g.sim.nodes != 0 {
            radius.max(6)
        } else if same && resident.is_some() {
            // Removing the last node can still leave its mesh on screen.
            self.side / 2 - 1
        } else {
            radius
        };
        let edge = span + 1;
        let previous = resident.filter(|_| same && self.side == edge * 2 + 1);
        self.side = edge * 2 + 1;
        if previous.is_none() {
            self.columns.clear();
            self.columns.reserve((self.side * self.side) as usize);
        }
        for wz in z - edge..=z + edge {
            for wx in x - edge..=x + edge {
                let i = ((wz - z + edge) * self.side + wx - x + edge) as usize;
                #[cfg(feature = "water-grade")]
                if let Some(stream) = previous {
                    let key = crate::stream::key(wx, wz);
                    let slot = &stream.slots[stream.index(key)];
                    if slot.key == Some(key) && slot.dirty_sections != 0 {
                        let c = &mut self.columns[i];
                        c.held = true;
                        self.waiting = true;
                        continue;
                    }
                }
                let [u, v] = [wx - g.origin[0], wz - g.origin[1]];
                let c = if (-1..=16).contains(&u) && (-1..=16).contains(&v) {
                    g.tile.col(u, v)
                } else {
                    g.terrain.column(wx, wz)
                };
                let col = Column {
                    blocks: from_fn(|i| c.block(y - i as i32)),
                    ..Column::default()
                };
                if previous.is_some() {
                    self.columns[i] = col;
                } else {
                    self.columns.push(col);
                }
            }
        }
        // One pair of bounds per intersecting chunk, instead of a binary
        // search per voxel. Include the ring of neighbours used by the banks.
        if !g.edits.0.is_empty() {
            self.overlay(&g.edits, [x - edge, y, z - edge]);
        }
        for c in &mut self.columns {
            #[cfg(feature = "water-grade")]
            if c.held {
                continue;
            }
            c.classify();
        }
        if self.columns.iter().any(|c| c.depth != 0) {
            self.radius = radius;
        }
        #[cfg(feature = "water-falls")]
        {
            // A viewer beside the cascade can see a wall without any
            // open, supported top. Reuse samples from the published mesh.
            self.falling = self
                .columns
                .iter()
                .any(|c| c.blocks[1] == STREAM && (c.blocks[0] == STREAM || c.blocks[2] == STREAM));
            if self.falling {
                self.radius = radius;
            }
        }
        self.direct = self.clearance();
    }

    fn overlay(&mut self, edits: &crate::edit::Edits, [x, y, z]: Cell) {
        use crate::stream::key;
        let [x0, z0] = key(x, z);
        let [x1, z1] = key(x + self.side - 1, z + self.side - 1);
        for cz in z0..=z1 {
            for cx in x0..=x1 {
                // Inside a chunk edits are sorted by height, then Z and X.
                let entries = edits.region([cx, cz]);
                let first = entries.partition_point(|e| e.cell[1] <= y - LAYERS as i32);
                for edit in &entries[first..] {
                    let [wx, h, wz] = edit.cell;
                    if h > y {
                        break;
                    }
                    let (u, v) = (wx - x, wz - z);
                    if (0..self.side).contains(&u) && (0..self.side).contains(&v) {
                        let c = &mut self.columns[(v * self.side + u) as usize];
                        #[cfg(feature = "water-grade")]
                        if c.held {
                            continue;
                        }
                        c.blocks[(y - h) as usize] = edit.material;
                    }
                }
            }
        }
    }

    fn clearance(&self) -> bool {
        #[cfg(feature = "water-falls")]
        if self.falling {
            // A side face may extend above the eye, so use the full
            // clipper and discard camera-space vertices each frame.
            return false;
        }
        let fraction = self.eye[1] - self.center[1] as f32;
        self.columns
            .iter()
            .all(|c| c.depth == 0 || fraction + c.start as f32 - 1. >= CLEARANCE)
    }

    fn discard_tail(&mut self) {
        self.cached.truncate(self.splits);
        let [beds, surfaces] = self.cached.last().map_or([0; 2], |c| c.end);
        self.beds.truncate(beds);
        self.surfaces.truncate(surfaces);
    }

    pub fn finish(&mut self) {
        // A turn can remove an entire chunk from the end of the draw sequence.
        if self.direct {
            self.discard_tail();
        }
    }

    fn index(&self, x: i32, z: i32) -> Option<usize> {
        let (a, b) = (x - self.center[0], z - self.center[2]);
        let edge = self.side / 2;
        let distance = a.abs().max(b.abs());
        if distance >= edge {
            return None;
        }
        let i = ((b + edge) * self.side + a + edge) as usize;
        if distance > self.radius {
            let col = &self.columns[i];
            if col.depth == 0 || col.blocks[col.start] != STREAM {
                return None;
            }
        }
        Some(i)
    }

    fn eligible(&self, x: i32, y: i32, z: i32, id: u8) -> Option<usize> {
        let i = self.index(x, z)?;
        let col = &self.columns[i];
        (col.depth > 0 && self.center[1] + 1 - y == col.start as i32 && col.blocks[col.start] == id)
            .then_some(i)
    }

    pub fn bytes(&self) -> usize {
        self.cached.capacity() * size_of::<Cached>()
            + self.columns.capacity() * size_of::<Column>()
            + (self.surfaces.capacity() + self.beds.capacity()) * size_of::<Near>()
    }

    pub fn filter<'a>(
        &mut self,
        vertices: &'a [Vertex],
        x: i32,
        z: i32,
        view: &Mat,
        near: f32,
        mut opaque: impl FnMut(&'a [Vertex]),
    ) {
        let r = self.side / 2 - 1;
        let [u, _, v] = self.center;
        if self.splits == SPLITS
            || self.radius == 0
            || x > u + r
            || x + 16 <= u - r
            || z > v + r
            || z + 16 <= v - r
        {
            opaque(vertices);
            return;
        }
        let mut start = 0;
        for (k, q) in vertices.as_chunks::<4>().0.iter().enumerate() {
            if !self.replace_face(q, x, z, view, near) {
                continue;
            }
            if start < k * 4 {
                opaque(&vertices[start..k * 4]);
            }
            start = k * 4 + 4;
            self.splits += 1;
            if self.splits == SPLITS {
                self.fallbacks += 1;
                break;
            }
        }
        if start < vertices.len() {
            opaque(&vertices[start..]);
        }
    }

    #[cfg(feature = "water-grade")]
    fn waterline(&self, x: i32, y: i32, z: i32) -> f32 {
        // The same four cells own this corner on either side of a chunk
        // boundary. Meet the highest stream, or the full-height mesh at
        // a source, a waterfall, an exposed wall or the sampled edge.
        let h = (self.center[1] + 1 - y) as usize;
        let edge = self.side / 2;
        let mut drop = 6;
        for b in [z - 1, z] {
            for a in [x - 1, x] {
                let u = a - self.center[0] + edge;
                let v = b - self.center[2] + edge;
                let c = &self.columns[(v * self.side + u) as usize];
                match c.blocks[h] {
                    STREAM if c.start == h && self.index(a, b).is_some() => {
                        drop = drop.min(c.drop_eighths);
                    }
                    WATER | STREAM | 0 | OPEN => return y as f32,
                    _ => {}
                }
            }
        }
        y as f32 - f32::from(drop) * 0.125
    }

    fn replace_face(&mut self, q: &[Vertex; 4], x: i32, z: i32, view: &Mat, near: f32) -> bool {
        #[cfg(feature = "water-falls")]
        if self.falling && q[0].pad == STREAM && q[3].xyz[1] > q[0].xyz[1] {
            return self.falling_wall(q, x, z, view, near);
        }
        // +Y quads advance in Z first. Keep other faces opaque.
        if !water(q[0].pad) || q[1].xyz[2] <= q[0].xyz[2] || q[2].xyz[0] <= q[0].xyz[0] {
            return false;
        }
        let origin = [x, z];
        if !self
            .cached
            .get(self.splits)
            .is_some_and(|c| c.origin == origin && c.face == *q)
        {
            let y = q[0].xyz[1] as i32;
            if y as f32 + near >= self.eye[1] || y < self.center[1] - DROP as i32 {
                return false;
            }
            let xs = x + q[0].xyz[0] as i32..x + q[3].xyz[0] as i32;
            let mut zs = z + q[0].xyz[2] as i32..z + q[3].xyz[2] as i32;
            if !zs.any(|w| {
                xs.clone()
                    .any(|u| self.eligible(u, y, w, q[0].pad).is_some())
            }) {
                return false;
            }
            if self.direct {
                self.discard_tail();
            }
            let a = self.beds.len();
            let b = self.surfaces.len();
            self.dirty = true;
            if !self.replace(q, x, z, view, near) {
                self.beds.truncate(a);
                self.surfaces.truncate(b);
                return false;
            }
            if self.direct {
                self.cached.push(Cached {
                    origin,
                    face: *q,
                    end: [self.beds.len(), self.surfaces.len()],
                });
            }
        }
        true
    }

    #[cfg(feature = "water-falls")]
    fn falling_wall(&mut self, q: &[Vertex; 4], x: i32, z: i32, view: &Mat, near: f32) -> bool {
        // Replace a single narrow, continuous vertical run. Do not
        // stretch the V coordinate across neighbouring atlas bands.
        let [a, h, b] = q[0].xyz.map(i32::from);
        let [u, top, v] = q[3].xyz.map(i32::from);
        if !(2..=4).contains(&(top - h)) || (u - a) + (v - b) != 1 {
            return false;
        }
        let vertical_first = q[1].xyz[1] != q[0].xyz[1];
        let wx = x + a - i32::from(a == u && vertical_first);
        let wz = z + b - i32::from(b == v && !vertical_first);
        let [cx, cy, cz] = self.center;
        if (wx - cx).abs().max((wz - cz).abs()) > self.radius || h > cy || top < cy {
            return false;
        }
        let Some(i) = self.index(wx, wz) else {
            return false;
        };
        let blocks = &self.columns[i].blocks;
        let start = usize::from(top == cy);
        let end = ((cy - h + 1) as usize).max(2);
        if !blocks[start..end].iter().all(|&id| id == STREAM) {
            return false;
        }
        let projection = Projection {
            view,
            near,
            direct: false,
        };
        let mut points = [Near::default(); 10];
        for (i, j) in [0, 1, 3, 2].into_iter().enumerate() {
            let [dx, y, dz] = q[j].xyz.map(i32::from);
            let side = dx - a + dz - b;
            // Keep the existing water tile. Only U repeats. Decreasing
            // world Y increases U, so a larger phase moves texels down.
            let uv = [
                (-8. * y as f32 - self.phase as f32) / 128.,
                (voxel::surface(STREAM, 3).0 as f32 + 0.5 + 15. * side as f32) / 128.,
            ];
            points[i] = projection.point([x + dx, y, z + dz], uv, rgb(q[j].color) | 0xff000000);
        }
        if !projection.append(points, &mut self.beds) {
            return false;
        }
        self.dirty = true;
        true
    }

    fn replace(&mut self, q: &[Vertex; 4], x: i32, z: i32, view: &Mat, near: f32) -> bool {
        let (x0, x1) = (x + q[0].xyz[0] as i32, x + q[3].xyz[0] as i32);
        let (z0, z1) = (z + q[0].xyz[2] as i32, z + q[3].xyz[2] as i32);
        let y = q[0].xyz[1] as i32;
        let id = q[0].pad;
        let projection = Projection {
            view,
            near,
            direct: self.direct,
        };
        let [ua, va] = q[0].uv.map(|v| v as f32 / 128.);
        let [ub, vb] = q[3].uv.map(|v| v as f32 / 128.);
        let across = q[1].uv[0] == q[0].uv[0];
        let base = rgb(q[0].color);
        for w in z0..z1 {
            let mut u = x0;
            while u < x1 {
                let cell = self.eligible(u, y, w, id);
                let mut end = u + 1;
                // Keep the rest of the greedy rectangle opaque, with its original UVs.
                if !self.direct && cell.is_none() {
                    while end < x1 && self.eligible(end, y, w, id).is_none() {
                        end += 1;
                    }
                }
                let mut points = [Near::default(); 10];
                for (i, [a, b]) in [[u, w], [u, w + 1], [end, w + 1], [end, w]]
                    .into_iter()
                    .enumerate()
                {
                    let dx = (a - x0) as f32 / (x1 - x0) as f32;
                    let dz = (b - z0) as f32 / (z1 - z0) as f32;
                    let (s, t) = if across { (dx, dz) } else { (dz, dx) };
                    let alpha = if let Some(k) = cell {
                        let [ex, ey, ez] = self.eye;
                        let d2 = (a as f32 - ex) * (a as f32 - ex)
                            + (b as f32 - ez) * (b as f32 - ez)
                            + (y as f32 - ey) * (y as f32 - ey);
                        let radius = self.radius as f32;
                        // Fade before a grazing ray reaches the artificial edge
                        // of the bed, not when it reaches the edge at the surface.
                        let height = ey - y as f32;
                        let reach =
                            (a as f32 - ex).abs().max((b as f32 - ez).abs()) * (1. + 2. / height);
                        let fade = ((d2.max(reach * reach) / (radius * radius) - 0.37) / 0.63)
                            .clamp(0., 1.);
                        let light = 166. - self.columns[k].depth as f32 * 22.;
                        255 - (light * (1. - fade)) as u32
                    } else {
                        255
                    };
                    let uv = [ua + s * (ub - ua), va + t * (vb - va)];
                    #[cfg(feature = "ripples")]
                    let uv = match cell {
                        Some(k) if self.columns[k].flow != [0, 0] => {
                            // Rotate the existing water pattern into the
                            // downstream axis. Only U repeats, so V stays
                            // strictly inside the same 16-row atlas band.
                            let [dx, dz] = self.columns[k].flow;
                            let along = a * i32::from(dx) + b * i32::from(dz);
                            let side = if dx != 0 { b - w } else { a - u };
                            let row = voxel::surface(STREAM, 3).0 as f32;
                            [
                                (along as f32 * 8. - self.phase as f32 * 0.5) / 128.,
                                (row + 0.5 + side as f32 * 15.) / 128.,
                            ]
                        }
                        _ => uv,
                    };
                    #[cfg(feature = "water-grade")]
                    let height = if id == STREAM && cell.is_some() {
                        self.waterline(a, y, b)
                    } else {
                        y as f32
                    };
                    #[cfg(not(feature = "water-grade"))]
                    let height = y as f32;
                    points[i] =
                        projection.point_at([a as f32, height, b as f32], uv, base | (alpha << 24));
                }
                if !projection.append(points, &mut self.surfaces)
                    || cell.is_some_and(|k| !self.interior(k, [u, y, w], &projection))
                {
                    self.fallbacks += 1;
                    return false;
                }
                u = end;
            }
        }
        true
    }

    fn interior(&mut self, k: usize, [x, y, z]: Cell, p: &Projection) -> bool {
        let col = self.columns[k];
        if !p.face(
            [x, y - col.depth as i32 - 1, z],
            3,
            col.blocks[col.start + col.depth],
            &mut self.beds,
        ) {
            return false;
        }
        // Only walls facing the observer. Close the boundary of the local
        // water volume even when the neighbouring water is too deep.
        for (axis, side) in [(0, 1), (2, self.side)] {
            // Both banks face the eye while it lies between their planes.
            // Picking the closer half of the cell leaves a hole on turns.
            let plane = if axis == 0 { x } else { z } as f32;
            let eye = self.eye[axis];
            for (step, visible) in [(1, eye < plane + 1.), (-1, eye > plane)] {
                if !visible {
                    continue;
                }
                let n = &self.columns[(k as i32 + step * side) as usize];
                let mut pos = [x, y, z];
                pos[axis] += step;
                for j in 0..col.depth {
                    let h = col.start + j;
                    let id = n.blocks[h];
                    if water(id)
                        && n.start <= h
                        && h < n.start + n.depth
                        && self.index(pos[0], pos[2]).is_some()
                    {
                        continue;
                    }
                    pos[1] = y - j as i32 - 1;
                    let material = if matches!(id, 0 | OPEN) { WATER } else { id };
                    if !p.face(
                        pos,
                        axis as u8 * 2 + u8::from(step < 0),
                        material,
                        &mut self.beds,
                    ) {
                        return false;
                    }
                }
            }
        }
        true
    }
}

fn rgb(c: u16) -> u32 {
    let c = c as u32;
    (c & 31) * 255 / 31 | ((((c >> 5) & 63) * 255 / 63) << 8) | (((c >> 11) * 255 / 31) << 16)
}

struct Projection<'a> {
    view: &'a Mat,
    near: f32,
    direct: bool,
}
impl Projection<'_> {
    fn point(&self, pos: Cell, uv: [f32; 2], color: u32) -> Near {
        self.point_at(pos.map(|v| v as f32), uv, color)
    }
    fn point_at(&self, [x, y, z]: [f32; 3], uv: [f32; 2], color: u32) -> Near {
        let m = self.view;
        Near {
            xyz: if self.direct {
                [x, y, z]
            } else {
                from_fn(|a| m[0][a] * x + m[1][a] * y + m[2][a] * z + m[3][a])
            },
            uv,
            color,
        }
    }
    fn append(&self, points: [Near; 10], out: &mut Vec<Near>) -> bool {
        if out.len() + 21 > LIMIT {
            return false;
        }
        if !self.direct {
            // A quad on one side of each plane never needs intersections.
            // Leave near-tangencies to the full clipper to preserve rounding.
            let mut outside = 31u32;
            let mut clipped = false;
            for point in &points[..4] {
                for (bit, d) in point.distances(self.near).into_iter().enumerate() {
                    clipped |= d < 0.;
                    outside &= !(u32::from(d >= -0.0001) << bit);
                }
            }
            if outside != 0 {
                return true;
            }
            if clipped {
                polygon::<false, true>(points, out, self.near);
                return true;
            }
        }
        out.extend([0, 1, 2, 0, 2, 3].map(|i| points[i]));
        true
    }
    fn face(&self, origin: Cell, dir: u8, material: u8, out: &mut Vec<Near>) -> bool {
        let face = Face {
            origin: [0; 3],
            dir,
            material,
            width: 1,
            height: 1,
        };
        let corners = face.corners();
        let (row, _) = voxel::surface(material, dir);
        let mut points = [Near::default(); 10];
        for (i, j) in [0, 1, 3, 2].into_iter().enumerate() {
            let xyz = from_fn(|a| origin[a] + corners[j][a] as i32);
            let (mut u, mut v) = ((j & 1) as u8, (j >> 1) as u8);
            if matches!(dir, 1 | 4) {
                core::mem::swap(&mut u, &mut v);
            }
            points[i] = self.point(
                xyz,
                [u as f32 / 16., (row + 8 * (1 - v)) as f32 / 128.],
                voxel::shade(material, dir),
            );
        }
        self.append(points, out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        camera,
        chunk::Section,
        fluid::{LAVA, MOLTEN},
        render::Mesh,
    };

    fn basin() -> (Game, [f32; 3]) {
        let mut g = Game::new(Terrain::islands(7));
        for x in -4..4 {
            for z in -5..1 {
                assert!(g.replace([x, 80, z], 3, 0));
                assert!(g.replace([x, 81, z], WATER, 0));
            }
        }
        (g, [0.5, 83.59, 0.5])
    }
    fn top(x: u8, z: u8, width: u8, height: u8, dir: u8, material: u8) -> Vec<Vertex> {
        let mut m = Mesh::default();
        m.push(
            Face {
                origin: [x, 1, z],
                width,
                height,
                dir,
                material,
            },
            80,
            &Section::default(),
        );
        m.vertices
    }
    fn submit(s: &mut Shallows, v: &[Vertex], x: i32, z: i32, yaw: f32) -> Vec<Vertex> {
        let mut original = Vec::new();
        s.filter(v, x, z, &camera::view(s.eye, yaw, -0.65), 0.3, |v| {
            original.extend_from_slice(v)
        });
        original
    }

    #[cfg(feature = "water-falls")]
    #[test]
    fn cascade_moves_down_on_all_four_walls_and_preserves_the_original_on_overflow() {
        use core::f32::consts::{FRAC_PI_2, PI};
        let mut g = Game::new(Terrain::islands(7));
        for y in 81..=82 {
            assert!(g.replace([0, y, 0], STREAM, 1));
        }
        for (dir, x, z, yaw) in [
            (0, -3.5, 0.5, FRAC_PI_2),
            (1, 4.5, 0.5, -FRAC_PI_2),
            (4, 0.5, -3.5, PI),
            (5, 0.5, 4.5, 0.),
        ] {
            let eye = [x, 82., z];
            let mut s = Shallows::default();
            let v = if dir < 2 {
                top(0, 0, 2, 1, dir, STREAM)
            } else {
                top(0, 0, 1, 2, dir, STREAM)
            };
            let draw = |s: &mut Shallows, g: &Game| {
                s.begin(g, [0, 0], eye, 4);
                assert!(!s.direct);
                let mut original = Vec::new();
                s.filter(&v, 0, 0, &camera::view(eye, yaw, 0.), 0.3, |q| {
                    original.extend_from_slice(q)
                });
                assert!(original.is_empty() && s.dirty && s.surfaces.is_empty());
                assert_eq!(s.beds.len(), 6);
                s.beds.clone()
            };
            g.ticks = 0;
            let first = draw(&mut s, &g);
            g.pending.clear();
            g.ticks = 3;
            let second = draw(&mut s, &g);
            for (a, b) in first.iter().zip(&second) {
                assert_eq!((a.xyz, a.color, a.uv[1]), (b.xyz, b.color, b.uv[1]));
                assert_eq!(a.color >> 24, 255);
                assert!((64.0..80.).contains(&(a.uv[1] * 128.)));
                assert_eq!(a.uv[0] - b.uv[0], 1. / 128.);
                assert_eq!(a.uv[0] * 128., -8. * (82. + a.xyz[1]));
            }
            g.ticks = 192;
            let wrap = draw(&mut s, &g);
            for (a, b) in first.iter().zip(wrap) {
                assert_eq!(a.uv, b.uv);
            }
            s.begin(&g, [0, 0], eye, 4);
            s.beds.resize(LIMIT, Near::default());
            assert_eq!(submit(&mut s, &v, 0, 0, yaw), v);
            assert_eq!(s.beds.len(), LIMIT);
        }
    }

    #[cfg(feature = "water-falls")]
    #[test]
    fn cascade_leaves_high_distant_wide_and_static_walls_intact() {
        let mut g = Game::new(Terrain::islands(7));
        for y in 81..=82 {
            assert!(g.replace([0, y, 0], STREAM, 1));
        }
        let mut s = Shallows::default();
        for (y, z, width, height, kind) in [
            (84., 3., 1, 2, STREAM),
            (82., 5., 1, 2, STREAM),
            (82., 3., 2, 2, STREAM),
            (82., 3., 1, 1, STREAM),
            (82., 3., 1, 5, STREAM),
            (82., 3., 1, 2, WATER),
        ] {
            let v = top(0, 0, width, height, 5, kind);
            s.begin(&g, [0, 0], [0.5, y, z], 4);
            assert_eq!(submit(&mut s, &v, 0, 0, 0.), v);
            assert!(s.beds.is_empty());
        }
        assert!(g.modify([0, 81, 0], 3));
        s.begin(&g, [0, 0], [0.5, 82., 3.], 4);
        assert!(!s.falling);
    }

    #[cfg(feature = "ripples")]
    #[test]
    fn stream_uv_follows_the_live_outlet_without_touching_geometry() {
        let mut g = Game::new(Terrain::islands(7));
        let p = [-1, 81, -1];
        assert!(g.replace([-1, 80, -1], 3, 0));
        assert!(g.replace(p, STREAM, 1));
        g.sim.change(p, |n| n.level = 4);
        let mut s = Shallows::default();
        let v = top(15, 15, 1, 1, 3, STREAM);
        let eye = [0.5, 83.59, 0.5];
        let draw = |s: &mut Shallows, g: &Game| {
            s.begin(g, [0, 0], eye, 4);
            assert!(s.direct);
            assert!(submit(s, &v, -16, -16, 0.).is_empty());
            s.finish();
            assert_eq!(s.surfaces.len(), 6);
            s.surfaces.clone()
        };
        let first = draw(&mut s, &g);
        let bed = s
            .beds
            .iter()
            .map(|p| (p.xyz, p.uv, p.color))
            .collect::<Vec<_>>();
        g.pending.clear();
        g.ticks = 2;
        draw(&mut s, &g);
        assert!(!s.dirty);
        g.ticks = 3;
        let next = draw(&mut s, &g);
        assert!(s.dirty);
        assert_eq!(
            s.beds
                .iter()
                .map(|p| (p.xyz, p.uv, p.color))
                .collect::<Vec<_>>(),
            bed
        );
        for (a, b) in first.iter().zip(&next) {
            assert_eq!((a.xyz, a.color, a.uv[1]), (b.xyz, b.color, b.uv[1]));
            assert_eq!(a.uv[0] - b.uv[0], 0.5 / 128.);
            assert!((64.0..80.).contains(&(a.uv[1] * 128.)));
        }
        g.ticks = 192;
        for face in [1, 3, 2, 0] {
            g.sim.change(p, |n| n.face = face);
            assert!(g.pending.is_empty());
            let verts = draw(&mut s, &g);
            let [dx, _, dz] = crate::inventory::DIRECTIONS[face as usize];
            for a in verts {
                assert_eq!(a.uv[0], (a.xyz[0] * dx as f32 + a.xyz[2] * dz as f32) / 16.);
            }
        }
        // Blocked outlets and falling columns have no lateral current.
        assert!(g.replace([-1, 81, -2], 3, 0));
        draw(&mut s, &g);
        g.pending.clear();
        g.ticks += 3;
        draw(&mut s, &g);
        assert!(!s.dirty);
        assert!(g.replace([-1, 80, -1], 0, 0));
        assert!(g.replace([-1, 79, -1], 3, 0));
        assert!(g.replace([-1, 80, -1], STREAM, 0));
        assert_eq!(g.current(p), Some([-1, 80, -1]));
        draw(&mut s, &g);
        g.pending.clear();
        g.ticks += 3;
        draw(&mut s, &g);
        assert!(!s.dirty);
    }

    #[cfg(feature = "water-grade")]
    #[test]
    fn sloping_stream_shares_edges_across_zero_and_reacts_to_pressure_alone() {
        let mut g = Game::new(Terrain::islands(7));
        for x in -4..=4 {
            assert!(g.replace([x, 80, -1], 3, 0));
            for z in [-2, 0] {
                assert!(g.replace([x, 81, z], 3, 0));
            }
            let p = [x, 81, -1];
            let id = match x {
                -4 | 4 => 3,
                -3 => WATER,
                _ => STREAM,
            };
            assert!(g.replace(p, id, 1));
            if id == STREAM {
                g.sim.change(p, |n| n.level = (4 - x) as u8);
            }
        }
        let mut s = Shallows::default();
        let draw = |s: &mut Shallows, g: &Game, base: i32| {
            let shift = base * 16;
            s.begin(g, [base, 0], [0.5 - shift as f32, 83.59, 0.5], 4);
            for (origin, x, width) in [(-16, 14, 2), (0, 0, 4)] {
                let v = top(x, 15, 1, width, 3, STREAM);
                assert!(submit(s, &v, origin - shift, -16, 0.).is_empty());
            }
            s.finish();
            assert!(s.direct);
            assert_eq!(s.surfaces.len(), 36);
            s.surfaces
                .iter()
                .map(|v| {
                    let [x, y, z] = v.xyz;
                    [x + shift as f32, y, z]
                })
                .collect::<Vec<_>>()
        };
        let original = draw(&mut s, &g, 0);
        for [x, y, _] in &original {
            assert_eq!(*y, 82. - (x + 2.) * 0.125);
        }
        assert_eq!(original.iter().filter(|p| p[0] == 0.).count(), 6);
        g.pending.clear();
        assert_eq!(draw(&mut s, &g, -1), original);
        assert_eq!(draw(&mut s, &g, -1), original);
        assert!(!s.dirty);
        assert_eq!(g.current([3, 81, -1]), None);
        g.sim.change([3, 81, -1], |n| n.level = 5);
        let changed = draw(&mut s, &g, -1);
        assert!(s.dirty && g.pending.is_empty());
        assert_eq!(changed.last().unwrap()[1], 81.75);
        assert_eq!(&changed[..24], &original[..24]);
    }

    #[cfg(feature = "water-grade")]
    #[test]
    fn pending_removal_keeps_the_previous_bed_until_its_chunk_is_published() {
        use crate::stream::{Stream, DETAIL_LIMIT};
        let mut g = Game::new(Terrain::islands(7));
        let mut stream = Stream::new(g.terrain, 1, DETAIL_LIMIT);
        let a = [-1, 81, -1];
        let b = [0, 81, -1];
        let slot = stream.index([-1, -1]);
        stream.slots[slot].key = Some([-1, -1]);
        for p in [a, b] {
            assert!(g.replace(crate::dynamics::below(p), 3, 0));
            assert!(g.replace(p, WATER, 0));
        }
        let mut s = Shallows::default();
        let eye = [0.5, 83.59, 0.5];
        let top_a = top(15, 15, 1, 1, 3, WATER);
        let top_b = top(0, 15, 1, 1, 3, WATER);
        g.pending.clear();
        s.begin_resident(&g, [0, 0], eye, 4, &stream, false);
        assert!(submit(&mut s, &top_a, -16, -16, 0.).is_empty());
        assert!(submit(&mut s, &top_b, 0, -16, 0.).is_empty());
        s.finish();
        assert!(g.replace(a, 0, 0));
        assert!(g.replace(b, 0, 0));
        g.pending.clear();
        stream.dirty_sections([-1, -1], 1 << 5);
        // Only A still uses the old water mesh. B must not keep the
        // stale top even though the two columns used to touch.
        for edited in [true, false] {
            s.begin_resident(&g, [0, 0], eye, 4, &stream, edited);
            assert!(submit(&mut s, &top_a, -16, -16, 0.).is_empty());
            assert!(s.eligible(0, 82, -1, WATER).is_none());
            s.finish();
            assert!(s.waiting && s.surfaces.iter().any(|p| p.color >> 24 < 255));
        }
        stream.slots[slot].dirty_sections = 0;
        s.begin_resident(&g, [0, 0], eye, 4, &stream, false);
        s.finish();
        assert!(!s.waiting && s.surfaces.is_empty() && s.beds.is_empty());
        assert!(s.eligible(-1, 82, -1, WATER).is_none());
    }

    #[cfg(feature = "water-grade")]
    #[test]
    fn downstream_grade_meets_opaque_edges_and_falling_water() {
        let mut g = Game::new(Terrain::islands(7));
        for z in -7..=1 {
            for x in [-1, 1] {
                assert!(g.replace([x, 81, z], 3, 0));
            }
            assert!(g.replace([0, 80, z], 3, 0));
            assert!(g.replace([0, 81, z], STREAM, 0));
            g.sim.change([0, 81, z], |n| n.level = 3);
        }
        let mut s = Shallows::default();
        let read = |s: &mut Shallows, g: &Game| {
            s.begin(g, [0, 0], [0.5, 83.59, 0.5], 4);
            [-6, -5, -2, -1, 0].map(|z| s.waterline(1, 82, z))
        };
        assert_eq!(read(&mut s, &g), [82., 81.5, 81.5, 81.5, 81.5]);
        assert!(g.replace([0, 79, -2], 3, 0));
        assert!(g.replace([0, 80, -2], STREAM, 0));
        assert_eq!(read(&mut s, &g), [82., 81.5, 82., 82., 81.5]);
        assert!(g.replace([1, 81, -1], 0, 0));
        assert_eq!(read(&mut s, &g)[4], 82.);
    }

    #[test]
    fn eye_inside_a_water_column_can_see_both_banks() {
        let mut g = Game::new(Terrain::islands(7));
        assert!(g.replace([-1, 80, -1], 3, 0));
        assert!(g.replace([-1, 81, -1], WATER, 0));
        for [dx, dz] in [[-1, 0], [1, 0], [0, -1], [0, 1]] {
            assert!(g.replace([-1 + dx, 81, -1 + dz], 3, 0));
        }
        let mut s = Shallows::default();
        let v = top(15, 15, 1, 1, 3, WATER);
        for offset in [-0.9, -0.5, -0.1, 0.1] {
            s.begin(&g, [0, 0], [offset, 83.59, -0.5], 4);
            assert!(s.direct);
            assert!(submit(&mut s, &v, -16, -16, 0.).is_empty());
            s.finish();
            for axis in [0, 2] {
                for edge in [-1., 0.] {
                    let faces = s
                        .beds
                        .chunks_exact(6)
                        .filter(|face| face.iter().all(|p| p.xyz[axis] == edge))
                        .count();
                    let visible = axis == 2 || offset < 0. || edge == -1.;
                    assert_eq!(
                        faces,
                        usize::from(visible),
                        "eye {offset}, axis {axis}, edge {edge}"
                    );
                }
            }
        }
    }

    #[test]
    fn water_samples_match_point_queries_at_chunk_and_layer_boundaries() {
        let mut g = Game::new(Terrain::islands(7));
        let mut s = Shallows::default();
        for pass in 0..3 {
            if pass != 0 {
                for z in -29i32..=27 {
                    for x in -29i32..=27 {
                        let h = 19 + (x * 7 - z * 11).rem_euclid(17);
                        let material =
                            [0, 3, WATER, STREAM, OPEN, LAVA][(x + 2 * z).rem_euclid(6) as usize];
                        g.edits
                            .set(g.terrain, [x, h, z], if pass == 1 { material } else { 0 });
                    }
                }
            }
            for radius in [4, 8] {
                for (x, z) in [(-17, -16), (-9, -7), (-1, 0), (7, 8), (15, 16)] {
                    let eye = [x as f32 + 0.25, 33.25, z as f32 + 0.75];
                    s.begin(&g, [0, 0], eye, radius);
                    let edge = radius + 1;
                    for (i, col) in s.columns.iter().enumerate() {
                        let u = x + i as i32 % s.side - edge;
                        let v = z + i as i32 / s.side - edge;
                        let mut expected = Column {
                            blocks: from_fn(|j| g.block([u, 33 - j as i32, v])),
                            ..Column::default()
                        };
                        expected.classify();
                        assert_eq!(col.blocks, expected.blocks, "pass {pass} at {u}, {v}");
                        assert_eq!((col.start, col.depth), (expected.start, expected.depth));
                    }
                }
            }
        }
    }

    #[test]
    fn disabling_releases_vertices_and_forgets_the_previous_island() {
        let (mut g, eye) = basin();
        let mut s = Shallows::default();
        let v = top(15, 15, 1, 1, 3, WATER);
        s.begin(&g, [0, 0], eye, 4);
        assert!(submit(&mut s, &v, -16, -16, 0.).is_empty());
        s.finish();
        assert!(!s.surfaces.is_empty());
        s.disable();
        s.disable();
        assert_eq!(s.bytes(), 0);
        assert_eq!(submit(&mut s, &v, -16, -16, 0.), v);
        assert!(g.replace([-1, 80, -1], 0, 0));
        g.pending.clear();
        s.begin(&g, [0, 0], eye, 4);
        assert_eq!(submit(&mut s, &v, -16, -16, 0.), v);
        assert!(s.beds.is_empty() && s.surfaces.is_empty());
    }

    #[test]
    fn only_supported_water_columns_are_opened() {
        for (layers, depth) in [
            ([WATER, 3, 0, 0], 1),
            ([STREAM, WATER, 3, 0], 2),
            ([WATER, STREAM, WATER, 3], 3),
            ([WATER, WATER, WATER, WATER], 0),
            ([MOLTEN, 3, 0, 0], 0),
            ([LAVA, 3, 0, 0], 0),
            ([WATER, LAVA, 0, 0], 0),
            ([WATER, 0, 0, 0], 0),
            ([WATER, OPEN, 0, 0], 0),
        ] {
            let mut c = Column::default();
            c.blocks[9..].copy_from_slice(&layers);
            c.classify();
            assert_eq!(c.depth, depth);
        }
    }

    #[test]
    fn top_replacement_preserves_every_opaque_run_and_triangle_area() {
        let (g, eye) = basin();
        let mut s = Shallows::default();
        s.begin(&g, [0, 0], eye, 4);
        let mut mesh = Vec::new();
        let mut expected = Vec::new();
        for material in [WATER, LAVA, 3, STREAM, MOLTEN] {
            for dir in 0..6 {
                let v = top(12, 11, 5, 4, dir, material);
                mesh.extend_from_slice(&v);
                if dir != 3 || material != WATER {
                    expected.extend_from_slice(&v);
                }
            }
        }
        assert_eq!(submit(&mut s, &mesh, -16, -16, 0.), expected);
        s.finish();
        assert!(s.dirty && s.direct);
        assert_eq!(s.surfaces.len(), 20 * 6);
        let mut area = 0.;
        for v in s.surfaces.chunks_exact(3) {
            let [a, b, c] = [v[0].xyz, v[1].xyz, v[2].xyz];
            assert!(v.iter().all(|p| p.xyz[1] == 82.));
            area += ((b[2] - a[2]) * (c[0] - a[0]) - (c[2] - a[2]) * (b[0] - a[0])) * 0.5;
        }
        assert_eq!(area, 20.);
        assert!(s.surfaces.iter().any(|p| p.color >> 24 == 255));
        assert!(s.surfaces.iter().any(|p| p.color >> 24 < 200));
        assert!(s
            .beds
            .iter()
            .any(|p| p.xyz[1] == 81. && p.color == voxel::shade(3, 3)));
    }

    #[test]
    fn reuse_checks_mesh_edits_anchor_and_visibility() {
        let (mut g, eye) = basin();
        let mut s = Shallows::default();
        let mut v = top(15, 15, 1, 1, 3, WATER);
        let other = top(0, 15, 1, 1, 3, WATER);
        for count in [2, 1, 0] {
            s.begin(&g, [0, 0], eye, 8);
            g.pending.clear();
            if count >= 1 {
                assert!(submit(&mut s, &v, -16, -16, count as f32).is_empty());
            }
            if count >= 2 {
                assert!(submit(&mut s, &other, 0, -16, 0.).is_empty());
            }
            s.finish();
            assert_eq!(s.surfaces.len(), count * 6);
            assert_eq!(s.dirty, count == 2);
        }
        for tint in [1, 2] {
            s.begin(&g, [0, 0], eye, 8);
            v[0].color = tint;
            assert!(submit(&mut s, &v, -16, -16, 0.).is_empty());
            s.finish();
            assert!(s.dirty);
            assert_eq!(s.surfaces[0].color & 0xffffff, rgb(tint));
        }
        let other_eye = [16.5, eye[1], 16.5];
        s.begin(&g, [-1, -1], other_eye, 8);
        assert!(submit(&mut s, &v, 0, 0, 0.).is_empty());
        assert_eq!(s.surfaces[0].xyz, [15., 82., 15.]);
        assert!(g.replace([-1, 80, -1], 0, 0));
        s.begin(&g, [-1, -1], other_eye, 8);
        assert_eq!(submit(&mut s, &v, 0, 0, 0.), v);
        assert!(s.surfaces.is_empty());
    }

    #[test]
    fn simple_quad_paths_match_the_clipped_triangle_stream() {
        let mut actual = Vec::new();
        let mut expected = Vec::new();
        let mut counts = [0usize; 3];
        for i in 0..64 {
            let yaw = (i as f32 - 32.) * 0.093;
            let pitch = (i % 7) as f32 * 0.45 - 1.35;
            let eye = [-2.25, 83. + (i % 5) as f32 * 0.11, -0.0625];
            let view = camera::ge_view(camera::view(eye, yaw, pitch));
            for near in [0.10, 0.30] {
                let p = Projection {
                    view: &view,
                    near,
                    direct: false,
                };
                for x in -9..9 {
                    for z in -9..9 {
                        let mut points = [Near::default(); 10];
                        for k in 0..4 {
                            let a = i32::from(k >= 2);
                            let b = i32::from(k == 1 || k == 2);
                            let dy = if i % 2 == 0 { 0 } else { b };
                            let span = if i % 3 == 0 { 9 } else { 1 };
                            points[k] = p.point(
                                [x + a * span, 82 + dy, z + b - dy],
                                [a as f32 * 0.75, b as f32 / 8.],
                                [0x46b28810, 0x7278b33f, 0xf04ab964, 0xff54bb8a][k],
                            );
                        }
                        actual.clear();
                        expected.clear();
                        assert!(p.append(points, &mut actual));
                        polygon::<false, true>(points, &mut expected, near);
                        counts[match expected.len() {
                            0 => 0,
                            6 => 1,
                            _ => 2,
                        }] += 1;
                        assert_eq!(actual.len(), expected.len());
                        for (a, b) in actual.iter().zip(&expected) {
                            assert_eq!(a.xyz.map(f32::to_bits), b.xyz.map(f32::to_bits));
                            assert_eq!(a.uv.map(f32::to_bits), b.uv.map(f32::to_bits));
                            assert_eq!(a.color, b.color);
                        }
                    }
                }
            }
        }
        assert!(counts.iter().all(|&n| n > 100));
    }

    #[test]
    fn low_eye_clips_alpha_and_full_buffers_keep_the_original_quad() {
        let (g, mut eye) = basin();
        let v = top(12, 11, 5, 4, 3, WATER);
        let mut s = Shallows::default();
        eye[1] = 82.8;
        s.begin(&g, [0, 0], eye, 8);
        assert!(!s.direct);
        assert!(submit(&mut s, &v, -16, -16, -0.4).is_empty());
        assert!(!s.surfaces.is_empty());
        assert!(s
            .surfaces
            .iter()
            .all(|p| p.distances(0.30).iter().all(|d| *d >= -1e-4)));
        assert!(s.surfaces.iter().any(|p| p.color >> 24 < 255));
        s.begin(&g, [0, 0], eye, 8);
        s.beds.resize(LIMIT - 3, Near::default());
        assert_eq!(submit(&mut s, &v, -16, -16, 0.), v);
        assert_eq!(s.beds.len(), LIMIT - 3);
        assert!(s.surfaces.is_empty());
        assert_eq!(s.fallbacks, 1);
        eye[1] = 82.1;
        s.begin(&g, [0, 0], eye, 8);
        assert_eq!(submit(&mut s, &v, -16, -16, 0.), v);
    }
}
