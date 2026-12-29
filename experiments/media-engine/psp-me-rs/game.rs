//! PPSSPP ONLY. Normal game kernels, independent of the generic diagnostic buffers.
#[path = "window.rs"]
mod window;
use crate::{Backend, Error, Job, Ticket};
use alloc::{boxed::Box, vec::Vec};
use farcraft::{
    edit::Edits,
    lod::{FarVertex, Horizon, Patch},
    render::Work,
    stream::{Key, Stream},
    terrain::{Terrain, Tile},
};

pub const MAX_BATCH: usize = 16;
const QUADS: usize = 2048;
#[repr(align(64))]
pub struct Far {
    pub key: Key,
    pub patch: Patch,
    pub vertices: [FarVertex; 256],
}
impl Default for Far {
    fn default() -> Self {
        Self {
            key: [0; 2],
            patch: Patch::default(),
            vertices: [FarVertex::default(); 256],
        }
    }
}
#[repr(align(64))]
pub struct Columns {
    pub tile: Tile,
    pub biomes: [u8; 256],
}
impl Default for Columns {
    fn default() -> Self {
        Self {
            tile: Tile::default(),
            biomes: [0; 256],
        }
    }
}
impl Columns {
    fn generate(&mut self, t: Terrain, k: Key) {
        let [x, z] = k.map(|v| v * 16);
        self.tile.generate(t, x, z);
        for (i, b) in self.biomes.iter_mut().enumerate() {
            *b = t.biome(x + i as i32 % 16, z + i as i32 / 16) as u8;
        }
    }
}
#[repr(align(64))]
pub struct Fused {
    pub work: Work,
    pub edits: Edits,
    pub top: i32,
    pub skylight: bool,
}
impl Fused {
    pub fn new() -> Self {
        let mut work = Work::default();
        work.mesh.vertices.reserve_exact(QUADS * 4);
        Self {
            work,
            edits: Edits::default(),
            top: 0,
            skylight: false,
        }
    }
    fn snapshot(&mut self, k: Key, edits: &Edits) {
        self.edits.0.clear();
        if edits.0.is_empty() {
            return;
        }
        // Keep Edit::order (chunk x, chunk z, height) for overlay's binary searches.
        for x in k[0] - 1..=k[0] + 1 {
            for z in k[1] - 1..=k[1] + 1 {
                self.edits.0.extend_from_slice(edits.region([x, z]));
            }
        }
    }
    fn generate(&mut self, t: Terrain, k: Key) -> Result<(), Error> {
        let w = &mut self.work;
        w.tile.generate(t, k[0] * 16, k[1] * 16);
        self.top = w
            .tile
            .max_height()
            .max(self.edits.region(k).last().map_or(0, |e| e.cell[1]));
        w.mesh.clear();
        for y in (0..=self.top).step_by(16) {
            w.tile.fill(&mut w.section, y);
            self.edits.overlay(&mut w.section, k, y);
            if !w.mesh.append_fixed(&w.section, y, QUADS) {
                w.mesh.clear();
                return Err(Error::Overflow);
            }
        }
        self.skylight &= self.edits.0.is_empty() && t.islands;
        if self.skylight {
            farcraft::light::skylight(&w.tile, &mut w.mesh.vertices);
        }
        Ok(())
    }
}
pub enum Payload {
    Far(Box<[Far]>, usize, i32),
    Columns(Box<Columns>),
    Fused(Box<Fused>),
}
#[repr(align(64))]
pub struct Packet {
    pub terrain: Terrain,
    pub key: Key,
    pub revision: u64,
    pub data: Payload,
}
impl Job for Packet {
    #[inline(never)]
    fn execute(&mut self) -> Result<(), Error> {
        match &mut self.data {
            Payload::Far(p, n, step) => {
                if *n > p.len() || !matches!(*step, 8 | 16) {
                    return Err(Error::Invalid);
                }
                for out in &mut p[..*n] {
                    out.patch = Horizon::generate(self.terrain, out.key, *step, &mut out.vertices);
                }
            }
            Payload::Columns(c) => c.generate(self.terrain, self.key),
            Payload::Fused(f) => return f.generate(self.terrain, self.key),
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Cpu,
    Split,
    Full,
}

#[derive(Default, Clone, Copy)]
pub struct View {
    pub forward: [f32; 2],
    pub motion: [f32; 2],
    pub speed: f32,
    pub height: f32,
}
#[derive(Default, Clone, Copy)]
pub struct Counters {
    pub send: u32,
    pub collect: u32,
    pub apply: u32,
    pub copy: u32,
    pub moved: u32,
    pub skips: u32,
    pub blocked: u32,
    pub rejected: u32,
    pub max_depth: u32,
    pub speculative: u32,
    pub detail: [u32; 5],
    pub seam: u32,
    pub flush: u32,
    pub shaded: u32,
    pub deferred: u32,
    pub forced: u32,
    pub cap: u32,
    pub far_count: u32,
    pub ready: u32,
    pub bypass: u32,
    pub estimate: u32,
}
#[derive(Default, Clone, Copy)]
pub struct Stats {
    pub sent: u32,
    pub done: u32,
    pub cancelled: u32,
    pub errors: u32,
    pub cpu: u32,
    pub columns: u32,
    pub chunks: u32,
    pub patches: u32,
    pub cpu_far: u32,
    pub fallback: u32,
    pub waste: u32,
    pub busy_us: u64,
    pub wait_us: u64,
    pub oldest_us: u64,
    pub screen_us: u64,
    pub screen_n: u32,
    pub max_pending: usize,
    pub peak_bytes: usize,
    pub bytes: u64,
    pub peak_vertices: usize,
    pub stale: u32,
}
#[derive(Copy, Clone)]
pub struct Timer {
    pub now: fn() -> u64,
    pub idle: fn(),
}
#[derive(Copy, Clone)]
struct Active {
    ticket: Ticket,
    key: Key,
    revision: u64,
    start: u64,
    far: bool,
    cancel: bool,
}
/// Admission estimates are soft. Publication never yields halfway through a mesh.
#[derive(Default, Clone, Copy)]
pub struct Budget {
    pub policy: u8,
    pub limit: u32,
    pub offload: bool,
    pub prior_ge: u32,
    pub prior_sc: u32,
    pub elapsed: u32,
}
impl Budget {
    pub fn allowance(&self) -> u32 {
        match self.policy {
            0 | 1 => u32::MAX,
            2 => self.limit,
            3 => self
                .limit
                .min(16_300u32.saturating_sub(self.elapsed + self.prior_sc + 8500)),
            4 | 5 => self
                .limit
                .min(16_300u32.saturating_sub(self.elapsed + self.prior_sc + self.prior_ge)),
            _ => 0,
        }
    }
}
pub struct Pipeline<B> {
    pub budget: Budget,
    backend: Option<B>,
    timer: Timer,
    serial: u32,
    epoch: u32,
    near: Option<Box<Packet>>,
    far: Option<Box<Packet>>,
    active: Option<Active>,
    keys: Vec<Key>,
    avg_us: u64,
    pub stats: Stats,
    pub meter: Counters,
    pub local: [f32; 2],
    pub optimized: bool,
    window: Option<Box<window::Window>>,
    pub mode: Mode,
    pub batch: usize,
    pub lockstep: bool,
    published_sum: u64,
    published_n: u32,
    pub last_chunk: Option<Key>,
    pub blocked: bool,
}
fn packet(data: Payload) -> Box<Packet> {
    Box::new(Packet {
        terrain: Terrain::islands(0),
        key: [0; 2],
        revision: 0,
        data,
    })
}
impl<B: Backend<Box<Packet>>> Pipeline<B> {
    pub fn new(backend: Option<B>, mode: Mode, batch: usize, timer: Timer) -> Self {
        assert!(matches!(batch, 1 | 2 | 4 | 8 | 16));
        let near = match mode {
            Mode::Cpu => None,
            Mode::Split => Some(packet(Payload::Columns(Box::default()))),
            Mode::Full => Some(packet(Payload::Fused(Box::new(Fused::new())))),
        };
        let buf = (0..batch)
            .map(|_| Far::default())
            .collect::<Vec<_>>()
            .into_boxed_slice();
        Self {
            backend,
            timer,
            serial: 0,
            epoch: 1,
            near,
            far: Some(packet(Payload::Far(buf, 0, 8))),
            active: None,
            keys: Vec::new(),
            avg_us: 5000,
            stats: Stats::default(),
            meter: Counters::default(),
            local: [8.; 2],
            optimized: false,
            budget: Budget::default(),
            window: None,
            mode,
            batch,
            lockstep: false,
            published_sum: 0,
            published_n: 0,
            last_chunk: None,
            blocked: false,
        }
    }
    pub fn pending(&self) -> usize {
        self.active.is_some() as usize + self.window.as_ref().map_or(0, |w| w.outstanding())
    }
    pub fn inflight_chunk(&self) -> Option<Key> {
        self.active.filter(|a| !a.far).map(|a| a.key)
    }
    pub fn buffer_bytes(&self) -> usize {
        self.window.as_ref().map_or(0, |w| w.memory())
            + self.batch * size_of::<Far>()
            + size_of::<Packet>()
            + self.keys.capacity() * size_of::<Key>()
            + match self.mode {
                Mode::Cpu => 0,
                Mode::Split => size_of::<Columns>() + size_of::<Packet>(),
                Mode::Full => size_of::<Fused>() + size_of::<Packet>() + 5832 + QUADS * 32,
            }
    }
    fn send(&mut self, p: Box<Packet>, far: bool) -> Result<(), Box<Packet>> {
        if self.active.is_some()
            || self.blocked
            || self.mode == Mode::Cpu
            || self.serial >= u32::MAX - 1
        {
            return Err(p);
        }
        let Some(b) = self.backend.as_mut() else {
            return Err(p);
        };
        self.serial += 1;
        let ticket = Ticket {
            generation: self.epoch,
            id: self.serial,
        };
        let a = Active {
            ticket,
            key: p.key,
            revision: p.revision,
            start: (self.timer.now)(),
            far,
            cancel: false,
        };
        b.start(ticket, p)?;
        self.meter.send += ((self.timer.now)() - a.start) as u32;
        self.active = Some(a);
        self.stats.sent += 1;
        Ok(())
    }
    fn receive(&mut self, wait: bool) -> Option<(Active, Box<Packet>, bool)> {
        let a = self.active?;
        let begin = (self.timer.now)();
        loop {
            if let Some(r) = self.backend.as_mut()?.poll() {
                let now = (self.timer.now)();
                if r.ticket != a.ticket {
                    self.blocked = true;
                    self.stats.errors += 1;
                    return None;
                }
                let took = now.saturating_sub(a.start);
                if wait {
                    self.stats.wait_us += now - begin;
                }
                self.stats.done += 1;
                self.stats.busy_us += took;
                self.stats.oldest_us = self.stats.oldest_us.max(took);
                self.avg_us = (self.avg_us * 7 + took) / 8;
                self.active = None;
                if r.status.is_err() {
                    self.stats.errors += 1;
                }
                return Some((a, r.buffer, r.status.is_ok()));
            }
            let now = (self.timer.now)();
            self.stats.oldest_us = self.stats.oldest_us.max(now - a.start);
            if now - a.start > 2_000_000 {
                // No ownership transfer on timeout. Keep the pointer quarantined.
                if !self.blocked {
                    self.stats.errors += 1;
                }
                self.blocked = true;
                self.active.as_mut().unwrap().cancel = true;
                if wait {
                    self.stats.wait_us += now - begin;
                }
                return None;
            }
            if !wait {
                return None;
            }
            (self.timer.idle)();
        }
    }
    pub fn reset_world(&mut self) -> bool {
        self.epoch += 1;
        if let Some(mut w) = self.window.take() {
            let safe = w.drain(self);
            self.window = Some(w);
            if !safe {
                return false;
            }
        }
        if let Some(a) = self.active.as_mut() {
            a.cancel = true;
        }
        if let Some((a, p, _)) = self.receive(true) {
            self.stats.cancelled += 1;
            self.stats.waste += 1;
            if a.far {
                self.far = Some(p)
            } else {
                self.near = Some(p)
            }
        }
        self.active.is_none()
    }
    pub fn stop(&mut self) -> bool {
        self.reset_world() && self.backend.as_mut().is_none_or(|b| b.stop())
    }
    fn published(&mut self, started: u64) {
        self.published_sum += started;
        self.published_n += 1;
    }
    /// First display swap carrying the accepted buffers, regardless of visibility.
    pub fn presented(&mut self) {
        self.stats.screen_us += (self.timer.now)() * self.published_n as u64 - self.published_sum;
        self.stats.screen_n += self.published_n;
        self.published_n = 0;
        self.published_sum = 0;
    }
    pub fn horizon(&mut self, s: &Stream, h: &mut Horizon, mut upload: impl FnMut(&[FarVertex])) {
        h.missing(s.center, &mut self.keys);
        if self.keys.is_empty() {
            return;
        }
        let keys = core::mem::take(&mut self.keys);
        for group in keys.chunks(self.batch) {
            let Some(mut p) = self.far.take() else { break };
            p.terrain = s.terrain;
            let Payload::Far(ref mut slabs, ref mut count, ref mut step) = p.data else {
                unreachable!()
            };
            *step = h.spacing();
            *count = group.len();
            for (out, k) in slabs.iter_mut().zip(group) {
                out.key = *k;
            }
            let mut on_me = false;
            let mut start = 0;
            let mut p = match self.send(p, true) {
                Err(p) => p,
                Ok(()) => {
                    let Some((a, p, ok)) = self.receive(true) else {
                        break;
                    };
                    on_me = ok && a.ticket.generation == self.epoch && !a.cancel;
                    start = a.start;
                    p
                }
            };
            if !on_me {
                if self.mode != Mode::Cpu {
                    self.stats.fallback += group.len() as u32;
                }
                p.execute().unwrap();
            }
            let Payload::Far(slabs, n, _) = &p.data else {
                unreachable!()
            };
            for item in &slabs[..*n] {
                if let Some(i) = h.install(s.center, item.patch, &item.vertices[..h.count * 16]) {
                    upload(h.patch(i));
                    if on_me {
                        self.stats.patches += 1;
                    } else {
                        self.stats.cpu_far += 1;
                    }
                    self.stats.bytes += (h.count * 16 * 8) as u64;
                }
            }
            if on_me {
                self.published(start);
            }
            self.far = Some(p);
        }
        self.keys = keys;
    }
    fn priority(&self, s: &Stream, k: Key, v: View) -> (i32, i32) {
        self.priority_at(s, k, v, s.center)
    }
    fn priority_at(&self, s: &Stream, k: Key, v: View, center: Key) -> (i32, i32) {
        let dx = k[0] - center[0];
        let dz = k[1] - center[1];
        let range = dx.abs().max(dz.abs());
        let dot = |d: [f32; 2]| (dx as f32 * d[0] + dz as f32 * d[1]) * 16.;
        let lead = dot(v.motion);
        let look = dot(v.forward);
        let eta = (range * 16) as f32 / v.speed.max(1.);
        // A/B replays must not change publication order with measured latency.
        let pressure = if self.lockstep || self.optimized {
            0.
        } else {
            self.pending() as f32 + self.avg_us as f32 / 16667.
        };
        let class = if range <= 1 && !s.has(k) {
            0
        } else if s.has(k) && s.dirty_key(k) {
            1
        } else if lead > 0. && eta < 1.5 + pressure {
            2
        } else if look > 0. || range < s.radius {
            4
        } else if lead >= 0. {
            5
        } else {
            6
        };
        let score = range * 100 + (eta * 10.) as i32 - (lead * 0.8 + look * 0.5) as i32;
        (class, score)
    }
    fn inline(
        &mut self,
        s: &mut Stream,
        k: Key,
        e: &Edits,
        cache: Option<&Tile>,
        fallback: bool,
    ) -> Option<usize> {
        if !s.select(k) {
            return None;
        }
        if fallback {
            self.stats.fallback += 1;
        }
        let cache = cache.map(|tile| ([k[0] * 16, k[1] * 16], tile));
        for _ in 0..8 {
            if let Some(i) = s.step_cached(e, cache) {
                self.stats.cpu += 1;
                return Some(i);
            }
            if s.surveying() {
                break;
            }
        }
        None
    }
    fn finish_near(&mut self, s: &mut Stream, e: &Edits, wait: bool) -> Option<usize> {
        let (a, p, ok) = self.receive(wait)?;
        let k = a.key;
        let i = if a.cancel
            || a.ticket.generation != self.epoch
            || s.revision != a.revision
            || p.terrain != s.terrain
            || !s.candidates().contains(&k)
        {
            self.stats.cancelled += 1;
            self.stats.waste += 1;
            if s.revision != a.revision {
                self.stats.stale += 1;
            }
            None
        } else if !ok {
            self.stats.waste += 1;
            self.inline(s, k, e, None, true)
        } else {
            let i = match &p.data {
                Payload::Fused(f) => {
                    let i = s.accept(k, a.revision, &f.work.tile, &f.work.mesh, f.top, e);
                    if i.is_some() {
                        self.stats.chunks += 1;
                    }
                    i
                }
                Payload::Columns(c) => self.inline(s, k, e, Some(&c.tile), false),
                _ => unreachable!(),
            };
            if i.is_some() {
                self.stats.columns += 1;
                self.published(a.start);
            }
            i
        };
        self.near = Some(p);
        i
    }
    /// Called after focus and the previous GE fence. At most one new near publication.
    fn tight(&self, s: &Stream) -> bool {
        s.bytes() > 7 << 20 || (self.stats.bytes > 4 << 20 && self.avg_us > 50_000)
    }
    fn next_key(&self, s: &Stream, v: View) -> Option<Key> {
        // The inline path swap-removes and the fused path retains. Resolve equal
        // priorities by position, independently of either queue's physical order.
        s.candidates()
            .iter()
            .copied()
            .min_by_key(|&k| (self.priority(s, k, v), k))
    }
    fn launch(&mut self, s: &Stream, e: &Edits, k: Key) -> bool {
        let Some(mut p) = self.near.take() else {
            return false;
        };
        p.terrain = s.terrain;
        p.key = k;
        p.revision = s.revision;
        if let Payload::Fused(f) = &mut p.data {
            f.snapshot(k, e);
        }
        if let Err(p) = self.send(p, false) {
            self.near = Some(p);
            return false;
        }
        true
    }
    pub fn near(&mut self, s: &mut Stream, e: &Edits, v: View, loading: bool) -> Option<usize> {
        self.last_chunk = None;
        let depth = s.pending();
        self.stats.max_pending = self.stats.max_pending.max(depth);
        let wait = loading || self.lockstep;
        let mut result = None;
        if let Some(a) = self.active.as_mut() {
            if a.far {
                return self.emergency(s, e);
            }
            if !s.candidates().contains(&a.key) || a.revision != s.revision {
                a.cancel = true;
            }
            result = self.finish_near(s, e, wait);
        }
        if result.is_none() {
            let k = self.next_key(s, v)?;
            let urgent = self.priority(s, k, v).0 <= 1;
            let tight = self.tight(s);
            if let Some(a) = self.active {
                if urgent || self.blocked || (self.timer.now)() - a.start > 100_000 {
                    result = self.inline(s, k, e, None, true);
                }
            } else if self.mode == Mode::Cpu
                || self.blocked
                || (!loading && !wait && (urgent || tight))
            {
                result = self.inline(s, k, e, None, self.mode != Mode::Cpu);
            } else if self.launch(s, e, k) {
                result = self.finish_near(s, e, wait);
            } else {
                result = self.inline(s, k, e, None, true);
            }
        }
        if let Some(i) = result {
            self.last_chunk = s.slots[i].key;
            let bytes = s.slots[i].mesh.vertices.len() * 8;
            self.stats.bytes += bytes as u64;
            self.stats.peak_vertices = self.stats.peak_vertices.max(bytes);
        }
        result
    }
    fn emergency(&mut self, s: &mut Stream, e: &Edits) -> Option<usize> {
        let k = *s.candidates().last()?;
        self.inline(s, k, e, None, true)
    }
    pub fn frame(
        &mut self,
        s: &mut Stream,
        h: &mut Horizon,
        e: &Edits,
        v: View,
        upload_near: impl FnMut(&[farcraft::render::Vertex]),
        upload_far: impl FnMut(&[FarVertex]),
    ) {
        self.frame_cached(s, h, e, v, None, upload_near, upload_far)
    }
    /// An optional immutable tile from the current game world. The worker
    /// never observes the tile. Only urgent local rebuilding can borrow it.
    pub fn frame_cached(
        &mut self,
        s: &mut Stream,
        h: &mut Horizon,
        e: &Edits,
        v: View,
        cache: Option<(Key, &Tile)>,
        mut upload_near: impl FnMut(&[farcraft::render::Vertex]),
        mut upload_far: impl FnMut(&[FarVertex]),
    ) {
        if let Some(mut w) = self.window.take() {
            w.advance(self, s, h, e, v, cache, upload_near, upload_far);
            self.window = Some(w);
            return;
        }
        let critical = s
            .candidates()
            .iter()
            .any(|&k| self.priority(s, k, v).0 <= 2);
        let first = v.height >= 80. && !critical && self.pending() == 0;
        if first {
            self.horizon(s, h, &mut upload_far);
        }
        if let Some(i) = self.near(s, e, v, false) {
            upload_near(&s.slots[i].mesh.vertices);
        }
        if !first {
            self.horizon(s, h, &mut upload_far);
        }
        let old = h.updates;
        h.sync(s, &mut upload_far);
        self.stats.cpu_far += h.updates - old;
        self.stats.fallback += h.updates - old;
        // Keep the next independent snapshot in flight while the SC draws.
        if !self.lockstep
            && !self.blocked
            && self.mode != Mode::Cpu
            && self.pending() == 0
            && !self.tight(s)
        {
            if let Some(k) = self.next_key(s, v) {
                if self.priority(s, k, v).0 > 1 {
                    self.launch(s, e, k);
                }
            }
        }
        self.stats.peak_bytes = self
            .stats
            .peak_bytes
            .max(self.buffer_bytes() + h.bytes() + s.bytes());
    }
}
