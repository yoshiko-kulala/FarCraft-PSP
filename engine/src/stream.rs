//! A bounded toroidal cache. Work is resumable at vertical section boundaries.
use crate::{
    render::{Mesh, Work, LIMIT_QUADS},
    terrain::Terrain,
};
use alloc::vec::Vec;
pub type Key = [i32; 2];
pub fn key(x: i32, z: i32) -> Key {
    [x.div_euclid(16), z.div_euclid(16)]
}

#[derive(Default)]
pub struct Slot {
    pub key: Option<Key>,
    pub mesh: Mesh,
    pub dirty: bool,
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
    pub terrain: Terrain,
    pub radius: i32,
    pub center: Key,
    pub slots: Vec<Slot>,
    pub stats: Stats,
    queue: Vec<Key>,
    work: Work,
    job: Option<Job>,
    limit: usize,
    direction: [i32; 2],
}
impl Stream {
    pub fn new(t: Terrain, radius: i32, limit: usize) -> Self {
        assert!((1..=8).contains(&radius));
        let len = (radius * 2 + 1).pow(2) as usize;
        Self {
            terrain: t,
            radius,
            center: [0; 2],
            slots: (0..len).map(|_| Slot::default()).collect(),
            stats: Stats::default(),
            queue: Vec::with_capacity(len),
            work: Work::default(),
            job: None,
            limit,
            direction: [99, 99],
        }
    }
    fn index(&self, [x, z]: Key) -> usize {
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
        if self.job.as_ref().is_some_and(|j| j.key == key) {
            self.job = None;
        }
        let i = self.index(key);
        if self.has(key) {
            self.slots[i].dirty = true;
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
                    slot.mesh.vertices.clear();
                    slot.dirty = false;
                }
                if (slot.key.is_none() || slot.dirty)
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
            let penalty = if self.slots[index(k)].dirty { 20000 } else { 0 };
            penalty + direction[0] * x + direction[1] * z - 16 * (x * x + z * z)
        });
    }
    /// One column survey or one 16³ section. The caller owns the per-frame time limit.
    pub fn step(&mut self) -> Option<usize> {
        let Some(mut job) = self.job.take() else {
            let k = self.queue.pop()?;
            self.work.tile.generate(self.terrain, k[0] * 16, k[1] * 16);
            self.work.mesh.vertices.clear();
            self.job = Some(Job {
                key: k,
                y: 0,
                top: self.work.tile.max_height(),
            });
            return None;
        };
        self.work.tile.fill(&mut self.work.section, job.y);
        if !self
            .work
            .mesh
            .append(&self.work.section, job.y, LIMIT_QUADS)
        {
            self.stats.rejected += 1;
            return None;
        }
        job.y += 16;
        if job.y <= job.top {
            self.job = Some(job);
            return None;
        }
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
                let col = self.work.tile.col(x, z);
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
        slot.key = Some(job.key);
        slot.dirty = false;
        self.stats.generated += 1;
        self.stats.peak = self.stats.peak.max(self.bytes());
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
        let mut s = Stream::new(Terrain(7), 2, 4 << 20);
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
        let mut s = Stream::new(Terrain(7), 1, 1 << 20);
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
