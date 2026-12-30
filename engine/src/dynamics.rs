//! A 10 Hz clock per active chunk. Only the nearest 5x5 chunk clocks run.
//! Pending work is ordered by deadline, then by the insertion sequence.
use crate::{
    codec::Value,
    edit::Cell,
    play::Game,
    save::Error,
    stream::{key, Key},
    terrain::{HEIGHT, LIMIT},
};
use alloc::{
    collections::{BTreeMap, BTreeSet},
    vec::Vec,
};

pub const GRAVEL: u8 = 16;
pub const FALL: u8 = 1;
pub const MAX_NODES: usize = 4096;
pub const MAX_BODIES: usize = 192;
const BUDGET: usize = 128;
pub const NEIGHBORS: [Cell; 6] = [
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [1, 0, 0],
    [0, 0, 1],
    [-1, 0, 0],
];
pub fn plus(a: Cell, b: Cell) -> Cell {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn below(p: Cell) -> Cell {
    plus(p, NEIGHBORS[0])
}
pub fn above(p: Cell) -> Cell {
    plus(p, NEIGHBORS[1])
}
pub fn chunk([x, _, z]: Cell) -> Key {
    key(x, z)
}
pub fn valid([x, y, z]: Cell) -> bool {
    x.unsigned_abs() <= LIMIT as u32 && z.unsigned_abs() <= LIMIT as u32 && (1..HEIGHT).contains(&y)
}
pub fn awake([x, z]: Key, [a, b]: Key) -> bool {
    x.abs_diff(a).max(z.abs_diff(b)) <= 2
}
pub fn nearby([x, z]: Key) -> impl Iterator<Item = Key> {
    (-2..=2).flat_map(move |j| (-2..=2).map(move |i| [x + i, z + j]))
}
pub fn dynamic(id: u8) -> bool {
    matches!(id, 4 | GRAVEL)
        || crate::fluid::liquid(id)
        || crate::pulse::circuit(id)
        || crate::motion::machine(id)
        || crate::rail::track(id)
        || crate::depot::container(id)
        || crate::farm::farm(id)
        || matches!(id, crate::life::KILN | crate::life::DEN)
}
#[derive(Clone, Debug, Copy, PartialEq, Eq, Default)]
pub struct Node {
    pub kind: u8,
    pub face: u8,
    pub due: u64,
    pub order: u64,
    pub level: u8,
    pub signal: u8,
    pub setting: u8,
    pub memory: u16,
    pub age: u16,
    pub item: u8,
    pub count: u16,
    pub flags: u8,
}
#[derive(Clone, Debug, Copy, PartialEq, Eq, Default)]
pub struct Body {
    pub id: u32,
    pub cell: Cell,
    pub kind: u8,
    pub item: u8,
    pub fall: u8,
    pub hp: u8,
    pub face: u8,
    pub wait: u8,
    pub count: u16,
    pub age: u16,
    pub flags: u8,
}
type Job = (u64, u64, Cell);
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Region {
    pub clock: u64,
    pub nodes: BTreeMap<Cell, Node>,
    pub bodies: BTreeMap<u32, Body>,
    events: BTreeSet<Job>,
}
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Sim {
    pub regions: BTreeMap<Key, Region>,
    pub nodes: usize,
    pub bodies: usize,
    pub sequence: u64,
    pub issued: u32,
    pub blocked: bool,
    pub deferred: u32,
}
impl Sim {
    pub fn node(&self, p: Cell) -> Option<Node> {
        self.regions.get(&chunk(p))?.nodes.get(&p).copied()
    }
    pub fn change(&mut self, p: Cell, mut op: impl FnMut(&mut Node)) {
        if let Some(n) = self
            .regions
            .get_mut(&chunk(p))
            .and_then(|r| r.nodes.get_mut(&p))
        {
            op(n);
        }
    }
    pub fn schedule(&mut self, p: Cell, delay: u32) {
        let Some(r) = self.regions.get_mut(&chunk(p)) else {
            return;
        };
        let Some(n) = r.nodes.get_mut(&p) else {
            return;
        };
        let due = r.clock + delay.max(1) as u64;
        if n.order != 0 {
            if n.due <= due {
                return;
            }
            r.events.remove(&(n.due, n.order, p));
        }
        self.sequence += 1;
        n.due = due;
        n.order = self.sequence;
        r.events.insert((n.due, n.order, p));
    }
    pub fn forget(&mut self, p: Cell) {
        let Some(r) = self.regions.get_mut(&chunk(p)) else {
            return;
        };
        if let Some(n) = r.nodes.remove(&p) {
            r.events.remove(&(n.due, n.order, p));
            self.nodes -= 1;
        }
    }
    fn install(&mut self, p: Cell, id: u8, face: u8) {
        let r = self.regions.entry(chunk(p)).or_default();
        r.nodes.insert(
            p,
            Node {
                kind: id,
                face,
                ..Default::default()
            },
        );
        self.nodes += 1;
        self.schedule(p, 1);
    }
    pub fn spawn(&mut self, mut b: Body) -> bool {
        if self.bodies >= MAX_BODIES || !valid(b.cell) || self.issued == u32::MAX {
            self.blocked = true;
            return false;
        }
        self.issued += 1;
        b.id = self.issued;
        self.restore_body(b);
        true
    }
    fn restore_body(&mut self, b: Body) {
        self.regions
            .entry(chunk(b.cell))
            .or_default()
            .bodies
            .insert(b.id, b);
        self.bodies += 1;
    }
    pub fn active(&self, k: Key) -> impl Iterator<Item = &Body> {
        nearby(k)
            .filter_map(|key| self.regions.get(&key))
            .flat_map(|r| r.bodies.values())
    }
    fn pending(&mut self, k: Key) -> Vec<Cell> {
        let mut jobs = Vec::new();
        for a in nearby(k) {
            if let Some(r) = self.regions.get_mut(&a) {
                r.clock += 1;
                for &(due, seq, p) in r.events.iter().take(BUDGET + 1) {
                    if due > r.clock {
                        break;
                    }
                    jobs.push((core::cmp::Reverse(r.clock - due), seq, p));
                }
            }
        }
        if jobs.len() > BUDGET {
            self.deferred = self.deferred.saturating_add(1);
        }
        jobs.sort_unstable();
        jobs.truncate(BUDGET);
        jobs.into_iter()
            .map(|(_, _, p)| {
                let r = self.regions.get_mut(&chunk(p)).unwrap();
                let n = r.nodes.get_mut(&p).unwrap();
                r.events.remove(&(n.due, n.order, p));
                n.due = 0;
                n.order = 0;
                p
            })
            .collect()
    }
}
impl Game {
    pub fn replace(&mut self, p: Cell, id: u8, face: u8) -> bool {
        if !valid(p) || face > 3 {
            return false;
        }
        if self.sim.node(p).is_some_and(|n| n.count != 0) {
            return false;
        }
        let prev = self.edits.get(p);
        if dynamic(id) && self.sim.node(p).is_none() && self.sim.nodes >= MAX_NODES {
            self.sim.blocked = true;
            return false;
        }
        if !self.edits.set(self.terrain, p, id) {
            return false;
        }
        self.sim.forget(p);
        if dynamic(id) {
            self.sim.install(p, id, face);
        }
        self.changed(p, prev);
        for d in NEIGHBORS {
            let q = plus(p, d);
            self.sim.schedule(q, 1);
        }
        let q = above(p);
        // A new floor under a source is diagonal to the supported
        // stream beside it. Wake those cells without polling still water.
        #[cfg(feature = "renew-sources")]
        if self
            .sim
            .node(q)
            .is_some_and(|n| n.kind == crate::fluid::WATER)
        {
            for d in crate::inventory::DIRECTIONS {
                let next = plus(q, d);
                if self
                    .sim
                    .node(next)
                    .is_some_and(|n| n.kind == crate::fluid::STREAM)
                {
                    self.sim.schedule(next, 1);
                }
            }
        }
        // Natural sand becomes active when its support is removed.
        if id == 0 && self.block(q) == 4 && self.sim.node(q).is_none() {
            if self.sim.nodes < MAX_NODES {
                self.sim.install(q, 4, 0);
            } else {
                self.sim.blocked = true;
            }
        }
        true
    }
    fn fall(&mut self, p: Cell, n: Node) {
        if self.block(below(p)) != 0 {
            return;
        }
        if self.sim.bodies >= MAX_BODIES || self.sim.issued == u32::MAX || !self.replace(p, 0, 0) {
            self.sim.schedule(p, 1);
            self.sim.blocked = true;
            return;
        }
        let ok = self.sim.spawn(Body {
            cell: p,
            kind: FALL,
            item: n.kind,
            ..Default::default()
        });
        debug_assert!(ok);
    }
    fn step_body(&mut self, b: &mut Body) -> bool {
        if let Some(rule) = crate::wild::species(b.kind) {
            return self.animal(b, rule);
        }
        if b.kind == crate::depot::DROP {
            return self.dropped(b);
        }
        if matches!(b.kind, crate::rail::RIDE | crate::rail::HAUL) {
            self.freight(b);
            self.trolley(b);
            return true;
        }
        let q = below(b.cell);
        if self.player.overlaps(q)
            || self.other_at(q)
            || self
                .sim
                .regions
                .get(&chunk(q))
                .is_some_and(|r| r.bodies.values().any(|a| a.cell == q && a.kind == FALL))
        {
            return true;
        }
        if self.block(q) == 0 {
            b.cell = q;
            b.fall = b.fall.saturating_add(1);
            return true;
        }
        if self.block(b.cell) != 0 || self.player.overlaps(b.cell) || self.other_at(b.cell) {
            return true;
        }
        !self.replace(b.cell, b.item, 0)
    }
    pub fn dynamics(&mut self) {
        self.wildlife();
        let center = self.player.base;
        if self.sim.regions.is_empty() {
            return;
        }
        let cells = self.sim.pending(center);
        self.signals(&cells);
        for p in cells {
            let Some(n) = self.sim.node(p) else {
                continue;
            };
            if crate::farm::farm(n.kind) {
                self.cultivate(p, n);
            } else if n.kind == crate::life::DEN {
                self.den(p);
            } else if n.kind == crate::life::KILN {
                self.cook(p, n);
            } else if crate::depot::container(n.kind) {
                self.transport(p, n);
            } else if crate::motion::machine(n.kind) {
                self.actuate(p, n);
            } else if matches!(n.kind, 4 | GRAVEL) {
                self.fall(p, n);
            } else if crate::fluid::liquid(n.kind) {
                self.fluid_update(p, n);
            }
        }
        let mut batch: Vec<_> = self
            .sim
            .active(center)
            .map(|b| (b.id, chunk(b.cell)))
            .collect();
        batch.sort_unstable();
        for (id, k) in batch {
            let Some(mut b) = self
                .sim
                .regions
                .get_mut(&k)
                .and_then(|r| r.bodies.remove(&id))
            else {
                continue;
            };
            self.sim.bodies -= 1;
            if self.step_body(&mut b) {
                self.sim.restore_body(b);
            }
        }
        for k in nearby(center) {
            if self
                .sim
                .regions
                .get(&k)
                .is_some_and(|r| r.nodes.is_empty() && r.bodies.is_empty())
            {
                self.sim.regions.remove(&k);
            }
        }
    }
}
impl Value for Sim {
    fn put(&self, b: &mut Vec<u8>) {
        self.sequence.put(b);
        self.issued.put(b);
        self.blocked.put(b);
        self.deferred.put(b);
        (self.regions.len() as u16).put(b);
        for (k, r) in &self.regions {
            k.put(b);
            r.clock.put(b);
            (r.nodes.len() as u16).put(b);
            for (p, n) in &r.nodes {
                p.put(b);
                n.put(b);
            }
            (r.bodies.len() as u16).put(b);
            for body in r.bodies.values() {
                body.put(b);
            }
        }
    }
    fn read(data: &mut &[u8]) -> Result<Self, Error> {
        Self::decode(data, true)
    }
}
impl Sim {
    pub fn decode(data: &mut &[u8], extended: bool) -> Result<Self, Error> {
        use Error::Invalid;
        let mut s = Self {
            sequence: u64::read(data)?,
            issued: u32::read(data)?,
            blocked: bool::read(data)?,
            deferred: u32::read(data)?,
            ..Default::default()
        };
        let count = u16::read(data)? as usize;
        if count > MAX_NODES + MAX_BODIES || s.sequence >= 1 << 63 {
            return Err(Invalid);
        }
        let mut ids = BTreeSet::new();
        let mut jobs = BTreeSet::new();
        for _ in 0..count {
            let k = Key::read(data)?;
            let mut r = Region {
                clock: u64::read(data)?,
                ..Default::default()
            };
            if r.clock >= 1 << 63 || k.iter().any(|x| x.unsigned_abs() > LIMIT as u32 / 16) {
                return Err(Invalid);
            }
            for _ in 0..u16::read(data)? {
                let p = Cell::read(data)?;
                let n = if extended {
                    Node::read(data)?
                } else {
                    Node {
                        kind: u8::read(data)?,
                        face: u8::read(data)?,
                        due: u64::read(data)?,
                        order: u64::read(data)?,
                        ..Default::default()
                    }
                };
                if !valid(p)
                    || chunk(p) != k
                    || !dynamic(n.kind)
                    || n.face >= 4
                    || n.level > 7
                    || n.signal > 15
                    || n.item as usize >= crate::inventory::ITEMS
                    || n.count > 999
                    || (n.item == 0) != (n.count == 0)
                    || n.order > s.sequence
                    || (n.due == 0) != (n.order == 0)
                    || n.due > r.clock + u32::MAX as u64
                    || r.nodes.insert(p, n).is_some()
                    || s.nodes >= MAX_NODES
                {
                    return Err(Invalid);
                }
                if n.order != 0 {
                    if !jobs.insert(n.order) {
                        return Err(Invalid);
                    }
                    r.events.insert((n.due, n.order, p));
                }
                s.nodes += 1;
            }
            for _ in 0..u16::read(data)? {
                let b = if extended {
                    Body::read(data)?
                } else {
                    Body {
                        id: u32::read(data)?,
                        cell: Cell::read(data)?,
                        kind: u8::read(data)?,
                        item: u8::read(data)?,
                        fall: u8::read(data)?,
                        ..Default::default()
                    }
                };
                if b.id == 0
                    || b.id > s.issued
                    || !valid(b.cell)
                    || chunk(b.cell) != k
                    || !ids.insert(b.id)
                    || s.bodies >= MAX_BODIES
                    || b.face >= 4
                    || b.item as usize >= crate::inventory::ITEMS
                    || b.count > 999
                    || match b.kind {
                        crate::depot::DROP => b.item == 0 || b.count == 0,
                        crate::wild::TUFT | crate::wild::KEEL => {
                            b.hp > 10 || b.item != 0 || b.count != 0
                        }
                        FALL => !matches!(b.item, 4 | GRAVEL),
                        crate::rail::RIDE => b.flags > 1 || b.item != 0 || b.count != 0,
                        crate::rail::HAUL => {
                            b.flags != 0
                                || b.count > crate::rail::CARGO_CAPACITY
                                || (b.count == 0) != (b.item == 0)
                        }
                        _ => true,
                    }
                {
                    return Err(Invalid);
                }
                r.bodies.insert(b.id, b);
                s.bodies += 1;
            }
            if s.regions.insert(k, r).is_some() {
                return Err(Invalid);
            }
        }
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{input::Input, save, terrain::Terrain};
    #[test]
    fn sleeping_gravel_and_pending_support_survive_load() {
        let mut g = Game::new(Terrain::islands(7));
        for x in [-1, 0, 15, 16] {
            assert!(g.modify([x, 84, 1], 3));
            assert!(g.modify([x, 90, 1], GRAVEL));
        }
        g.dynamics();
        assert_eq!(g.sim.bodies, 4);
        g.player.base = [8, 8];
        let sim = g.sim.clone();
        g.dynamics();
        assert_eq!(sim, g.sim);
        g.player.base = [0, 0];
        assert!(g.modify([16, 92, 1], 4));
        let bytes = save::encode(&g, 1);
        let mut restored = Game::new(Terrain::classic(0));
        save::decode(&bytes).unwrap().restore(&mut restored);
        restored.paused = false;
        for _ in 0..90 {
            g.tick(Input::default());
            restored.tick(Input::default());
        }
        assert_eq!(save::encode(&g, 1), save::encode(&restored, 1));
        assert_eq!(g.block([16, 86, 1]), 4);
        assert_eq!(g.block([16, 85, 1]), GRAVEL);
        assert_eq!(g.sim.bodies, 0);
    }
    #[test]
    fn high_load_and_player_obstruction_do_not_delete_sand() {
        let mut g = Game::new(Terrain::islands(73));
        for x in 0..16 {
            for z in 0..16 {
                assert!(g.modify([x, 88, z], 3));
                assert!(g.modify([x, 94, z], 4));
            }
        }
        g.player.pos = [8.5, 89., 8.5];
        for _ in 0..36 {
            g.dynamics();
        }
        assert!(g.sim.deferred > 0);
        assert_eq!(g.sim.bodies, 1);
        assert_eq!(g.block([8, 89, 8]), 0);
        g.player.pos[1] = 98.;
        for _ in 0..8 {
            g.dynamics();
        }
        for x in 0..16 {
            for z in 0..16 {
                assert_eq!(g.block([x, 89, z]), 4);
            }
        }
        assert_eq!(g.sim.bodies, 0);
    }
}
