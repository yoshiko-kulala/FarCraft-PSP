//! A bounded toroidal cache. Work is resumable at vertical section boundaries.
use crate::{
    edit::Edits,
    render::{Layer, Mesh, Work, LIMIT_QUADS},
    terrain::{Terrain, Tile},
};
use alloc::{rc::Rc, vec::Vec};

#[cfg(feature = "fair-edits")]
const EDIT_CREDIT: u32 = 6;

// Bound the head start for idle slots and repeated edits. Keep the full
// waiting time while a replacement is queued, including cancelled jobs.
#[cfg(feature = "fair-edits")]
fn cap_edit_credit(last: u32, now: u32) -> u32 {
    now.wrapping_sub(now.wrapping_sub(last).min(EDIT_CREDIT))
}

/// Preparation time in microseconds. Issue one allowance at the start of
/// each frame, keeping at most one unused allowance from earlier frames.
/// A direction can finish late, so charge the actual duration even if it
/// exceeds the available time. No work is admitted while in debt.
#[derive(Default)]
pub struct MeshBudget {
    balance: i32,
}

impl MeshBudget {
    pub fn begin(&mut self, allowance: u32) -> u32 {
        let grant = allowance.min(14_000) as i32;
        self.balance = (self.balance + grant).min(2 * grant);
        self.balance.max(0) as u32
    }

    pub fn charge(&mut self, elapsed: u32) {
        self.balance = self
            .balance
            .saturating_sub(elapsed.min(i32::MAX as u32) as i32);
    }
}

#[test]
fn mesh_budget_limits_bursts_and_repays_late_steps() {
    let mut b = MeshBudget::default();
    for n in [6000, 12000, 12000] {
        assert_eq!(b.begin(6000), n);
    }
    b.charge(12_300);
    assert_eq!(b.begin(6000), 5700);
    b.charge(4000);
    assert_eq!(b.begin(6000), 7700);
    b.charge(9900);
    assert_eq!(b.begin(2000), 0);
    assert_eq!(b.begin(2000), 1800);
    b.charge(1000);
    assert_eq!(b.begin(2000), 2800);
}

pub type Key = [i32; 2];
pub const DETAIL_LIMIT: usize = 8 << 20;
// A 512 m shared horizon frees 505,400 vertex bytes. Keep headroom
// for the additional index table and metadata, including on 64-bit hosts.
pub const GRID_RESERVE: usize = 448 << 10;
pub fn key(x: i32, z: i32) -> Key {
    [x.div_euclid(16), z.div_euclid(16)]
}

#[derive(Default)]
pub struct Slot {
    pub key: Option<Key>,
    pub mesh: Mesh,
    upper: Option<Layer>,
    pub dirty_sections: u8,
    blocked: Blocked,
    #[cfg(feature = "fair-edits")]
    last_edit: u32,
    #[cfg(feature = "fair-edits")]
    unpaired: bool,
    // One-based number of successive centers still requesting this key.
    #[cfg(feature = "aged")]
    waiting: u8,
    pub rim: [[(u8, u8); 16]; 4],
}
impl Slot {
    pub fn upper(&self) -> Option<&Layer> {
        self.upper.as_ref()
    }
    // One reference in the table, one in the new slot. Additional users
    // see exactly the same immutable GE input, already written back.
    pub fn upload_upper(&self) -> Option<&Mesh> {
        self.upper
            .as_ref()
            .filter(|m| m.first_user())
            .map(Layer::template)
    }
    pub fn quads(&self) -> usize {
        self.mesh.quads() + self.upper().map_or(0, |u| u.template().quads())
    }
    fn private_bytes(&self) -> usize {
        self.mesh.bytes() + self.upper().map_or(0, Layer::exclusive_bytes)
    }
}
#[derive(Default, PartialEq, Eq)]
enum Blocked {
    #[default]
    No,
    Bytes,
    Faces,
}
#[derive(Default)]
pub struct Stats {
    pub discarded: u32,
    pub generated: u32,
    #[cfg(feature = "mesh-recall")]
    pub recalled: u32,
    pub packed: u32,
    pub planned: u32,
    pub replaced: u32,
    pub rejected: u32,
    pub peak: usize,
}
#[derive(Default, Copy, Clone, PartialEq, Eq)]
pub enum Path {
    #[default]
    Standard,
    Portals,
    Masked,
    Crest,
    Buried,
    Materials,
    PatchBits,
    Sliced,
}

impl Path {
    // Crest skips natural air above the canopy but preserves the binary
    // order, section ranges and per-vertex shading used by shared layers.
    fn reusable_sections(self) -> bool {
        matches!(self, Self::Standard | Self::Crest)
    }
}

#[derive(Default, Copy, Clone, PartialEq, Eq)]
pub enum Allocation {
    #[default]
    Grow,
    Pack,
    Plan,
    /// Plan dense sections and retry failed jobs only when their inputs change.
    Defer,
    /// Additionally intern repeated dense sections on a stable, single-list stream.
    Shared,
    /// Keep up to two shared face runs in sections with distinct materials.
    #[cfg(feature = "spans")]
    Spans,
    /// Start the same capacity projection at 5/16 of the vertex budget.
    #[cfg(feature = "spans")]
    EarlySpans,
    /// Compare up to five runs at the same 5/16 threshold.
    #[cfg(feature = "span-five")]
    FiveSpans,
}
impl Allocation {
    fn defers(self) -> bool {
        self == Self::Defer || self.shares()
    }
    #[cfg(feature = "spans")]
    pub fn run_limit(self) -> usize {
        match self {
            Self::Spans | Self::EarlySpans => 2,
            #[cfg(feature = "span-five")]
            Self::FiveSpans => 5,
            _ => 0,
        }
    }
    fn sharing_threshold(self, limit: usize) -> usize {
        #[cfg(feature = "spans")]
        if self.run_limit() != 0 && self != Self::Spans {
            return limit / 16 * 5;
        }
        limit / 2
    }
    fn shares(self) -> bool {
        #[cfg(feature = "spans")]
        if self.run_limit() != 0 {
            return true;
        }
        self == Self::Shared
    }
}
// A repeated machine edit can restore the exact input of the mesh that
// just left the resident slot. Keep only its provenance, never a pointer
// to GE memory. The vertices themselves already live in work.mesh.
#[cfg(feature = "mesh-recall")]
#[derive(Default)]
struct Snapshot {
    source: Option<(Terrain, Key, i32)>,
    changes: Vec<crate::edit::Change>,
}

#[cfg(feature = "mesh-recall")]
#[derive(Default)]
struct History {
    resident: Snapshot,
    spare: Snapshot,
    hit: bool,
}

#[cfg(feature = "mesh-recall")]
impl History {
    fn clear(&mut self) {
        self.resident.source = None;
        self.spare.source = None;
        self.hit = false;
    }

    fn available(&self, terrain: Terrain, k: Key, edits: &Edits) -> Option<i32> {
        let (world, key, top) = self.spare.source?;
        ((world, key) == (terrain, k) && self.spare.changes == edits.0).then_some(top)
    }

    fn begin(&mut self, terrain: Terrain, k: Key, edits: &Edits) -> Option<i32> {
        // Even a cancelled job may overwrite the spare before publication.
        let ready = self.available(terrain, k, edits);
        self.spare.source = None;
        self.hit = ready.is_some();
        ready
    }

    fn replace(&mut self, terrain: Terrain, k: Key, top: i32, edits: &Edits) {
        core::mem::swap(&mut self.resident, &mut self.spare);
        self.resident.source = None;
        self.resident.changes.clear();
        // Two lists of at most 1,024 edits. Larger islands and allocation
        // failures simply take the ordinary section path on the next edit.
        if edits.0.len() <= 1024
            && self
                .resident
                .changes
                .try_reserve_exact(edits.0.len())
                .is_ok()
        {
            self.resident.changes.extend_from_slice(&edits.0);
            self.resident.source = Some((terrain, k, top));
        }
    }
}

// Only private, fence-retired buffers can enter this list. The survey must
// travel with the mesh because publication samples it for the four rims.
#[cfg(feature = "mesh-bank")]
#[derive(Default)]
struct Retired {
    history: History,
    mesh: Mesh,
    tile: Tile,
}

// Keep one copy of the inputs for a complete load or reload. No mesh
// pointer is retained. Nonzero entries identify untouched original slots
// and encode their original upper bound, plus one.
#[cfg(feature = "mesh-start")]
struct Opening {
    terrain: Terrain,
    edits: Edits,
    tops: [u8; 13 * 13],
}

struct Job {
    part: usize,
    start: usize,
    key: Key,
    y: i32,
    top: i32,
}
pub struct Stream {
    pub path: Path,
    pub allocation: Allocation,
    faces: Vec<crate::meshing::Face>,
    templates: Vec<Rc<Mesh>>,
    share_dense: bool,
    pub occlusion: Option<alloc::boxed::Box<crate::occlusion::Field>>,
    masks: crate::planes::Planes,
    pub terrain: Terrain,
    pub radius: i32,
    pub center: Key,
    pub slots: Vec<Slot>,
    pub stats: Stats,
    // Reversing across a boundary can evict slots without generating
    // any new meshes or changing the center seen at the next draw.
    pub(crate) focus_epoch: u32,
    // Consecutive replacements that changed neither coverage nor any
    // border sample. A cold publication or scroll ends the run.
    #[cfg(feature = "static-rim")]
    pub(crate) unchanged_rims: u8,
    pub detail_limited: bool,
    pub last_slot: usize,
    queue: Vec<Key>,
    light: crate::light::Field,
    work: Work,
    #[cfg(feature = "mesh-recall")]
    history: History,
    #[cfg(feature = "mesh-bank")]
    retired: Vec<Retired>,
    #[cfg(feature = "mesh-start")]
    opening: Option<Opening>,
    preview: bool,
    job: Option<Job>,
    limit: usize,
    grid_reserve: bool,
    direction: [i32; 2],
}
impl Stream {
    pub fn new(t: Terrain, radius: i32, limit: usize) -> Self {
        assert!((1..=8).contains(&radius));
        let len = (radius * 2 + 1).pow(2) as usize;
        Self {
            terrain: t,
            path: Path::Standard,
            allocation: Allocation::Grow,
            faces: Vec::new(),
            templates: Vec::new(),
            share_dense: false,
            occlusion: None,
            masks: Default::default(),
            radius,
            center: [0; 2],
            slots: (0..len).map(|_| Slot::default()).collect(),
            stats: Stats::default(),
            focus_epoch: 0,
            #[cfg(feature = "static-rim")]
            unchanged_rims: 0,
            detail_limited: false,
            last_slot: 0,
            queue: Vec::with_capacity(len),
            light: Default::default(),
            work: Work::default(),
            #[cfg(feature = "mesh-recall")]
            history: History::default(),
            #[cfg(feature = "mesh-bank")]
            retired: Vec::new(),
            #[cfg(feature = "mesh-start")]
            opening: None,
            preview: false,
            job: None,
            limit,
            grid_reserve: false,
            direction: [99, 99],
        }
    }
    pub(crate) fn index(&self, [x, z]: Key) -> usize {
        let side = self.radius * 2 + 1;
        (x.rem_euclid(side) + z.rem_euclid(side) * side) as usize
    }
    pub fn has(&self, k: Key) -> bool {
        self.slots[self.index(k)].key == Some(k)
    }
    /// Use idle preparation time for the first cell on the next leading edge.
    /// A candidate outside the resident square can never be published.
    pub fn predict(&mut self, pos: [f32; 3], velocity: [f32; 3], e: &Edits) {
        if self.pending() != 0 || self.job.is_some() {
            return;
        }
        let mut time = 0.8;
        let mut k = None;
        for (d, i) in [(0, 0), (2, 1)] {
            let speed = velocity[d];
            if speed.abs() < 1. {
                continue;
            }
            let t = if speed < 0. {
                -pos[d] / speed
            } else {
                (16. - pos[d]) / speed
            };
            if t >= 0. && t < time {
                time = t;
                let mut edge = self.center;
                edge[i] += if speed < 0. {
                    -self.radius - 1
                } else {
                    self.radius + 1
                };
                k = Some(edge);
            }
        }
        if let Some(k) = k {
            self.queue.push(k);
            self.prepare(e, None);
            self.preview = true;
        }
    }
    pub fn preparing(&self) -> bool {
        self.pending() != 0 || self.preview && !self.ready()
    }
    pub fn pending(&self) -> usize {
        self.queue.len() + (self.job.is_some() && !self.preview) as usize
    }
    pub fn shared_bytes(&self) -> usize {
        self.templates.iter().map(|m| m.bytes()).sum()
    }
    pub fn local_upper_bytes(&self) -> usize {
        #[cfg(feature = "spans")]
        if !self.templates.is_empty() {
            return self
                .slots
                .iter()
                .filter_map(Slot::upper)
                .map(Layer::private_bytes)
                .sum();
        }
        0
    }
    /// Heap space for edit histories and parked survey records at query
    /// time. Vertex buffers are already charged to bytes() and stats.peak.
    #[cfg(feature = "mesh-recall")]
    pub fn history_bytes(&self) -> usize {
        let inputs = |h: &History| {
            (h.resident.changes.capacity() + h.spare.changes.capacity())
                * core::mem::size_of::<crate::edit::Change>()
        };
        #[cfg(feature = "mesh-bank")]
        let parked = self.retired.capacity() * core::mem::size_of::<Retired>()
            + self
                .retired
                .iter()
                .map(|r| inputs(&r.history))
                .sum::<usize>();
        #[cfg(not(feature = "mesh-bank"))]
        let parked = 0;
        inputs(&self.history) + parked
    }
    pub fn bytes(&self) -> usize {
        #[cfg(feature = "mesh-bank")]
        let parked: usize = self.retired.iter().map(|r| r.mesh.bytes()).sum();
        #[cfg(not(feature = "mesh-bank"))]
        let parked = 0;
        self.slots
            .iter()
            .map(|s| s.mesh.bytes() + s.upper().map_or(0, Layer::private_bytes))
            .sum::<usize>()
            + self.work.mesh.bytes()
            + parked
            + self.shared_bytes()
    }
    fn collect_templates(&mut self) {
        self.templates.retain(|m| Rc::strong_count(m) > 1);
    }
    fn share_tail(&mut self, i: usize) -> Option<Layer> {
        // Split only under pressure, when a matching section or sufficient
        // identical runs exist in another slot or a live template.
        if !self.allocation.shares()
            || self.stats.peak < self.allocation.sharing_threshold(self.limit)
            || !self.path.reusable_sections()
        {
            return None;
        }
        if !self.share_dense {
            // Estimate full occupancy once there are enough samples.
            // Once activated, keep the same policy across eviction/re-entry.
            let n = self.slots.len() as u64;
            let capacity = self.limit + if self.grid_reserve { GRID_RESERVE } else { 0 };
            if !self.detail_limited
                && self.stats.peak as u64 * n
                    <= capacity as u64 * n.min(self.stats.generated as u64)
            {
                return None;
            }
            self.share_dense = true;
        }
        let m = &mut self.work.mesh;
        if let Some(hit) = self.templates.iter().find(|other| m.same_tail(other)) {
            return m.split_tail(Some(hit)).map(Layer::exact);
        }
        #[cfg(feature = "spans")]
        if self.allocation.run_limit() != 0 {
            for base in &self.templates {
                if let Some(layer) = Layer::split(m, base, self.allocation.run_limit()) {
                    return Some(layer);
                }
            }
        }
        if self.templates.len() == 8
            || !self
                .slots
                .iter()
                .enumerate()
                .filter(|(j, s)| *j != i && s.key.is_some() && s.upper.is_none())
                .take(4)
                .any(|(_, s)| {
                    #[cfg(feature = "spans")]
                    if self.allocation.run_limit() != 0 {
                        return Layer::compatible(m, &s.mesh, self.allocation.run_limit());
                    }
                    m.same_tail(&s.mesh)
                })
        {
            return None;
        }
        self.templates.try_reserve(1).ok()?;
        let part = m.split_tail(None)?;
        self.templates.push(part.clone());
        Some(Layer::exact(part))
    }
    /// A failed edit stays marked dirty for a later rebuild, but must
    /// not keep the synchronous editing path active every frame.
    pub fn pending_edits(&self) -> bool {
        self.slots
            .iter()
            .any(|s| s.dirty_sections != 0 && s.blocked == Blocked::No)
    }
    pub fn dirty(&mut self, key: Key) {
        self.dirty_sections(key, 0b111111);
    }
    pub fn dirty_sections(&mut self, key: Key, mask: u8) {
        if self.job.as_ref().is_some_and(|j| j.key == key) {
            self.preview = false;
            self.job = None;
        }
        let i = self.index(key);
        // A missing slot has no key. An edit to an off-screen chunk can
        // share its index, so check coverage before allowing another try.
        if self.detail_limited
            && (0..2).all(|a| key[a].abs_diff(self.center[a]) <= self.radius as u32)
        {
            self.slots[i].blocked = Blocked::No;
        }
        if self.has(key) {
            // Repeated edits cancel stale work but retain their place in line.
            #[cfg(feature = "fair-edits")]
            if mask != 0 {
                let s = &mut self.slots[i];
                if s.dirty_sections == 0 {
                    // Idle slots can bring only a short credit to the queue.
                    s.last_edit = cap_edit_credit(s.last_edit, self.stats.generated);
                }
                s.unpaired = !s.unpaired;
            }
            self.slots[i].dirty_sections |= mask;
            if let Some(field) = &mut self.occlusion {
                field.open_slot(i);
            }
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
        self.preview = false;
        #[cfg(feature = "aged")]
        let previous = self.center;
        #[cfg(feature = "aged")]
        let mut overdue = false;
        let moved = self.center != center;
        if moved {
            #[cfg(feature = "static-rim")]
            {
                self.unchanged_rims = 0;
            }
            #[cfg(feature = "mesh-recall")]
            self.history.clear();
            #[cfg(feature = "mesh-bank")]
            self.retired.clear();
            #[cfg(feature = "mesh-start")]
            {
                self.opening = None;
            }
            self.focus_epoch = self.focus_epoch.wrapping_add(1);
        }
        self.center = center;
        self.direction = direction;
        let r = self.radius;
        let inside = |[x, z]: Key| (x - center[0]).abs() <= r && (z - center[1]).abs() <= r;
        self.stats.discarded += self.queue.iter().filter(|&&k| !inside(k)).count() as u32;
        self.queue.clear();
        if self.job.as_ref().is_some_and(|j| !inside(j.key)) {
            self.preview = false;
            self.job = None;
            self.stats.discarded += 1;
        }
        for z in -r..=r {
            for x in -r..=r {
                let k = [center[0] + x, center[1] + z];
                let i = self.index(k);
                let slot = &mut self.slots[i];
                // On a shift, aliases change and outgoing meshes become
                // reclaimable. A new viewing direction alone does neither.
                if moved {
                    slot.blocked = Blocked::No;
                }
                if slot.key != Some(k) {
                    if slot.key.take().is_some() {
                        if let Some(field) = &mut self.occlusion {
                            field.invalidate();
                        }
                        self.stats.replaced += 1;
                    }
                    slot.upper = None;
                    slot.mesh.clear();
                    slot.dirty_sections = 0;
                    #[cfg(feature = "fair-edits")]
                    {
                        slot.last_edit = 0;
                        slot.unpaired = false;
                    }
                    #[cfg(feature = "aged")]
                    {
                        // An overlapping world coordinate keeps its slot. A
                        // toroidal alias on the entering edge starts fresh.
                        let retained = k[0].abs_diff(previous[0]) <= r as u32
                            && k[1].abs_diff(previous[1]) <= r as u32;
                        slot.waiting = if moved && retained {
                            slot.waiting.saturating_add(1)
                        } else if moved {
                            1
                        } else {
                            slot.waiting.max(1)
                        };
                        overdue |= slot.waiting > 1;
                    }
                }
                if (slot.key.is_none() || slot.dirty_sections != 0)
                    && slot.blocked == Blocked::No
                    && !self.job.as_ref().is_some_and(|j| j.key == k)
                {
                    self.queue.push(k);
                }
            }
        }
        if moved {
            self.collect_templates();
        }
        let index = |[x, z]: Key| {
            let n = r * 2 + 1;
            (x.rem_euclid(n) + z.rem_euclid(n) * n) as usize
        };
        // The wider guard keeps two leading rings for aging. In Balanced
        // this gives two more chunk crossings to prepare the central 5x5.
        #[cfg(feature = "aged")]
        let guard = if cfg!(feature = "aged-ring") {
            (r - 2).max(2)
        } else {
            2
        };
        self.queue.sort_unstable_by_key(|&k| {
            let (x, z) = (k[0] - center[0], k[1] - center[1]);
            let slot = &self.slots[index(k)];
            let score = direction[0] * x + direction[1] * z - 16 * (x * x + z * z);
            #[cfg(feature = "fair-edits")]
            let score = if slot.dirty_sections != 0 {
                // Many machines alternate two states. After two notifications
                // the resident may already look right. This is only a bounded
                // scheduling hint, never permission to skip a rebuild.
                let age = self.stats.generated.wrapping_sub(slot.last_edit);
                // The alternation hint is for recent, recurring work. At
                // equal full credit keep positional priority, even if a
                // second edit cancelled a staged mesh before its first swap.
                let promote = slot.unpaired || age >= EDIT_CREDIT;
                let credit = age.min(65535) as i32 + 3 * i32::from(promote);
                score + credit * 4096
            } else {
                score
            };
            #[cfg(feature = "aged")]
            if overdue {
                // The directional score spans <4096 even at radius 8.
                // Prioritize edits, then nearby cells, then older requests.
                let tier = if slot.dirty_sections != 0 {
                    257
                } else if x.abs().max(z.abs()) <= guard {
                    256
                } else {
                    i32::from(slot.waiting)
                };
                return tier * 4096 + score;
            }
            score + if slot.dirty_sections != 0 { 20000 } else { 0 }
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
    /// Keep only complete, natural chunks in the overlap of two islands.
    /// Call after the GE fence, before the next full preload. The caller
    /// must have drained all edits for the old view into this stream.
    pub fn retain_natural(
        &mut self,
        terrain: Terrain,
        center: Key,
        previous: &Edits,
        incoming: &Edits,
    ) -> Option<usize> {
        let r = self.radius;
        if !(1..=8).contains(&r)
            || self.terrain != terrain
            || !self.path.reusable_sections()
            || self.occlusion.is_some()
            || self.job.is_some()
            || !self.queue.is_empty()
            || !self.templates.is_empty()
            || self.grid_reserve
            || self.stats.rejected != 0
            || self
                .slots
                .iter()
                .any(|s| s.key.is_none() || s.dirty_sections != 0)
            || (0..2).any(|axis| center[axis].abs_diff(self.center[axis]) > (2 * r) as u32)
        {
            return None;
        }

        // The largest view is 17x17 with one extra chunk around it.
        // AO, light propagation and exposed faces can cross any of the
        // eight borders, including edits outside the incoming square.
        let mut rebuild = [false; 17 * 17];
        let origin = [center[0] - r, center[1] - r];
        let side = r * 2 + 1;
        for x in -1..=side {
            for z in -1..=side {
                let k = [origin[0] + x, origin[1] + z];
                if previous.region(k).is_empty() && incoming.region(k).is_empty() {
                    continue;
                }
                for a in (x - 1).max(0)..=(x + 1).min(side - 1) {
                    for b in (z - 1).max(0)..=(z + 1).min(side - 1) {
                        rebuild[(a + side * b) as usize] = true;
                    }
                }
            }
        }
        let mut kept = 0;
        for slot in &mut self.slots {
            let [x, z] = slot.key.unwrap();
            let (u, v) = (x - origin[0], z - origin[1]);
            if (0..side).contains(&u) && (0..side).contains(&v) && !rebuild[(u + side * v) as usize]
            {
                kept += 1;
            } else {
                *slot = Slot::default();
            }
        }
        self.work.mesh = Mesh::default();
        #[cfg(feature = "mesh-recall")]
        self.history.clear();
        #[cfg(feature = "mesh-bank")]
        self.retired.clear();
        #[cfg(feature = "mesh-start")]
        {
            self.opening = None;
        }
        #[cfg(feature = "static-rim")]
        {
            self.unchanged_rims = 0;
        }
        self.stats = Stats::default();
        self.share_dense = false;
        self.direction = [99, 99];
        self.focus(center, [0., -1.], [0.; 2]);
        Some(kept)
    }

    /// Cold 13x13 load only. The old horizon must already have been
    /// released. If the reserve is used the caller must build a shared
    /// 512 m horizon for the entire lifetime of this stream.
    pub fn preload_balanced(&mut self, edits: &Edits, upload: impl FnMut(&Self, usize)) {
        assert!(
            self.radius == 6
                && self.limit == DETAIL_LIMIT
                && self.stats.generated == 0
                && !self.preview
                && self.slots.iter().all(|s| s.key.is_none())
        );
        self.grid_reserve = true;
        self.preload_batch(edits, usize::MAX, upload);
        self.grid_reserve = self.stats.peak > self.limit;
    }
    pub fn uses_grid_reserve(&self) -> bool {
        self.grid_reserve
    }
    /// Prepare up to count whole chunks on a newly focused, non-predictive
    /// stream. The caller may process new snapshots between batches and
    /// must mark changes since the first snapshot dirty before drawing.
    pub fn preload_batch(
        &mut self,
        edits: &Edits,
        count: usize,
        mut upload: impl FnMut(&Self, usize),
    ) -> usize {
        #[cfg(feature = "mesh-start")]
        if count == usize::MAX
            && self.stats.generated == 0
            && self.job.is_none()
            && self.pending() > 0
            && !self.preview
            && self.path == Path::Standard
            && self.occlusion.is_none()
            && self.slots.len() == 13 * 13
            && edits.0.len() <= 1024
        {
            let mut initial = Edits::default();
            if initial.0.try_reserve_exact(edits.0.len()).is_ok() {
                initial.0.extend_from_slice(&edits.0);
                self.opening = Some(Opening {
                    terrain: self.terrain,
                    edits: initial,
                    tops: [0; 13 * 13],
                });
            }
        }
        let until = self.pending().saturating_sub(count);
        while !self.preview && self.pending() > until {
            if let Some(i) = self.step_with(edits) {
                upload(self, i);
            }
        }
        #[cfg(feature = "mesh-start")]
        if self.share_dense || self.detail_limited || self.stats.rejected != 0 {
            self.opening = None;
        }
        self.pending()
    }
    pub fn surveying(&self) -> bool {
        self.job.is_none() && !self.queue.is_empty()
    }
    pub fn ready(&self) -> bool {
        self.job.as_ref().is_some_and(|j| j.y > j.top)
    }
    /// Estimate one more edited section from the stage that just ran.
    /// A clean section only copies resident geometry, so it can still finish
    /// under the normal edit budget. Call once a stage has made progress.
    pub fn defer_next_edit(&self, since_update: u32, last_step: u32) -> bool {
        if since_update.saturating_add(last_step) <= 14_000 {
            return false;
        }
        let Some(job) = self.job.as_ref().filter(|j| j.y <= j.top) else {
            return false;
        };
        let slot = &self.slots[self.index(job.key)];
        slot.key == Some(job.key) && slot.dirty_sections & (1 << (job.y / 16)) != 0
    }

    #[cfg(feature = "mesh-recall")]
    fn recall_eligible(&self, k: Key) -> bool {
        let slot = &self.slots[self.index(k)];
        self.path == Path::Standard
            && (self.allocation == Allocation::Grow || self.allocation.shares())
            && !self.share_dense
            && !self.detail_limited
            && self.occlusion.is_none()
            && slot.key == Some(k)
            && slot.dirty_sections != 0
            && slot.upper.is_none()
    }

    #[cfg(feature = "mesh-recall")]
    fn can_recall(&self, k: Key) -> bool {
        self.recall_eligible(k)
            && self
                .history
                .resident
                .source
                .is_none_or(|(world, key, _)| (world, key) == (self.terrain, k))
    }

    // The playable preview starts with ordinary, unsplit meshes. Withdraw
    // its extra buffers before the allocator can start sharing dense runs.
    #[cfg(feature = "mesh-bank")]
    fn can_park(&self, k: Key) -> bool {
        let allowed = self.allocation == Allocation::Grow;
        #[cfg(feature = "spans")]
        let allowed = allowed
            || (self.allocation == Allocation::Spans
                && self.stats.peak < self.allocation.sharing_threshold(self.limit));
        allowed && self.recall_eligible(k)
    }

    /// A second publication in the same frame may only use already
    /// completed geometry. Leave the queue, scratch and histories intact
    /// on a miss. The caller still checks its time and stage limits.
    #[cfg(feature = "mesh-bank")]
    pub fn next_is_retired(&self, edits: &Edits) -> bool {
        let Some(&k) = self.queue.last() else {
            return false;
        };
        if self.preview || self.job.is_some() || !self.can_park(k) {
            return false;
        }
        core::iter::once(&self.history)
            .chain(self.retired.iter().map(|r| &r.history))
            .find(|h| {
                h.resident
                    .source
                    .is_some_and(|(t, key, _)| (t, key) == (self.terrain, k))
            })
            .is_some_and(|h| h.available(self.terrain, k, edits).is_some())
    }

    // Keep the active work buffer plus two other chunks. On a fourth
    // key reuse ordinary scratch space rather than grow the pool.
    #[cfg(feature = "mesh-bank")]
    fn select_retired(&mut self, k: Key) {
        if !self.can_park(k) {
            self.retired.clear();
            return;
        }
        let matches = |h: &History| {
            h.resident
                .source
                .is_some_and(|(t, key, _)| (t, key) == (self.terrain, k))
        };
        if matches(&self.history) {
            return;
        }
        let index = if let Some(pos) = self.retired.iter().position(|r| matches(&r.history)) {
            pos
        } else {
            if self.history.resident.source.is_none() || self.retired.len() >= 2 {
                return;
            }
            if self.retired.try_reserve_exact(1).is_err() {
                return;
            }
            self.retired.push(Retired::default());
            self.retired.len() - 1
        };
        let old = &mut self.retired[index];
        core::mem::swap(&mut old.history, &mut self.history);
        core::mem::swap(&mut old.mesh, &mut self.work.mesh);
        core::mem::swap(&mut old.tile, &mut self.work.tile);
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
            #[cfg(feature = "mesh-recall")]
            {
                #[cfg(feature = "mesh-bank")]
                self.select_retired(k);
                if !self.can_recall(k) {
                    self.history.clear();
                } else if let Some(top) = self.history.begin(self.terrain, k, edits) {
                    self.job = Some(Job {
                        key: k,
                        part: 0,
                        start: 0,
                        y: crate::terrain::HEIGHT,
                        top,
                    });
                    return;
                }
            }
            if let Some((_, columns)) =
                cache.filter(|(origin, _)| *origin == [k[0] * 16, k[1] * 16])
            {
                self.work.tile.clone_from(columns);
            } else {
                self.work.tile.generate(self.terrain, k[0] * 16, k[1] * 16);
            }
            self.work.mesh.clear();
            let top = self
                .work
                .tile
                .max_height()
                .max(edits.region(k).last().map_or(0, |v| v.cell[1]));
            let mut y = 0;
            if cfg!(feature = "lamp-prefix") && self.path == Path::Standard {
                // Copy a short unchanged prefix into the private work buffer
                // during the survey. Keep dense and split meshes resumable.
                let old = &self.slots[self.index(k)];
                if old.key == Some(k) && old.upper.is_none() && old.mesh.quads() <= 4096 {
                    while y <= top && old.dirty_sections & (1 << (y / 16)) == 0 {
                        if !self.work.mesh.copy_section(&old.mesh, y, LIMIT_QUADS) {
                            break;
                        }
                        y += 16;
                    }
                }
            }
            self.job = Some(Job {
                key: k,
                part: 0,
                start: 0,
                y,
                top,
            });
            return;
        };
        let slot = &self.slots[self.index(job.key)];
        let reuse = slot.key == Some(job.key) && slot.dirty_sections & (1 << (job.y / 16)) == 0;
        let ok = if reuse {
            if let Some(upper) = slot
                .upper()
                .filter(|u| u.template().height as i32 == job.y + 16)
            {
                upper.append_to(&mut self.work.mesh, LIMIT_QUADS)
            } else {
                self.work.mesh.copy_section(&slot.mesh, job.y, LIMIT_QUADS)
            }
        } else if matches!(
            self.path,
            Path::Masked
                | Path::Crest
                | Path::Buried
                | Path::Materials
                | Path::PatchBits
                | Path::Sliced
        ) {
            let w = &mut self.work;
            let mut ok = true;
            if job.part == 0 {
                job.start = w.mesh.vertices.len();
                self.masks
                    .generate(&w.tile, &mut w.section, job.y, job.key, edits, self.path);
                job.part = 1;
                if self.path == Path::Sliced {
                    self.job = Some(job);
                    return;
                }
            }
            while job.part <= 6 {
                self.masks.emit(
                    &w.section,
                    job.part - 1,
                    self.path == Path::Materials,
                    |q| {
                        if w.mesh.quads() >= LIMIT_QUADS {
                            ok = false;
                        } else {
                            w.mesh.height = w.mesh.height.max((job.y + 16) as u8);
                            w.mesh.push(q, job.y, &w.section);
                        }
                    },
                );
                job.part += 1;
                if !ok {
                    break;
                }
                if job.part <= 6 && self.path == Path::Sliced {
                    self.job = Some(job);
                    return;
                }
            }
            if self.terrain.islands && ok {
                self.light.shade(
                    self.terrain,
                    edits,
                    job.key,
                    job.y,
                    &w.tile,
                    &mut w.mesh.vertices[job.start..],
                );
            }
            job.part = 0;
            ok
        } else {
            self.work.tile.fill(&mut self.work.section, job.y);
            edits.overlay(&mut self.work.section, job.key, job.y);
            if self.path == Path::Portals {
                self.work.mesh.open[job.y as usize / 16] =
                    crate::portals::openings(&self.work.section);
            }
            let start = self.work.mesh.vertices.len();
            // Only a dense final section knows the final allocation size.
            let plan = (self.allocation == Allocation::Plan || self.allocation.defers())
                && job.y + 16 > job.top
                && {
                    let changes = edits.region(job.key);
                    changes.len() >= 64 && changes[changes.len() - 64].cell[1] >= job.y
                };
            let ok = if plan
                && self.work.mesh.append_planned(
                    &self.work.section,
                    job.y,
                    LIMIT_QUADS,
                    &mut self.faces,
                ) {
                self.stats.planned += 1;
                true
            } else {
                self.work
                    .mesh
                    .append(&self.work.section, job.y, LIMIT_QUADS)
            };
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
            if self.allocation.defers() && !self.preview {
                let i = self.index(job.key);
                self.slots[i].blocked = Blocked::Faces;
                self.work.mesh = Mesh::default();
            }
            self.detail_limited |= !self.preview;
            self.preview = false;
            self.stats.rejected += 1;
            return;
        }
        job.y += 16;
        self.job = Some(job);
    }
    /// Call only after the previous draw has finished using resident meshes.
    pub fn publish(&mut self, edits: &Edits) -> Option<usize> {
        if self.preview || !self.ready() {
            return None;
        }
        let job = self.job.take()?;
        let i = self.index(job.key);
        // A single large section can nearly double a growing Vec. Only
        // pack oversized edited candidates, except during recovery: a
        // freshly cleared chunk can still hold the previous build's
        // allocation. Never relocate a resident mesh in the GE queue.
        let recovering = self.detail_limited && self.allocation.defers();
        let upper = self.share_tail(i);
        let v = &mut self.work.mesh.vertices;
        if self.allocation != Allocation::Grow
            && v.capacity() > v.len()
            && v.capacity() * size_of::<crate::render::Vertex>() * self.slots.len() > self.limit
            && (recovering || !edits.region(job.key).is_empty())
        {
            let mut exact = Vec::new();
            if exact.try_reserve_exact(v.len()).is_ok() {
                exact.extend_from_slice(v);
                *v = exact;
                self.stats.packed += 1;
            }
        }
        let released = recovering
            && self.slots[i].private_bytes()
                > self.work.mesh.bytes() + upper.as_ref().map_or(0, Layer::exclusive_bytes);
        let extra = upper.as_ref().map_or(0, Layer::private_bytes);
        #[cfg(feature = "mesh-bank")]
        if !self.retired.is_empty() && self.bytes() + extra > self.limit {
            self.retired.clear();
        }
        if self.bytes() + extra > self.limit {
            // Reclaim oversized capacities before rejecting the candidate.
            for s in &mut self.slots {
                if s.key.is_none() {
                    s.mesh = Mesh::default();
                }
            }
            // Preserve the original packing threshold and reclaim spare
            // capacities before borrowing from the far vertex allocation.
            let limit = self.limit + if self.grid_reserve { GRID_RESERVE } else { 0 };
            if self.bytes() + extra - self.slots[i].private_bytes() > limit {
                self.work.mesh = Mesh::default();
                drop(upper);
                self.collect_templates();
                if self.allocation.defers() {
                    self.slots[i].blocked = Blocked::Bytes;
                }
                self.detail_limited = true;
                self.stats.rejected += 1;
                return None;
            }
            self.slots[i].mesh = Mesh::default();
            #[cfg(feature = "mesh-start")]
            {
                self.opening = None;
            }
            #[cfg(feature = "mesh-recall")]
            self.history.clear();
        }
        #[cfg(feature = "mesh-start")]
        let original = self.opening.as_mut().and_then(|initial| {
            let v = &mut initial.tops[i];
            if self.slots[i].key.is_none() {
                *v = (job.top + 1) as u8;
                None
            } else {
                // Consume even on a miss. Future edits must never associate
                // a replacement mesh with the original load.
                core::mem::take(v).checked_sub(1)
            }
        });
        #[cfg(feature = "mesh-recall")]
        if self.can_recall(job.key) {
            #[cfg(feature = "mesh-start")]
            if let (Some(top), Some(initial)) = (original, &self.opening) {
                if initial.terrain == self.terrain && self.history.resident.source.is_none() {
                    self.history
                        .replace(self.terrain, job.key, i32::from(top), &initial.edits);
                }
            }
            self.stats.recalled += u32::from(self.history.hit);
            self.history.replace(self.terrain, job.key, job.top, edits);
        } else {
            self.history.clear();
        }
        let slot = &mut self.slots[i];
        core::mem::swap(&mut self.work.mesh, &mut slot.mesh);
        let replaced_upper = slot.upper.is_some();
        slot.upper = upper;
        #[cfg(feature = "static-rim")]
        let old_rim = (slot.key == Some(job.key)).then_some(slot.rim);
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
            let col = self.work.tile.col(x, z);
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
        if let Some(field) = &mut self.occlusion {
            field.publish(i, &self.work.tile, !edits.region(job.key).is_empty());
        }
        #[cfg(feature = "static-rim")]
        {
            self.unchanged_rims = if old_rim.as_ref() == Some(&slot.rim) {
                self.unchanged_rims.saturating_add(1)
            } else {
                0
            };
        }
        slot.key = Some(job.key);
        #[cfg(feature = "fair-edits")]
        if slot.dirty_sections != 0 {
            let next = self.stats.generated.wrapping_add(1);
            slot.last_edit = if slot.unpaired {
                next
            } else {
                cap_edit_credit(slot.last_edit, next)
            };
            slot.unpaired = false;
        }
        slot.dirty_sections = 0;
        #[cfg(feature = "aged")]
        {
            slot.waiting = 0;
        }
        if replaced_upper {
            self.collect_templates();
        }
        if released {
            // A smaller replacement can make an earlier candidate fit
            // even if the player never moves or turns the camera again.
            for s in &mut self.slots {
                if s.blocked == Blocked::Bytes {
                    s.blocked = Blocked::No;
                    self.direction = [99, 99];
                }
            }
        }
        if self.detail_limited
            && self.queue.is_empty()
            && self
                .slots
                .iter()
                .all(|s| s.key.is_some() && s.dirty_sections == 0)
        {
            self.detail_limited = false;
        }
        self.last_slot = i;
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
    #[cfg(feature = "fair-edits")]
    #[test]
    fn a_cancelled_edit_keeps_priority_but_a_wrapped_key_does_not() {
        let mut s = Stream::new(Terrain::classic(7), 1, DETAIL_LIMIT);
        let view = [-1, -1];
        let focus = |s: &mut Stream, center| s.focus(center, [1., 0.], [0.; 2]);
        focus(&mut s, view);
        settle(&mut s);
        let far = [-2, -2];
        let i = s.index(far);
        s.dirty(far);
        focus(&mut s, view);
        s.step();
        assert!(s.job.is_some());
        let since = s.slots[i].last_edit;
        s.dirty(far);
        assert!(s.job.is_none());
        // Keep notifying newer edits under a fixed camera. Even a distant
        // paired change must go before fresh requests within a bounded time.
        for _ in 0..12 {
            s.dirty(view);
            s.dirty(far);
            s.dirty(far);
            assert_eq!(s.slots[i].last_edit, since);
            focus(&mut s, view);
            if (0..8).find_map(|_| s.step()).unwrap() == i {
                break;
            }
        }
        assert_eq!(s.slots[i].dirty_sections, 0);
        s.dirty(far);
        assert!(s.slots[i].unpaired);
        focus(&mut s, [0, -1]);
        settle(&mut s);
        assert_eq!(s.slots[i].key, Some([1, -2]));
        assert!(!s.slots[i].unpaired);
        assert_eq!(s.slots[i].last_edit, 0);
        assert_eq!(cap_edit_credit(u32::MAX - 1, 1), u32::MAX - 1);
        assert_eq!(cap_edit_credit(u32::MAX - 9, 1), u32::MAX - 4);
    }
    #[cfg(feature = "aged")]
    #[test]
    fn waiting_follows_world_keys_across_turns_and_aliases() {
        let mut s = Stream::new(Terrain::classic(7), 4, DETAIL_LIMIT);
        let look = [0., -1.];
        s.focus([-4, -4], look, [0.; 2]);
        assert!(s.slots.iter().all(|slot| slot.waiting == 1));
        s.focus([-4, -5], look, [0.; 2]);
        let old = [-8, -8];
        let new = [-4, -9];
        let retained = s.index(old);
        let alias = s.index(new);
        assert_eq!(alias, s.index([-4, 0]));
        assert_eq!((s.slots[retained].waiting, s.slots[alias].waiting), (2, 1));
        s.focus([-4, -5], [1., 0.], [0.; 2]);
        assert_eq!(s.slots[retained].waiting, 2);
        let position = |key| s.queue.iter().rev().position(|&k| k == key).unwrap();
        assert!(position([-4, -4]) < position(old));
        assert!(position(old) < position(new));
        // An edit of the newest edge still goes before the center.
        s.slots[alias].key = Some(new);
        s.slots[alias].waiting = 0;
        s.dirty(new);
        s.focus([-4, -5], look, [0.; 2]);
        assert_eq!(s.queue.last(), Some(&new));
        // A jump by a whole ring cannot pass age to unrelated keys.
        s.focus([5, -5], look, [0.; 2]);
        assert!(s.slots.iter().all(|slot| slot.waiting == 1));
    }
    #[cfg(feature = "aged")]
    #[test]
    fn waiting_priority_respects_the_guard_on_a_long_move() {
        let mut s = Stream::new(Terrain::classic(7), 6, DETAIL_LIMIT);
        let look = [0., -1.];
        s.focus([0, 0], look, [0.; 2]);
        s.focus([0, -4], look, [0.; 2]);
        let position = |key| s.queue.iter().rev().position(|&k| k == key).unwrap();
        let old_edge = [-6, -6];
        let new_inner = [0, -7];
        let new_edge = [0, -9];
        assert!(position(old_edge) < position(new_edge));
        assert_eq!(
            position(new_inner) < position(old_edge),
            cfg!(feature = "aged-ring")
        );
    }

    #[cfg(feature = "aged")]
    #[test]
    fn waiting_saturates_then_clears_on_publication() {
        let mut s = Stream::new(Terrain::classic(73), 3, DETAIL_LIMIT);
        let look = [0., -1.];
        for x in (0..270).map(|i| -(i % 2)) {
            s.focus([x, 0], look, [0.; 2]);
        }
        let i = s.index([-3, 3]);
        assert_eq!(s.slots[i].waiting, u8::MAX);
        assert_eq!(s.queue.last(), Some(&[-1, 0]));
        settle(&mut s);
        assert!(s.slots.iter().all(|slot| slot.waiting == 0));
        let mut reference = Stream::new(s.terrain, 3, DETAIL_LIMIT);
        reference.focus(s.center, look, [0.; 2]);
        settle(&mut reference);
        for (a, b) in s.slots.iter().zip(&reference.slots) {
            assert_eq!((a.key, a.rim), (b.key, b.rim));
            assert_eq!(a.mesh.vertices, b.mesh.vertices);
        }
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
    fn oversized_edit_waits_for_an_actual_change_and_keeps_resident_vertices() {
        let t = Terrain::classic(7);
        let mut s = Stream::new(t, 1, 1 << 20);
        s.allocation = Allocation::Defer;
        s.focus([0; 2], [0., -1.], [0.; 2]);
        settle(&mut s);
        let before = s.slots[0].mesh.vertices.clone();
        let mut e = Edits::default();
        for y in 54..96 {
            for z in 1..15 {
                for x in 1..15 {
                    if (x + y + z) % 2 == 0 {
                        assert!(e.set(t, [x, y, z], 10));
                    }
                }
            }
        }
        s.dirty([0; 2]);
        s.focus([0; 2], [0., -1.], [0.; 2]);
        assert!(s.pending_edits());
        s.preload_batch(&e, usize::MAX, |_, _| panic!("published over-limit mesh"));
        assert_eq!(s.stats.rejected, 1);
        assert!(s.detail_limited && !s.pending_edits());
        assert!(s.bytes() <= s.limit);
        assert!(s.slots[0].mesh.vertices == before);
        s.focus([0; 2], [1., 0.], [0.; 2]);
        assert_eq!(s.pending(), 0);
        s.dirty([0; 2]);
        s.focus([0; 2], [1., 0.], [0.; 2]);
        assert!(s.pending_edits());
        settle(&mut s);
        assert!(!s.detail_limited && !s.pending_edits());
        assert!(s.slots[0].mesh.vertices == before);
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
        assert!(s.detail_limited);
        assert_eq!(s.bytes(), 0);
        s.limit = 1 << 20;
        s.focus([8, 8], [1., 0.], [0., 0.]);
        assert!(s.detail_limited);
        settle(&mut s);
        assert!(!s.detail_limited);
        assert_eq!(s.stats.generated, 9);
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

#[cfg(feature = "mesh-recall")]
#[test]
fn returning_to_a_machine_state_requires_the_exact_retired_inputs() {
    let t = Terrain::islands(7);
    let key = [-1, 0];
    let mut s = Stream::new(t, 1, DETAIL_LIMIT);
    let focus = |s: &mut Stream| s.focus(key, [0., -1.], [0.; 2]);
    focus(&mut s);
    s.preload_batch(&Edits::default(), usize::MAX, |_, _| {});
    let i = s.index(key);
    let mut a = Edits::default();
    assert!(a.set(t, [-1, 90, 3], 12));
    let b = Edits::default();
    let replace = |s: &mut Stream, edits: &Edits| {
        s.dirty(key);
        focus(s);
        s.preload_batch(edits, usize::MAX, |_, _| {});
        s.slots[i].mesh.vertices.clone()
    };
    let first = replace(&mut s, &a);
    let other = replace(&mut s, &b);
    assert!(first != other);
    s.dirty(key);
    focus(&mut s);
    let resident = s.slots[i].mesh.vertices.as_ptr();
    s.prepare(&a, None);
    assert!(s.ready() && s.history.hit);
    assert_eq!(resident, s.slots[i].mesh.vertices.as_ptr());
    assert!(s.slots[i].mesh.vertices == other);
    assert_eq!(s.publish(&a), Some(i));
    assert!(s.slots[i].mesh.vertices == first);
    assert_eq!(s.stats.recalled, 1);
    // An edit across the seam can change faces and cast light.
    let mut c = b.clone();
    assert!(c.set(t, [0, 90, 3], crate::light::PEARL));
    s.dirty(key);
    focus(&mut s);
    s.prepare(&c, None);
    assert!(!s.ready());
    // Cancelling after the spare was overwritten must force new work.
    s.dirty(key);
    focus(&mut s);
    s.prepare(&b, None);
    assert!(!s.ready());
    assert!(replace(&mut s, &b) == other);
    assert_eq!(s.stats.recalled, 1);
    // The normal allocation can switch to splitting when memory is tight.
    s.allocation = Allocation::Shared;
    assert!(!s.can_recall(key));
    s.dirty(key);
    assert!(s.can_recall(key));
    s.share_dense = true;
    assert!(!s.can_recall(key));
    assert!(replace(&mut s, &a) == first);
    assert_eq!(s.stats.recalled, 1);
    s.focus([3, 0], [0., -1.], [0.; 2]);
    assert!(s.history.spare.source.is_none() && s.history.resident.source.is_none());
}

#[cfg(feature = "mesh-bank")]
#[test]
fn park_only_retired_meshes_and_release_them_before_rejecting_edits() {
    check_retired_meshes(Allocation::Grow);
}

#[cfg(all(feature = "mesh-bank", feature = "spans"))]
#[test]
fn park_only_unsplit_meshes_before_the_dense_sharing_threshold() {
    check_retired_meshes(Allocation::Spans);
}

#[cfg(all(test, feature = "mesh-bank"))]
fn check_retired_meshes(allocation: Allocation) {
    let terrain = Terrain::islands(7);
    let mut s = Stream::new(terrain, 1, DETAIL_LIMIT);
    s.allocation = allocation;
    let center = [-1, -1];
    let focus = |s: &mut Stream| s.focus(center, [1., 0.], [0.; 2]);
    let empty = Edits::default();
    let mut raised = Edits::default();
    let keys = [[-2, -2], [-1, -1], [0, 0], [-1, 0]];
    for [x, z] in keys {
        assert!(raised.set(terrain, [16 * x, 85, 16 * z], 12));
    }
    focus(&mut s);
    s.preload_batch(&empty, usize::MAX, |_, _| {});
    let settle = |s: &mut Stream, e: &Edits| {
        for k in keys[..3].iter().copied() {
            s.dirty(k);
        }
        focus(s);
        s.preload_batch(e, usize::MAX, |_, _| {});
        assert_eq!(s.retired.len(), 2);
    };
    settle(&mut s, &raised);
    let expected: Vec<_> = keys[..3]
        .iter()
        .map(|&k| {
            let slot = &s.slots[s.index(k)];
            (slot.mesh.vertices.clone(), slot.rim)
        })
        .collect();
    settle(&mut s, &empty);
    settle(&mut s, &raised);
    assert_eq!(s.stats.recalled, 3);
    for (&k, (mesh, rim)) in keys.iter().zip(expected) {
        let slot = &s.slots[s.index(k)];
        assert!(slot.mesh.vertices == mesh);
        assert_eq!(slot.rim, rim);
    }
    if allocation.shares() {
        let k = s.retired[0].history.resident.source.unwrap().1;
        s.dirty(k);
        focus(&mut s);
        assert!(s.can_park(k));
        s.limit = 2 * s.stats.peak;
        assert!(!s.can_park(k));
        assert!(!s.next_is_retired(&empty));
        s.prepare(&empty, None);
        assert!(s.retired.is_empty());
        s.preload_batch(&empty, usize::MAX, |_, _| {});
        assert_eq!(s.stats.rejected, 0);
        assert!(!s.share_dense);
        s.limit = DETAIL_LIMIT;
        settle(&mut s, &empty);
        settle(&mut s, &raised);
    }
    // Pull a parked candidate out during GE work and then cancel it.
    let key = s.retired[0].history.resident.source.unwrap().1;
    let i = s.index(key);
    let resident = s.slots[i].mesh.vertices.as_ptr();
    s.dirty(key);
    focus(&mut s);
    s.prepare(&empty, None);
    assert!(s.ready() && s.history.hit);
    assert_eq!(s.slots[i].mesh.vertices.as_ptr(), resident);
    s.dirty(key);
    assert!(!s.ready() && s.publish(&empty).is_none());
    focus(&mut s);
    s.prepare(&empty, None);
    assert!(!s.ready());
    while !s.ready() {
        s.prepare(&empty, None);
    }
    let cached = s.retired.iter().map(|v| v.mesh.bytes()).sum::<usize>();
    assert!(cached > 0);
    s.limit = s.bytes() - cached;
    assert_eq!(s.publish(&empty), Some(i));
    assert!(s.retired.is_empty() && s.bytes() <= s.limit);
    assert_eq!(s.stats.rejected, 0);
    s.limit = DETAIL_LIMIT;
    for key in keys {
        s.dirty(key);
        focus(&mut s);
        s.preload_batch(&empty, usize::MAX, |_, _| {});
        assert!(s.retired.len() <= 2);
    }
    if allocation.shares() {
        // A stream that started splitting dense runs stays in that mode,
        // even if a caller subsequently increases the memory allowance.
        assert!(s.share_dense && s.retired.is_empty());
    } else {
        assert_eq!(s.retired.len(), 2);
    }
    s.focus([-2, -1], [1., 0.], [0.; 2]);
    assert!(s.retired.is_empty());
}

#[cfg(feature = "mesh-start")]
#[test]
fn only_untouched_loaded_meshes_can_seed_the_first_return() {
    let terrain = Terrain::islands(7);
    let k = [-1, -1];
    let load = |edits: &Edits| {
        let mut s = Stream::new(terrain, 6, DETAIL_LIMIT);
        s.focus(k, [0., -1.], [0.; 2]);
        s.preload_balanced(edits, |_, _| {});
        s
    };
    let mut island = Edits::default();
    let p = [-1, crate::terrain::HEIGHT - 1, -1];
    assert!(island.set(terrain, p, 12));
    let empty = Edits::default();
    let mut s = load(&island);
    let i = s.index(k);
    assert_eq!(
        s.opening.as_ref().unwrap().tops[i],
        crate::terrain::HEIGHT as u8
    );
    let expected = s.slots[i].mesh.vertices.clone();
    let rim = s.slots[i].rim;
    let schedule = |s: &mut Stream| {
        s.dirty(k);
        s.focus(k, [0., -1.], [0.; 2]);
    };
    schedule(&mut s);
    s.preload_batch(&empty, usize::MAX, |_, _| {});
    assert_eq!(s.opening.as_ref().unwrap().tops[i], 0);
    assert!(s.slots[i].mesh.vertices != expected);
    schedule(&mut s);
    let mut lit = island.clone();
    assert!(lit.set(terrain, [0, p[1], -1], crate::light::PEARL));
    assert!(!s.next_is_retired(&lit));
    assert!(s.next_is_retired(&island));
    assert_eq!(s.step_with(&island), Some(i));
    assert!(s.slots[i].mesh.vertices == expected);
    assert_eq!(s.slots[i].rim, rim);
    assert_eq!(s.stats.recalled, 1);

    // Losing both snapshots cannot make the opening input valid again.
    s.history.clear();
    schedule(&mut s);
    s.preload_batch(&lit, usize::MAX, |_, _| {});
    schedule(&mut s);
    assert!(!s.next_is_retired(&island));
    s.focus([0, -1], [0., -1.], [0.; 2]);
    assert!(s.opening.is_none());

    for x in 0..1025 {
        assert!(island.set(terrain, [x + 128, 87, 0], 12));
    }
    assert!(load(&island).opening.is_none());
}

#[cfg(feature = "mesh-recall")]
#[test]
fn history_bounds_and_island_identity() {
    let t = Terrain::islands(7);
    let k = [-1, 1];
    let e = Edits::default();
    let mut history = History::default();
    for (terrain, key) in [
        (Terrain::classic(7), k),
        (Terrain::islands(8), k),
        (t, [2, 1]),
    ] {
        history.replace(t, k, 63, &e);
        history.replace(t, k, 63, &e);
        assert_eq!(history.begin(terrain, key, &e), None);
    }
    let mut large = Edits::default();
    for i in 0..1025 {
        assert!(large.set(t, [i, 95, 0], 12));
    }
    history.replace(t, k, 95, &large);
    history.replace(t, k, 63, &e);
    assert_eq!(history.begin(t, k, &large), None);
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

#[test]
fn suspend_directional_runs_and_cancel_on_edit() {
    let t = Terrain::islands(7);
    let mut a = Stream::new(t, 1, 8 << 20);
    let mut b = Stream::new(t, 1, 8 << 20);
    b.path = Path::Sliced;
    let mut edits = Edits::default();
    for k in [[0, 0], [0, -1], [-1, -1]] {
        for s in [&mut a, &mut b] {
            s.focus(k, [0., -1.], [0., -1.]);
        }
        for _ in 0..5 {
            b.prepare(&edits, None);
        }
        let key = b.job.as_ref().unwrap().key;
        edits.set(t, [key[0] * 16 + 8, 70, key[1] * 16 + 8], 7);
        for s in [&mut a, &mut b] {
            s.dirty(key);
            s.focus(k, [0., -1.], [0., -1.]);
            while s.pending() > 0 {
                s.step_with(&edits);
            }
        }
        for (left, right) in a.slots.iter().zip(&b.slots) {
            assert!(left.mesh.vertices == right.mesh.vertices);
            assert_eq!(left.key, right.key);
        }
    }
}

#[test]
fn prediction_is_private_and_invalidated_by_edits() {
    let mut s = Stream::new(Terrain::classic(7), 1, 8 << 20);
    let mut edits = Edits::default();
    s.focus([0; 2], [0., -1.], [0., -1.]);
    while s.pending() > 0 {
        s.step();
    }
    let key = [0, -2];
    for round in 0..2 {
        s.predict([8., 50., 7.], [0., 0., -30.], &edits);
        assert_eq!(s.pending(), 0);
        while s.preparing() {
            s.prepare(&edits, None);
        }
        assert!(s.publish(&edits).is_none());
        assert!(s.has([0, 1]) && !s.has(key));
        if round == 0 {
            assert!(edits.set(s.terrain, [5, 90, -28], 10));
            s.dirty(key);
            s.focus([0; 2], [0., -1.], [0., -1.]);
        }
    }
    s.focus([0, -1], [0., -1.], [0., -1.]);
    let i = s.publish(&edits).unwrap();
    assert_eq!(s.slots[i].key, Some(key));
    assert!(s.slots[i].mesh.vertices.iter().any(|v| v.xyz[1] == 91));
    assert_eq!(s.pending(), 2);
}

#[test]
fn skipping_buried_materials_preserves_vertices_at_excavations() {
    use crate::motion::OPEN;
    for t in [Terrain::classic(7), Terrain::islands(73)] {
        let mut a = Stream::new(t, 1, 8 << 20);
        let mut b = Stream::new(t, 1, 8 << 20);
        b.path = Path::Buried;
        let mut edits = Edits::default();
        for center in [[-1, 0], [1, -2], [0, 0]] {
            let [x, z] = center.map(|c| c * 16);
            for (h, id) in [
                (1, 0),
                (4, OPEN),
                (8, 0),
                (13, 17),
                (15, 0),
                (16, 0),
                (17, 5),
                (53, 7),
            ] {
                for [u, v] in [[0, 0], [-1, 0], [16, 15], [15, 16], [15, 15], [7, 6]] {
                    edits.set(t, [x + u, h, z + v], id);
                }
            }
            for s in [&mut a, &mut b] {
                s.focus(center, [0., -1.], [0.; 2]);
                for key in s
                    .slots
                    .iter()
                    .filter_map(|slot| slot.key)
                    .collect::<Vec<_>>()
                {
                    s.dirty(key);
                }
                while s.pending() > 0 {
                    s.step_with(&edits);
                }
                assert_eq!(s.stats.rejected, 0);
            }
            for (left, right) in a.slots.iter().zip(&b.slots) {
                assert!(left.mesh.vertices == right.mesh.vertices);
                assert_eq!(left.mesh.height, right.mesh.height);
                assert_eq!(left.key, right.key);
                assert_eq!(left.rim, right.rim);
            }
        }
    }
}

#[test]
fn partial_light_updates_match_every_vertex_after_seam_edits() {
    use crate::{light::PEARL, play::Game};
    let t = Terrain::islands(7);
    let mut g = Game::new(t);
    let mut actual = Stream::new(t, 1, 8 << 20);
    let settle = |s: &mut Stream, e: &Edits| {
        s.focus([0, 0], [0., -1.], [0.; 2]);
        while s.pending() != 0 {
            s.step_with(e);
        }
    };
    // A missing fourth corner exposes the blocks below to the sky.
    for p in [[0, 78, 0], [-1, 85, 0], [0, 85, 0], [0, 85, -1]] {
        assert!(g.modify(p, 3));
    }
    for x in -10..=10 {
        for z in -3..=3 {
            assert!(g.modify([x, 76, z], 3));
        }
    }
    g.pending.clear();
    settle(&mut actual, &g.edits);
    for (p, m) in [
        ([-1, 85, -1], 6),
        ([-1, 85, -1], 0),
        ([-7, 79, -1], PEARL),
        ([0, 79, -1], 3),
        ([0, 79, -1], 0),
        ([1, 80, 0], PEARL),
        ([0, 79, 0], 5),
        ([0, 79, 0], 3),
        ([0, 79, 0], 0),
        ([1, 80, 0], 0),
        ([-7, 79, -1], 0),
        ([0, 80, 0], PEARL),
        ([0, 78, 0], 0),
        ([0, 80, 0], 0),
        ([0, 85, 0], 0),
        ([-1, 85, 0], 0),
        ([0, 85, -1], 0),
        ([-3, 79, -1], crate::fluid::LAVA),
        ([-2, 79, -1], crate::fluid::MOLTEN),
        ([-3, 79, -1], 0),
        ([-2, 79, -1], 12),
    ] {
        assert!(g.modify(p, m));
        for (k, mask) in g.pending.drain(..) {
            actual.dirty_sections(k, mask);
        }
        settle(&mut actual, &g.edits);
        let mut expected = Stream::new(t, 1, 8 << 20);
        settle(&mut expected, &g.edits);
        for (a, b) in actual.slots.iter().zip(expected.slots) {
            assert!(
                a.mesh.vertices == b.mesh.vertices,
                "stale color in {:?} after setting {p:?} to {m}",
                b.key
            );
            assert_eq!(a.rim, b.rim);
        }
    }
}

#[test]
fn lit_edit_between_submission_and_publish_invalidates_the_staged_mesh() {
    use crate::{benchmark::workshop, play::Game};
    let terrain = Terrain::islands(7);
    let mut g = Game::new(terrain);
    workshop(&mut g);
    let mut stream = Stream::new(terrain, 1, 8 << 20);
    let focus = |s: &mut Stream| s.focus([0, 0], [0., -1.], [0.; 2]);
    focus(&mut stream);
    while stream.pending() != 0 {
        stream.step_with(&g.edits);
    }
    let ptr = stream.slots[0].mesh.vertices.as_ptr();
    let original = stream.slots[0].mesh.vertices.clone();
    let mut change = |s: &mut Stream, p, m| {
        assert!(g.modify(p, m));
        for (key, mask) in g.pending.drain(..) {
            s.dirty_sections(key, mask);
        }
        focus(s);
        assert!(!s.ready());
        assert!(s.publish(&g.edits).is_none());
        for _ in 0..7 {
            s.prepare(&g.edits, None);
            assert_eq!(s.slots[0].mesh.vertices.as_ptr(), ptr);
            assert_eq!(s.slots[0].mesh.vertices, original);
        }
        assert!(s.ready());
    };
    // Discard the prepared view before it is visible, then switch off
    // a lamp in a different section of the same chunk.
    change(&mut stream, [8, 78, 7], 0);
    change(&mut stream, [9, 85, 9], 0);
    assert_eq!(stream.publish(&g.edits), Some(0));
    let mut rebuilt = Stream::new(terrain, 1, 8 << 20);
    focus(&mut rebuilt);
    while rebuilt.pending() != 0 {
        rebuilt.step_with(&g.edits);
    }
    assert!(rebuilt.slots[0].mesh.vertices == stream.slots[0].mesh.vertices);
    assert_ne!(stream.slots[0].mesh.vertices, original);
}

#[test]
fn room_pages_can_arrive_between_complete_chunk_batches() {
    use crate::{
        crew::{Client, Host},
        light::PEARL,
        play::Game,
    };
    let t = Terrain::islands(7);
    let mut host = Host::default();
    let mut client = Client::default();
    let mut world = Game::new(t);
    let mut guest = Game::new(Terrain::classic(7));
    let focus = |stream: &mut Stream| stream.focus([0, 0], [0., -1.], [0.; 2]);
    let mut stream = Stream::new(t, 1, 8 << 20);
    focus(&mut stream);
    let mut uploaded = Vec::new();
    for (step, (p, m)) in [([0, 79, 0], 3), ([0, 80, 0], PEARL), ([0, 79, 0], 0)]
        .into_iter()
        .enumerate()
    {
        assert!(world.modify(p, m));
        host.tick(&mut world, Default::default());
        loop {
            let page = host
                .reply(&mut world, 0, &client.request(Default::default()))
                .unwrap();
            let result = if step == 0 {
                client.accept_before_preload(&mut guest, &page)
            } else {
                client.accept(&mut guest, &page)
            };
            if result.unwrap() {
                break;
            }
        }
        if step == 0 {
            assert!(guest.pending.is_empty());
        }
        let remaining = stream.preload_batch(&guest.edits, 3, |s, i| {
            assert!(s.slots[i].key.is_some());
            assert!(!uploaded.contains(&i));
            uploaded.push(i);
        });
        assert_eq!(remaining, 6 - 3 * step);
        assert!(stream.job.is_none());
        if step == 0 {
            assert!(stream.has([0, 0]));
        }
    }
    assert_eq!(uploaded.len(), 9);
    assert_eq!(world.edits, guest.edits);
    assert!(!guest.pending.is_empty());
    for (k, mask) in guest.pending.drain(..) {
        stream.dirty_sections(k, mask);
    }
    focus(&mut stream);
    assert_eq!(stream.preload_batch(&guest.edits, usize::MAX, |_, _| {}), 0);
    let mut full = Stream::new(t, 1, 8 << 20);
    focus(&mut full);
    while full.pending() != 0 {
        full.step_with(&world.edits);
    }
    for (a, b) in stream.slots.iter().zip(&full.slots) {
        assert_eq!(a.key, b.key);
        assert!(a.mesh.vertices == b.mesh.vertices);
        assert_eq!(a.rim, b.rim);
    }
}

#[test]
fn delay_only_an_expensive_edit_with_another_dirty_section() {
    let t = Terrain::islands(7);
    let mut e = Edits::default();
    assert!(e.set(t, [8, 85, 8], crate::light::PEARL));
    let mut s = Stream::new(t, 1, DETAIL_LIMIT);
    s.path = Path::Crest;
    let focus = |s: &mut Stream| s.focus([0, 0], [0., -1.], [0.; 2]);
    focus(&mut s);
    s.prepare(&e, None);
    assert!(!s.defer_next_edit(12000, 8000)); // no resident geometry yet
    s.preload_batch(&e, usize::MAX, |_, _| {});
    let k = [0, 0];
    for dirty in [0b110000, 0b010000] {
        s.dirty_sections(k, dirty);
        focus(&mut s);
        assert!(!s.defer_next_edit(12000, 8000));
        for _ in 0..6 {
            s.prepare(&e, None);
        }
        assert_eq!(s.job.as_ref().unwrap().y, 80);
        assert!(!s.defer_next_edit(10000, 4000));
        assert_eq!(s.defer_next_edit(10000, 4001), dirty == 0b110000);
        s.prepare(&e, None);
        assert!(s.ready() && !s.defer_next_edit(12000, 8000));
        assert!(s.publish(&e).is_some());
        assert_eq!(s.pending(), 0);
    }
}

#[test]
fn switching_islands_preserves_only_unedited_neighborhoods() {
    let t = Terrain::islands(7);
    let init = |r, center, e: &Edits, path| {
        let mut s = Stream::new(t, r, 8 << 20);
        s.path = path;
        s.focus(center, [0., -1.], [0.; 2]);
        assert_eq!(s.preload_batch(e, usize::MAX, |_, _| {}), 0);
        assert_eq!(s.stats.rejected, 0);
        s
    };
    for (r, center, next) in [
        (6, [0, 0], [0, 0]),
        (3, [-2, -2], [-3, -1]),
        (8, [3, -4], [4, -5]),
    ] {
        let mut old = Edits::default();
        let mut new = Edits::default();
        let [x, z] = next.map(|v| v * 16);
        for (e, delta) in [(&mut old, -1), (&mut new, 1)] {
            assert!(e.set(t, [x + delta, 79, z - 1], crate::light::PEARL));
            assert!(e.set(t, [x, 80, z + delta], 3));
            assert!(e.set(t, [x - 16 * r - 1, 78, z], 5));
            assert!(e.set(t, [x, 95, z + 16 * r], 10));
            assert!(e.set(t, [x + 15, 30, z + 16], 0) || t.block(x + 15, 30, z + 16) == 0);
        }
        let reference = init(r, next, &new, Path::Standard);
        for path in [Path::Standard, Path::Crest] {
            let mut s = init(r, center, &old, path);
            let pointers: Vec<_> = s.slots.iter().map(|v| v.mesh.vertices.as_ptr()).collect();
            let kept = s.retain_natural(t, next, &old, &new).unwrap();
            assert!(kept > 0);
            assert_eq!(kept + s.pending(), s.slots.len());
            assert!(!s.has([next[0] - r, next[1]]));
            assert!(!s.has([next[0] + 1, next[1]]));
            for (slot, ptr) in s.slots.iter().zip(pointers) {
                if slot.key.is_some() {
                    assert_eq!(slot.mesh.vertices.as_ptr(), ptr);
                }
            }
            let mut uploads = 0;
            while s.preload_batch(&new, 3, |_, _| uploads += 1) != 0 {}
            assert_eq!(uploads + kept, s.slots.len());
            assert_eq!(s.stats.rejected, 0);
            for (a, b) in s.slots.iter().zip(&reference.slots) {
                assert_eq!(a.key, b.key);
                assert_eq!(a.rim, b.rim);
                assert_eq!(a.mesh.open, b.mesh.open);
                assert!(a.mesh.vertices == b.mesh.vertices);
            }
        }
    }
}

#[test]
fn reuse_refuses_unfinished_or_unrelated_scenes() {
    let t = Terrain::islands(7);
    let e = Edits::default();
    let mut s = Stream::new(t, 1, 8 << 20);
    let reuse = |s: &mut Stream| s.retain_natural(t, [0; 2], &e, &e);
    assert_eq!(reuse(&mut s), None);
    s.focus([0; 2], [0., -1.], [0.; 2]);
    s.prepare(&e, None);
    assert_eq!(reuse(&mut s), None);
    s.preload_batch(&e, usize::MAX, |_, _| {});
    assert_eq!(s.retain_natural(Terrain::classic(7), [0; 2], &e, &e), None);
    assert_eq!(s.retain_natural(Terrain::islands(77), [0; 2], &e, &e), None);
    assert_eq!(s.retain_natural(t, [0, 3], &e, &e), None);
    assert_eq!(reuse(&mut s), Some(9));
    assert_eq!(s.pending(), 0);
    s.dirty([0; 2]);
    assert_eq!(reuse(&mut s), None);
}
