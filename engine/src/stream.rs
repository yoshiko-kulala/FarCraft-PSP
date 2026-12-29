//! A bounded toroidal cache. Work is resumable at vertical section boundaries.
use crate::{
    edit::Edits,
    render::{Mesh, Work, LIMIT_QUADS},
    terrain::{Terrain, Tile},
};
use alloc::vec::Vec;
pub type Key = [i32; 2];
pub fn key(x: i32, z: i32) -> Key {
    [x.div_euclid(16), z.div_euclid(16)]
}

#[derive(Default)]
pub struct Slot {
    #[cfg(feature = "me-lab")]
    pub slab: u8,
    pub key: Option<Key>,
    pub mesh: Mesh,
    pub dirty_sections: u8,
    pub rim: [[(u8, u8); 16]; 4],
}
#[derive(Default)]
pub struct Stats {
    pub discarded: u32,
    pub generated: u32,
    pub replaced: u32,
    pub rejected: u32,
    pub peak: usize,
}
struct Job {
    key: Key,
    y: i32,
    top: i32,
}
pub struct Stream {
    #[cfg(feature = "me-lab")]
    pub occlude: bool,
    pub terrain: Terrain,
    pub radius: i32,
    pub center: Key,
    pub slots: Vec<Slot>,
    pub stats: Stats,
    pub last_slot: usize,
    queue: Vec<Key>,
    light: crate::light::Field,
    work: Work,
    job: Option<Job>,
    limit: usize,
    direction: [i32; 2],
    #[cfg(feature = "me-lab")]
    pub revision: u64,
    // Aliasing only causes a conservative retry, never a false hit.
    #[cfg(feature = "me-lab")]
    stamps: Vec<u64>,
}
impl Stream {
    pub fn new(t: Terrain, radius: i32, limit: usize) -> Self {
        assert!((1..=8).contains(&radius));
        let len = (radius * 2 + 1).pow(2) as usize;
        Self {
            #[cfg(feature = "me-lab")]
            occlude: false,
            terrain: t,
            radius,
            center: [0; 2],
            slots: (0..len).map(|_| Slot::default()).collect(),
            stats: Stats::default(),
            last_slot: 0,
            queue: Vec::with_capacity(len),
            light: Default::default(),
            work: Work::default(),
            job: None,
            limit,
            direction: [99, 99],
            #[cfg(feature = "me-lab")]
            revision: 0,
            #[cfg(feature = "me-lab")]
            stamps: alloc::vec![0;1024],
        }
    }
    pub(crate) fn index(&self, [x, z]: Key) -> usize {
        let side = self.radius * 2 + 1;
        (x.rem_euclid(side) + z.rem_euclid(side) * side) as usize
    }
    pub fn has(&self, k: Key) -> bool {
        self.slots[self.index(k)].key == Some(k)
    }
    pub fn pending(&self) -> usize {
        self.queue.len() + self.job.is_some() as usize
    }
    pub fn bytes(&self) -> usize {
        self.slots.iter().map(|s| s.mesh.bytes()).sum::<usize>() + self.work.mesh.bytes()
    }
    pub fn dirty(&mut self, key: Key) {
        self.dirty_sections(key, 0b111111);
    }
    pub fn dirty_sections(&mut self, key: Key, mask: u8) {
        #[cfg(feature = "me-lab")]
        {
            self.revision += 1;
            self.stamps[Self::stamp_index(key)] = self.revision;
        }
        if self.job.as_ref().is_some_and(|j| j.key == key) {
            self.job = None;
        }
        let i = self.index(key);
        if self.has(key) {
            self.slots[i].dirty_sections |= mask;
        }
        self.direction = [99, 99];
    }
    /// Forward and velocity are unit vectors. Velocity gets twice the look-ahead.
    pub fn focus(&mut self, center: Key, forward: [f32; 2], motion: [f32; 2]) {
        let direction =
            core::array::from_fn(|i| ((forward[i] + 2. * motion[i]).clamp(-3., 3.) * 4.) as i32);
        if center == self.center && direction == self.direction {
            return;
        }
        self.center = center;
        self.direction = direction;
        let r = self.radius;
        let inside = |[x, z]: Key| (x - center[0]).abs() <= r && (z - center[1]).abs() <= r;
        self.stats.discarded += self.queue.iter().filter(|&&k| !inside(k)).count() as u32;
        self.queue.clear();
        if self.job.as_ref().is_some_and(|j| !inside(j.key)) {
            self.job = None;
            self.stats.discarded += 1;
        }
        for z in -r..=r {
            for x in -r..=r {
                let k = [center[0] + x, center[1] + z];
                let i = self.index(k);
                let slot = &mut self.slots[i];
                if slot.key != Some(k) {
                    if slot.key.take().is_some() {
                        self.stats.replaced += 1;
                    }
                    slot.mesh.clear();
                    slot.dirty_sections = 0;
                }
                if (slot.key.is_none() || slot.dirty_sections != 0)
                    && !self.job.as_ref().is_some_and(|j| j.key == k)
                {
                    self.queue.push(k);
                }
            }
        }
        let index = |[x, z]: Key| {
            let n = r * 2 + 1;
            (x.rem_euclid(n) + z.rem_euclid(n) * n) as usize
        };
        self.queue.sort_unstable_by_key(|&k| {
            let (x, z) = (k[0] - center[0], k[1] - center[1]);
            let penalty = if self.slots[index(k)].dirty_sections != 0 {
                20000
            } else {
                0
            };
            penalty + direction[0] * x + direction[1] * z - 16 * (x * x + z * z)
        });
    }
    /// One column survey or one 16³ section. The caller owns the per-frame time limit.
    pub fn step(&mut self) -> Option<usize> {
        self.step_with(&Edits::default())
    }
    pub fn step_with(&mut self, edits: &Edits) -> Option<usize> {
        self.step_cached(edits, None)
    }
    pub fn step_cached(&mut self, edits: &Edits, cache: Option<(Key, &Tile)>) -> Option<usize> {
        self.prepare(edits, cache);
        self.publish(edits)
    }
    pub fn surveying(&self) -> bool {
        self.job.is_none() && !self.queue.is_empty()
    }
    pub fn ready(&self) -> bool {
        self.job.as_ref().is_some_and(|j| j.y > j.top)
    }
    /// Writes only the work buffer. Resident slots may still be in use by the GE.
    pub fn prepare(&mut self, edits: &Edits, cache: Option<(Key, &Tile)>) {
        if self.ready() {
            return;
        }
        let Some(mut job) = self.job.take() else {
            let Some(k) = self.queue.pop() else {
                return;
            };
            if let Some((_, columns)) =
                cache.filter(|(origin, _)| *origin == [k[0] * 16, k[1] * 16])
            {
                self.work.tile.clone_from(columns);
            } else {
                self.work.tile.generate(self.terrain, k[0] * 16, k[1] * 16);
            }
            self.work.mesh.clear();
            self.job = Some(Job {
                key: k,
                y: 0,
                top: self
                    .work
                    .tile
                    .max_height()
                    .max(edits.region(k).last().map_or(0, |v| v.cell[1])),
            });
            return;
        };
        let slot = &self.slots[self.index(job.key)];
        let reuse = slot.key == Some(job.key) && slot.dirty_sections & (1 << (job.y / 16)) == 0;
        let ok = if reuse {
            self.work.mesh.copy_section(&slot.mesh, job.y, LIMIT_QUADS)
        } else {
            self.work.tile.fill(&mut self.work.section, job.y);
            edits.overlay(&mut self.work.section, job.key, job.y);
            let start = self.work.mesh.vertices.len();
            let ok = self
                .work
                .mesh
                .append(&self.work.section, job.y, LIMIT_QUADS);
            if self.terrain.islands && ok {
                self.light.shade(
                    self.terrain,
                    edits,
                    job.key,
                    job.y,
                    &self.work.tile,
                    &mut self.work.mesh.vertices[start..],
                );
            }
            ok
        };
        if !ok {
            self.stats.rejected += 1;
            return;
        }
        job.y += 16;
        self.job = Some(job);
    }
    /// Call only after the previous draw has finished using resident meshes.
    pub fn publish(&mut self, edits: &Edits) -> Option<usize> {
        self.publish_with(edits, None)
    }
    fn publish_with(&mut self, edits: &Edits, provided: Option<&Tile>) -> Option<usize> {
        let tile = provided.unwrap_or(&self.work.tile);
        if !self.ready() {
            return None;
        }
        let job = self.job.take()?;
        let i = self.index(job.key);
        if self.bytes() > self.limit {
            // Reclaim oversized capacities before rejecting the candidate.
            for s in &mut self.slots {
                if s.key.is_none() {
                    s.mesh = Mesh::default();
                }
            }
            if self.bytes() - self.slots[i].mesh.bytes() > self.limit {
                self.work.mesh = Mesh::default();
                self.stats.rejected += 1;
                return None;
            }
            self.slots[i].mesh = Mesh::default();
        }
        let slot = &mut self.slots[i];
        core::mem::swap(&mut self.work.mesh, &mut slot.mesh);
        // Preserve surface samples for stitching. No terrain evaluation in the seam loop.
        for i in 0..16 {
            for (side, (x, z)) in [(0, i), (15, i), (i, 0), (i, 15)].into_iter().enumerate() {
                let col = tile.col(x, z);
                slot.rim[side][i as usize] = (
                    (col.surface() + 1) as u8,
                    if (col.ground as i32) < crate::terrain::SEA {
                        5
                    } else {
                        col.top
                    },
                );
            }
        }
        // Only resample rim columns touched by an override.
        let mut sampled = [0u16; 16];
        for change in edits.region(job.key) {
            let [a, _, b] = change.cell;
            let (x, z) = (a - job.key[0] * 16, b - job.key[1] * 16);
            if x != 0 && x != 15 && z != 0 && z != 15 {
                continue;
            }
            if sampled[z as usize] & (1 << x) != 0 {
                continue;
            }
            sampled[z as usize] |= 1 << x;
            let col = tile.col(x, z);
            for y in (0..=job.top).rev() {
                let m = edits.get([a, y, b]).unwrap_or_else(|| col.block(y));
                if m != 0 {
                    let sample = ((y + 1) as u8, m);
                    if x == 0 || x == 15 {
                        slot.rim[(x / 15) as usize][z as usize] = sample;
                    }
                    if z == 0 || z == 15 {
                        slot.rim[2 + (z / 15) as usize][x as usize] = sample;
                    }
                    break;
                }
            }
        }
        #[cfg(feature = "me-lab")]
        if self.occlude {
            slot.slab = crate::cover::slab(tile, edits, job.key);
        }
        slot.key = Some(job.key);
        slot.dirty_sections = 0;
        self.last_slot = i;
        self.stats.generated += 1;
        self.stats.peak = self.stats.peak.max(self.bytes());
        Some(i)
    }
}

#[cfg(feature = "me-lab")]
impl Stream {
    fn stamp_index([a, b]: Key) -> usize {
        (a.rem_euclid(32) + 32 * b.rem_euclid(32)) as usize
    }
    pub fn stamp(&self, k: Key) -> u64 {
        self.stamps[Self::stamp_index(k)]
    }
    /// Only the SC calls this after the previous finish fence. A moved mesh
    /// must leave a full-capacity allocation for the next worker invocation.
    pub fn accept_owned(
        &mut self,
        k: Key,
        stamp: u64,
        tile: &Tile,
        source: &mut Mesh,
        top: i32,
        edits: &Edits,
        spares: &mut Vec<Mesh>,
        now: fn() -> u64,
        lit: bool,
        timing: &mut [u32; 5],
    ) -> Option<(usize, usize, u32)> {
        if self.job.is_some() || stamp != self.stamp(k) || !self.queue.contains(&k) {
            return None;
        }
        let begin = now();
        let dst = &mut self.work.mesh;
        let capacity = source.vertices.capacity();
        if dst.vertices.capacity() < capacity
            && !spares.is_empty()
            && capacity == 8192
            && self.slots.iter().map(|v| v.mesh.bytes()).sum::<usize>() + 65536 <= self.limit
        {
            *dst = spares.pop().unwrap();
        }
        if dst.vertices.capacity() != capacity && dst.vertices.capacity() < source.vertices.len() {
            dst.vertices.clear();
            dst.vertices.reserve(source.vertices.len());
        }
        let moved = now();
        timing[0] = (moved - begin) as u32;
        let copied = if dst.vertices.capacity() == capacity {
            core::mem::swap(dst, source);
            0
        } else {
            dst.copy_all(source);
            source.vertices.len() * 8
        };
        let shade = now();
        let us = (shade - moved) as u32;
        timing[1] = us;
        if self.terrain.islands && !lit {
            let mut start = 0;
            for y in (0..=top).step_by(16) {
                let len = dst.section_length(y);
                self.light.shade(
                    self.terrain,
                    edits,
                    k,
                    y,
                    tile,
                    &mut dst.vertices[start..start + len],
                );
                start += len;
            }
        }
        let rim = now();
        timing[2] = (rim - shade) as u32;
        self.job = Some(Job {
            key: k,
            y: top + 1,
            top,
        });
        let i = self.publish_with(edits, Some(tile))?;
        let done = now();
        timing[3] = (done - rim) as u32;
        self.queue.retain(|p| *p != k);
        timing[4] = (now() - done) as u32;
        Some((i, copied, us))
    }
    pub fn candidates(&self) -> &[Key] {
        &self.queue
    }
    pub fn dirty_key(&self, k: Key) -> bool {
        self.slots[self.index(k)].dirty_sections != 0
    }
    pub fn select(&mut self, k: Key) -> bool {
        let Some(i) = self.queue.iter().position(|x| *x == k) else {
            return false;
        };
        let j = self.queue.len() - 1;
        self.queue.swap(i, j);
        true
    }
    /// The SC keeps light propagation and rim generation. One copy to persistent storage.
    pub fn accept(
        &mut self,
        k: Key,
        revision: u64,
        tile: &Tile,
        source: &Mesh,
        top: i32,
        edits: &Edits,
    ) -> Option<usize> {
        if self.job.is_some() || self.revision != revision || !self.queue.contains(&k) {
            return None;
        }
        self.work.tile.clone_from(tile);
        self.work.mesh.clear();
        for y in (0..=top).step_by(16) {
            let start = self.work.mesh.vertices.len();
            if !self.work.mesh.copy_section(source, y, LIMIT_QUADS) {
                return None;
            }
            if self.terrain.islands {
                self.light.shade(
                    self.terrain,
                    edits,
                    k,
                    y,
                    tile,
                    &mut self.work.mesh.vertices[start..],
                );
            }
        }
        self.job = Some(Job {
            key: k,
            y: top + 1,
            top,
        });
        let i = self.publish(edits)?;
        self.queue.retain(|p| *p != k);
        Some(i)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn settle(s: &mut Stream) {
        for _ in 0..s.slots.len() * 8 {
            if s.pending() == 0 {
                return;
            }
            s.step();
        }
        panic!("queue did not drain")
    }
    #[test]
    fn eviction_and_revisit() {
        let mut s = Stream::new(Terrain::classic(7), 2, 4 << 20);
        for point in [
            [0, 0],
            [1, 0],
            [0, 1],
            [0, 0],
            [6_000_000, -6_000_000],
            [0, 0],
        ] {
            s.focus(point, [0., -1.], [0., 0.]);
            settle(&mut s);
            assert!(s.slots.iter().all(|s| s.key.is_some()));
            assert!(s.has(point));
            assert!(s.bytes() <= 4 << 20);
            let mut w = Work::default();
            w.generate(s.terrain, point[0] * 16, point[1] * 16);
            assert_eq!(s.slots[s.index(point)].mesh.vertices, w.mesh.vertices);
        }
        assert_eq!(key(-1, -17), [-1, -2]);
        let generated = s.stats.generated;
        s.dirty([0, 0]);
        s.focus([0, 0], [0., -1.], [0., 0.]);
        settle(&mut s);
        assert_eq!(s.stats.generated, generated + 1);
    }
    #[test]
    fn cancellation_priority_and_limits() {
        let mut s = Stream::new(Terrain::classic(7), 1, 1 << 20);
        s.focus([0, 0], [1., 0.], [0., 1.]);
        assert_eq!(s.queue.last(), Some(&[0, 0]));
        assert_eq!(s.queue[7], [0, 1]);
        s.step();
        s.focus([8, 8], [0., 1.], [0., 0.]);
        assert_eq!(s.stats.discarded, 9);
        s.limit = 64;
        settle(&mut s);
        assert_eq!(s.stats.rejected, 9);
        assert_eq!(s.bytes(), 0);
    }
}

#[test]
fn edits_cross_seams_survive_eviction_and_restore_original_mesh() {
    let t = Terrain::classic(7);
    let mut s = Stream::new(t, 1, 8 << 20);
    let mut edits = Edits::default();
    let settle = |s: &mut Stream, e: &Edits, k| {
        s.focus(k, [0., -1.], [0.; 2]);
        while s.pending() > 0 {
            s.step_with(e);
        }
    };
    settle(&mut s, &edits, [0, 0]);
    let count = |s: &Stream| s.slots.iter().map(|v| v.mesh.quads()).sum::<usize>();
    let base = count(&s);
    for x in [-1, 0] {
        let cell = [x, 95, 8];
        assert!(edits.set(t, cell, 10));
        crate::edit::affected(cell, |k| s.dirty(k));
        settle(&mut s, &edits, [0, 0]);
    }
    assert_eq!(s.stats.generated, 9 + 4);
    assert_eq!(count(&s), base + 10);
    assert_eq!(s.slots[s.index([-1, 0])].rim[1][8], (96, 10));
    settle(&mut s, &edits, [20, 10]);
    settle(&mut s, &edits, [0, 0]);
    assert_eq!(count(&s), base + 10);
    for x in [-1, 0] {
        assert!(edits.set(t, [x, 95, 8], 0));
        crate::edit::affected([x, 95, 8], |k| s.dirty(k));
    }
    settle(&mut s, &edits, [0, 0]);
    assert_eq!(count(&s), base);
    assert!(edits.0.is_empty());
}

#[test]
fn prepare_never_recycles_resident_mesh_before_publish() {
    let e = Edits::default();
    let mut s = Stream::new(Terrain::classic(7), 1, 8 << 20);
    s.focus([0, 0], [0., -1.], [0.; 2]);
    while s.pending() > 0 {
        s.step();
    }
    let before = s.slots[0].mesh.vertices.clone();
    let ptr = s.slots[0].mesh.vertices.as_ptr();
    let mut edited = Edits::default();
    edited.set(s.terrain, [8, 95, 8], 10);
    s.dirty([0, 0]);
    s.focus([0, 0], [0., -1.], [0.; 2]);
    for _ in 0..10 {
        s.prepare(&edited, None);
        assert_eq!(s.slots[0].mesh.vertices.as_ptr(), ptr);
        assert_eq!(s.slots[0].mesh.vertices, before);
        assert_eq!(s.stats.generated, 9);
    }
    assert!(s.ready());
    assert_eq!(s.publish(&edited), Some(0));
    assert_eq!(s.slots[0].mesh.vertices.len(), before.len() + 24);
    s.dirty([0, 0]);
    s.focus([0, 0], [0., -1.], [0.; 2]);
    for _ in 0..10 {
        s.prepare(&e, None);
    }
    assert!(s.ready());
    s.dirty([0, 0]);
    assert!(!s.ready());
    assert_eq!(s.publish(&edited), None);
}

#[test]
fn edits_match_full_rebuild_across_three_axes() {
    use crate::edit::{affected, sections};
    let t = Terrain::classic(7);
    let mut e = Edits::default();
    let mut s = Stream::new(t, 1, 8 << 20);
    let settle = |s: &mut Stream, e: &Edits| {
        s.focus([0, 0], [0., -1.], [0.; 2]);
        while s.pending() != 0 {
            s.step_with(e);
        }
    };
    settle(&mut s, &e);
    for pass in 0..8 {
        for y in [1, 15, 16, 31, 32, 47, 48, 63, 64, 79, 80, 95] {
            if (y / 16) % 4 != pass % 4 {
                continue;
            }
            for (x, z) in [(-1, 0), (0, -1), (0, 0), (15, 15), (16, 15)] {
                let cell = [x, y, z];
                let old = t.block(x, y, z);
                let material = if pass >= 4 {
                    old
                } else if old == 0 {
                    10
                } else {
                    0
                };
                assert!(e.set(t, cell, material));
                affected(cell, |k| s.dirty_sections(k, sections(y)));
            }
        }
        settle(&mut s, &e);
        let mut reference = Stream::new(t, 1, 8 << 20);
        settle(&mut reference, &e);
        for (partial, full) in s.slots.iter().zip(reference.slots) {
            assert_eq!(partial.mesh.vertices, full.mesh.vertices);
            assert_eq!(partial.mesh.height, full.mesh.height);
            assert_eq!(partial.rim, full.rim);
            let ranges = |m: &Mesh| {
                let mut v = Vec::new();
                m.facing([8., 35., 7.], |p| v.extend_from_slice(p));
                v
            };
            assert_eq!(ranges(&partial.mesh), ranges(&full.mesh));
        }
    }
    assert!(e.0.is_empty());
}
