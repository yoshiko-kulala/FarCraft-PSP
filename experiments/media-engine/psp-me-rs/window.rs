//! One worker, bounded exclusive reservations. Only the SC edits this table.
//! A None buffer is on loan. Do not even inspect an in-flight mesh.
use super::*;
use farcraft::render::Mesh;
const FAR_SLOTS: usize = 6;
const EDIT_LIMIT: usize = 512;
struct Slot {
    buffer: Option<Box<Packet>>,
    job: Option<Active>,
    group: [Key; MAX_BATCH],
    len: usize,
}
impl Slot {
    fn new(data: Payload) -> Self {
        Self {
            buffer: Some(packet(data)),
            job: None,
            group: [[0; 2]; MAX_BATCH],
            len: 0,
        }
    }
    fn covers(&self, k: Key) -> bool {
        self.job.is_some_and(|a| {
            !a.cancel
                && if a.far {
                    self.group[..self.len].contains(&k)
                } else {
                    a.key == k
                }
        })
    }
}
pub(super) struct Window {
    slots: Vec<Slot>,
    width: usize,
    spares: Vec<Mesh>,
    missing: Vec<Key>,
    forecast: Key,
    late: u32,
    bytes: usize,
    no_transfer: bool,
    held: u8,
}
fn adjacent(a: Key, b: Key, r: i32) -> bool {
    (0..2).all(|i| a[i].abs_diff(b[i]) <= r as u32)
}
impl Window {
    pub(super) fn outstanding(&self) -> usize {
        self.slots.iter().filter(|s| s.buffer.is_none()).count()
    }
    pub(super) fn memory(&self) -> usize {
        self.bytes
            + self.spares.iter().map(|m| m.bytes()).sum::<usize>()
            + self.missing.capacity() * size_of::<Key>()
    }
    fn forecast(s: &Stream, v: View, local: [f32; 2], seconds: f32) -> Key {
        core::array::from_fn(|i| {
            let p = local[i] + v.motion[i] * v.speed * seconds;
            s.center[i]
                + if p < 0. {
                    -1
                } else if p >= 16. {
                    1
                } else {
                    0
                }
        })
    }
    fn queue<B: Backend<Box<Packet>>>(
        &mut self,
        p: &mut Pipeline<B>,
        i: usize,
        s: &Stream,
        k: Key,
        edits: &Edits,
        spacing: i32,
    ) -> bool {
        if p.blocked || p.serial >= u32::MAX - 1 {
            return false;
        }
        let Some(backend) = p.backend.as_mut() else {
            return false;
        };
        let begin = (p.timer.now)();
        let slot = &mut self.slots[i];
        let mut task = slot.buffer.take().unwrap();
        task.key = k;
        task.terrain = s.terrain;
        task.revision = s.stamp(k);
        let far = i >= self.width;
        match &mut task.data {
            Payload::Fused(f) => {
                if !edits.0.is_empty() {
                    let count: usize = (-1..=1)
                        .flat_map(|x| (-1..=1).map(move |z| [k[0] + x, k[1] + z]))
                        .map(|a| edits.region(a).len())
                        .sum();
                    if count > EDIT_LIMIT {
                        slot.buffer = Some(task);
                        p.meter.blocked += 1;
                        return false;
                    }
                }
                f.snapshot(k, edits);
                f.skylight = !self.no_transfer && p.budget.offload && f.edits.0.is_empty();
            }
            Payload::Far(arr, n, d) => {
                *n = slot.len;
                *d = spacing;
                for (dst, key) in arr.iter_mut().zip(&slot.group[..slot.len]) {
                    dst.key = *key;
                }
            }
            _ => unreachable!(),
        }
        p.serial += 1;
        let ticket = Ticket {
            generation: p.epoch,
            id: p.serial,
        };
        let job = Active {
            ticket,
            key: k,
            revision: task.revision,
            start: (p.timer.now)(),
            far,
            cancel: false,
        };
        let ok = match backend.start(ticket, task) {
            Ok(()) => {
                slot.job = Some(job);
                p.stats.sent += 1;
                true
            }
            Err(t) => {
                slot.buffer = Some(t);
                p.meter.blocked += 1;
                false
            }
        };
        p.meter.send += ((p.timer.now)() - begin) as u32;
        p.meter.max_depth = p.meter.max_depth.max(self.outstanding() as u32);
        ok
    }
    fn harvest<B: Backend<Box<Packet>>>(&mut self, p: &mut Pipeline<B>) {
        let Some(b) = p.backend.as_mut() else { return };
        let start = (p.timer.now)();
        while let Some(reply) = b.poll() {
            let Some(slot) = self
                .slots
                .iter_mut()
                .find(|x| x.buffer.is_none() && x.job.is_some_and(|a| a.ticket == reply.ticket))
            else {
                p.blocked = true;
                p.stats.errors += 1;
                break;
            };
            let a = slot.job.as_mut().unwrap();
            let took = (p.timer.now)() - a.start;
            p.stats.busy_us += took;
            p.stats.oldest_us = p.stats.oldest_us.max(took);
            p.avg_us = (7 * p.avg_us + took) / 8;
            p.stats.done += 1;
            if reply.status.is_err() {
                a.cancel = true;
                p.stats.errors += 1;
            }
            slot.buffer = Some(reply.buffer);
        }
        let now = (p.timer.now)();
        for slot in self.slots.iter_mut().filter(|x| x.buffer.is_none()) {
            let a = slot.job.as_mut().unwrap();
            p.stats.oldest_us = p.stats.oldest_us.max(now - a.start);
            if now - a.start > 2_000_000 && !p.blocked {
                p.blocked = true;
                p.stats.errors += 1;
                a.cancel = true;
            }
        }
        p.meter.collect += (now - start) as u32;
    }
    pub(super) fn drain<B: Backend<Box<Packet>>>(&mut self, p: &mut Pipeline<B>) -> bool {
        let start = (p.timer.now)();
        for slot in &mut self.slots {
            if let Some(a) = &mut slot.job {
                a.cancel = true;
            }
        }
        while self.outstanding() != 0 {
            self.harvest(p);
            if self.outstanding() == 0 {
                break;
            }
            if p.blocked || (p.timer.now)() - start > 2_000_000 {
                p.blocked = true;
                return false;
            }
            (p.timer.idle)();
        }
        for slot in &mut self.slots {
            if slot.job.take().is_some() {
                p.stats.cancelled += 1;
                p.stats.waste += 1;
            }
        }
        self.late = 0;
        true
    }
    fn submit_near<B: Backend<Box<Packet>>>(
        &mut self,
        p: &mut Pipeline<B>,
        s: &Stream,
        e: &Edits,
        v: View,
        local: [f32; 2],
    ) {
        // Extrapolate from the current velocity, never from the replay file.
        // Score the union of retained requests and the incoming strip using
        // the next origin. Avoid a priority inversion on diagonal crossings.
        let next = Self::forecast(s, v, local, 1. / 30.);
        let ahead = Self::forecast(s, v, local, 0.04 + (p.avg_us.min(30000) as f32 / 1e6));
        let r = s.radius;
        for i in 0..self.width {
            if self.slots[i].job.is_some() {
                continue;
            }
            let free = |k: Key| !self.slots[..self.width].iter().any(|t| t.covers(k));
            let rank = |k: Key| (p.priority_at(s, k, v, next), k);
            let mut best = s
                .candidates()
                .iter()
                .copied()
                .filter(|&k| adjacent(k, next, r) && free(k))
                .map(rank)
                .min();
            let predict = if next != s.center {
                next
            } else if best.is_none() {
                ahead
            } else {
                s.center
            };
            if predict != s.center {
                let mut consider = |k: Key| {
                    if !free(k) {
                        return;
                    }
                    let candidate = (p.priority_at(s, k, v, predict), k);
                    if best.is_none_or(|b| candidate < b) {
                        best = Some(candidate);
                    }
                };
                for j in -r..=r {
                    for axis in 0..2 {
                        let delta = predict[axis] - s.center[axis];
                        if delta == 0 {
                            continue;
                        }
                        let mut k = predict;
                        k[axis] += delta * r;
                        k[1 - axis] += j;
                        consider(k);
                    }
                }
            }
            let choice = best.map(|(_, k)| k);
            if choice.is_some_and(|k| !adjacent(k, s.center, r)) {
                p.meter.speculative += 1;
            }
            let Some(k) = choice else { break };
            if !self.queue(p, i, s, k, e, 0) {
                break;
            }
        }
    }
    fn submit_far<B: Backend<Box<Packet>>>(
        &mut self,
        p: &mut Pipeline<B>,
        s: &Stream,
        h: &Horizon,
        e: &Edits,
        v: View,
    ) {
        if self.slots[self.width..].iter().all(|x| x.job.is_some()) {
            return;
        }
        h.missing(s.center, &mut self.missing);
        if self.missing.is_empty()
            && self.forecast.map(|x| x.div_euclid(4)) != s.center.map(|x| x.div_euclid(4))
        {
            h.missing(self.forecast, &mut self.missing);
        }
        if self.missing.is_empty() {
            return;
        }
        self.missing
            .retain(|k| !self.slots[self.width..].iter().any(|t| t.covers(*k)));
        let direction = |k: &Key| {
            let a = (k[0] * 4 - s.center[0]) as f32;
            let b = (k[1] * 4 - s.center[1]) as f32;
            (a * (v.forward[0] + v.motion[0]) + b * (v.forward[1] + v.motion[1])) as i32
        };
        self.missing.sort_unstable_by_key(direction);
        // Retain completed guard patches outside the worker ring. Avoid
        // monopolizing the worker with speculative batches.
        let mut allowance = if h.deferred == 0 { 2 } else { 4 };
        for i in self.width..self.slots.len() {
            if allowance == 0 || self.outstanding() >= 7 {
                break;
            }
            if self.slots[i].job.is_some() {
                continue;
            }
            let count = self.missing.len().min(p.batch);
            if count == 0 {
                break;
            }
            self.slots[i].len = count;
            for j in 0..count {
                self.slots[i].group[j] = self.missing.pop().unwrap();
            }
            allowance -= 1;
            if !self.queue(p, i, s, [0, 0], e, h.spacing()) {
                break;
            }
        }
    }
    pub(super) fn advance<B: Backend<Box<Packet>>>(
        &mut self,
        p: &mut Pipeline<B>,
        s: &mut Stream,
        h: &mut Horizon,
        e: &Edits,
        v: View,
        cache: Option<(Key, &Tile)>,
        mut near: impl FnMut(&[farcraft::render::Vertex]),
        mut far: impl FnMut(&[FarVertex]),
    ) {
        self.harvest(p);
        let now = (p.timer.now)();
        self.forecast = Self::forecast(s, v, p.local, 0.30);
        let mut ready = None;
        let want = p.next_key(s, v);
        let limit = p.budget.allowance();
        p.meter.cap = limit;
        let mut applied = 0;
        let reserve = if p.budget.policy == 5 && want.is_some() {
            p.budget.limit.min(750)
        } else {
            0
        };
        p.last_chunk = None;
        p.stats.max_pending = p.stats.max_pending.max(s.pending());
        for (i, slot) in self.slots.iter_mut().enumerate() {
            let Some(a) = slot.job.as_mut() else { continue };
            if a.ticket.generation != p.epoch {
                a.cancel = true;
            }
            if !a.far {
                if a.revision != s.stamp(a.key) {
                    if !a.cancel {
                        p.stats.stale += 1;
                    }
                    a.cancel = true;
                }
                if !(s.candidates().contains(&a.key)
                    || (!adjacent(a.key, s.center, s.radius)
                        && adjacent(a.key, self.forecast, s.radius)))
                {
                    a.cancel = true;
                }
            } else if !slot.group[..slot.len]
                .iter()
                .any(|&k| h.inside(s.center, k) || h.inside(self.forecast, k))
            {
                a.cancel = true;
            }
            let Some(t) = slot.buffer.as_ref() else {
                continue;
            };
            if t.terrain != s.terrain || t.key != a.key || t.revision != a.revision {
                a.cancel = true;
                p.meter.rejected += 1;
            }
            if a.cancel {
                slot.job = None;
                p.stats.cancelled += 1;
                p.stats.waste += 1;
            } else if a.far {
                let Payload::Far(arr, n, step) = &t.data else {
                    unreachable!()
                };
                let mut accepted = 0;
                let mut hold = false;
                for r in &arr[..*n] {
                    if !h.inside(s.center, r.key) {
                        hold |= h.inside(self.forecast, r.key);
                        continue;
                    }
                    if *step != h.spacing() || r.patch.key != Some(r.key) {
                        p.meter.rejected += 1;
                        continue;
                    }
                    if h.resident(r.key) {
                        continue;
                    }
                    let copy = (p.timer.now)();
                    if (p.budget.policy == 1 && applied >= 1)
                        || (p.budget.policy >= 2
                            && applied > 0
                            && (copy - now) as u32 + reserve >= limit)
                    {
                        hold = true;
                        p.meter.deferred += 1;
                        continue;
                    }
                    if let Some(j) = h.install(s.center, r.patch, &r.vertices[..h.count * 16]) {
                        p.meter.copy += ((p.timer.now)() - copy) as u32;
                        p.meter.moved += (h.count * 128) as u32;
                        p.stats.bytes += (h.count * 128) as u64;
                        let cache = (p.timer.now)();
                        far(h.patch(j));
                        p.meter.flush += ((p.timer.now)() - cache) as u32;
                        applied += 1;
                        accepted += 1;
                    }
                }
                p.stats.patches += accepted;
                if accepted != 0 {
                    p.published(a.start);
                }
                if !hold {
                    slot.job = None;
                }
            } else if Some(a.key) == want {
                ready = Some(i);
            }
        }
        // No head-of-line blocking on a turn. Only choose a still-requested
        // noncritical ready alternative when the primary job is unavailable.
        if ready.is_none() && want.is_some_and(|k| p.priority(s, k, v).0 > 1) {
            ready = self.slots[..self.width]
                .iter()
                .enumerate()
                .filter_map(|(i, slot)| {
                    let a = slot.job?;
                    (slot.buffer.is_some() && !a.cancel && s.candidates().contains(&a.key))
                        .then_some(((p.priority(s, a.key, v), a.key), i))
                })
                .min()
                .map(|(_, i)| i);
        }
        p.meter.far_count = applied;
        let mut result = None;
        let mut deferred = false;
        if let Some(i) = ready {
            p.meter.ready = self.slots[..self.width]
                .iter()
                .filter(|t| t.buffer.is_some() && t.job.is_some())
                .count() as u32;
            let candidate = &self.slots[i];
            let a = candidate.job.unwrap();
            let Payload::Fused(f) = &candidate.buffer.as_ref().unwrap().data else {
                unreachable!()
            };
            let cost =
                130 + f.work.mesh.vertices.len() as u32 * if f.skylight { 21 } else { 49 } / 100;
            p.meter.estimate = cost;
            let urgent =
                p.priority(s, a.key, v).0 <= 1 || want.is_some_and(|k| p.priority(s, k, v).0 <= 1);
            let over = if p.budget.policy == 1 {
                applied >= 1
            } else {
                ((p.timer.now)() - now) as u32 + cost > limit
            };
            let preferred = p.budget.policy == 5 && p.priority(s, a.key, v).0 <= 2;
            if over && !urgent && !preferred && self.held < 2 {
                ready = None;
                deferred = true;
                self.held += 1;
                p.meter.deferred += 1;
            } else {
                p.meter.forced += over as u32;
                p.meter.bypass += urgent as u32;
                self.held = 0;
            }
        } else {
            self.held = 0;
        }
        if let Some(i) = ready {
            let slot = &mut self.slots[i];
            let a = slot.job.take().unwrap();
            let Payload::Fused(f) = &mut slot.buffer.as_mut().unwrap().data else {
                unreachable!()
            };
            let accepted = if self.no_transfer {
                let start = (p.timer.now)();
                let x = s.accept(a.key, s.revision, &f.work.tile, &f.work.mesh, f.top, e);
                p.meter.copy += ((p.timer.now)() - start) as u32;
                p.meter.moved += (f.work.mesh.vertices.len() * 8 + size_of::<Tile>()) as u32;
                x
            } else {
                s.accept_owned(
                    a.key,
                    a.revision,
                    &f.work.tile,
                    &mut f.work.mesh,
                    f.top,
                    e,
                    &mut self.spares,
                    p.timer.now,
                    f.skylight,
                    &mut p.meter.detail,
                )
                .map(|(index, copied, us)| {
                    p.meter.moved += copied as u32;
                    p.meter.copy += us;
                    p.meter.skips += (copied == 0) as u32;
                    index
                })
            };
            if let Some(index) = accepted {
                result = Some(index);
                p.stats.chunks += 1;
                p.meter.shaded += f.skylight as u32;
                p.stats.columns += 1;
                p.published(a.start);
            } else {
                p.meter.rejected += 1;
                p.stats.waste += 1;
            }
        }
        p.meter.apply += ((p.timer.now)() - now) as u32;
        if let Some(k) = want {
            if result.is_none() && !deferred {
                self.late += 1;
                let urgent = p.priority(s, k, v).0 <= 1;
                if urgent || p.blocked || self.late >= 3 {
                    let tile = cache
                        .filter(|(origin, _)| *origin == k.map(|v| v * 16))
                        .map(|(_, tile)| tile);
                    result = p.inline(s, k, e, tile, true);
                }
            }
        }
        if let Some(i) = result {
            self.late = 0;
            p.last_chunk = s.slots[i].key;
            let mesh = &s.slots[i].mesh.vertices;
            let bytes = mesh.len() * 8;
            p.stats.bytes += bytes as u64;
            p.stats.peak_vertices = p.stats.peak_vertices.max(bytes);
            let u = (p.timer.now)();
            near(mesh);
            p.meter.flush += ((p.timer.now)() - u) as u32;
        }
        h.async_guard = !p.blocked;
        let old = h.updates;
        let u = (p.timer.now)();
        h.sync(s, &mut far);
        p.meter.seam = ((p.timer.now)() - u) as u32;
        p.stats.cpu_far += h.updates - old;
        p.stats.fallback += h.updates - old;
        p.stats.peak_bytes = p
            .stats
            .peak_bytes
            .max(s.bytes() + h.bytes() + p.buffer_bytes() + self.memory());
    }
}
impl<B: Backend<Box<Packet>>> Pipeline<B> {
    pub fn parallel(&mut self, width: usize, no_transfer: bool) {
        assert!(matches!(width, 1 | 2 | 3 | 4 | 8) && self.pending() == 0);
        self.optimized = true;
        if self.mode != Mode::Full || self.backend.is_none() {
            return;
        }
        let mut slots = Vec::with_capacity(width + FAR_SLOTS);
        for _ in 0..width {
            let mut f = Fused::new();
            f.edits.0.reserve_exact(EDIT_LIMIT);
            slots.push(Slot::new(Payload::Fused(Box::new(f))));
        }
        for _ in 0..FAR_SLOTS {
            slots.push(Slot::new(Payload::Far(
                (0..self.batch).map(|_| Far::default()).collect(),
                0,
                8,
            )));
        }
        let mut spares = Vec::with_capacity(4);
        if !no_transfer {
            for _ in 0..4 {
                let mut m = Mesh::default();
                m.vertices.reserve_exact(QUADS * 4);
                spares.push(m);
            }
        }
        let bytes = width
            * (size_of::<Fused>()
                + 5832
                + QUADS * 32
                + size_of::<farcraft::edit::Change>() * EDIT_LIMIT)
            + FAR_SLOTS * self.batch * size_of::<Far>()
            + slots.len() * (size_of::<Slot>() + size_of::<Packet>());
        assert!(bytes < 1024 * 1024);
        self.window = Some(Box::new(Window {
            slots,
            width,
            spares,
            missing: Vec::with_capacity(160),
            forecast: [0; 2],
            late: 0,
            bytes,
            no_transfer,
            held: 0,
        }));
    }
    /// Call after finishing the display list, while the GE still owns all resident vertices.
    pub fn ahead(&mut self, s: &Stream, h: &Horizon, e: &Edits, v: View) {
        if self.blocked {
            return;
        }
        let Some(mut w) = self.window.take() else {
            return;
        };
        let urgent = s
            .candidates()
            .iter()
            .any(|&k| self.priority(s, k, v).0 <= 2);
        let far_first = v.height >= 80. && !urgent && (v.speed >= 10. || w.late == 0);
        if far_first {
            w.submit_far(self, s, h, e, v);
        }
        w.submit_near(self, s, e, v, self.local);
        if !far_first {
            w.submit_far(self, s, h, e, v);
        }
        if w.outstanding() >= w.width && s.pending() > w.width {
            self.meter.blocked += 1;
        }
        self.window = Some(w);
    }
}
