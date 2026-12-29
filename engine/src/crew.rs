//! Host-authoritative creative expeditions. Transport binds each seat to a local endpoint.
//! Visitors only submit controller snapshots. No file names or native structures cross the wire.
use crate::{
    codec::Value,
    edit,
    input::{Input, START},
    play::{BuildView, Game},
    save::{self, Error},
    simulation::Player,
    terrain::LIMIT,
};
use alloc::{boxed::Box, vec::Vec};
use core::mem::swap;

pub const SEATS: usize = 3;
pub const PAGE: usize = 920;
const MAGIC: u32 = u32::from_le_bytes(*b"FCN1");
const MAX: usize = save::MAX_BYTES + 128;
pub const TIMEOUT: u32 = 180;

/// Diagnostic bytes for a shared world at one logical tick. Personal state
/// (inventory, pose, UI and life) and transport sequence numbers differ by seat.
/// Include individual edited cells and the simulator's pending work.
pub fn shared_state(game: &Game) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(17 + game.edits.0.len() * 10);
    game.ticks.put(&mut bytes);
    game.terrain.seed.put(&mut bytes);
    game.terrain.islands.put(&mut bytes);
    game.sun_offset.put(&mut bytes);
    (game.edits.0.len() as u32).put(&mut bytes);
    for edit in &game.edits.0 {
        let [x, y, z] = edit.cell;
        x.put(&mut bytes);
        z.put(&mut bytes);
        (y as u8).put(&mut bytes);
        edit.material.put(&mut bytes);
    }
    game.sim.put(&mut bytes);
    bytes
}

#[test]
fn shared_bytes_detect_materials_and_pending_work_but_exclude_private_gear() {
    let mut g = Game::new(crate::terrain::Terrain::islands(7));
    assert!(g.modify([-1, 90, 16], 3));
    let initial = shared_state(&g);
    g.player.pos[0] += 1.;
    g.bag.add(6, 1);
    g.panel = true;
    assert_eq!(initial, shared_state(&g));
    g.edits.0[0].material = 4;
    assert_ne!(initial, shared_state(&g));
    g.edits.0[0].material = 3;
    assert_eq!(initial, shared_state(&g));
    g.sim.sequence += 1;
    assert_ne!(initial, shared_state(&g));
}

#[derive(Default)]
pub struct Host {
    pub seats: [Seat; SEATS],
    pub frames: u32,
    pub skipped: usize,
    host_view: BuildView,
}
#[derive(Default)]
pub struct Seat {
    visitor: Option<Box<Game>>,
    input: Input,
    last: u32,
    seq: u32,
    revision: u32,
    sent: Vec<u8>,
    sent_view: BuildView,
    confirmed: Option<(u32, BuildView)>,
    pending: Vec<u8>,
}
fn share(g: &mut Game, guest: &mut Game) {
    swap(&mut g.sim, &mut guest.sim);
    swap(&mut g.edits, &mut guest.edits);
    swap(&mut g.pending, &mut guest.pending);
    guest.ticks = g.ticks;
    guest.sun_offset = g.sun_offset;
}
impl Host {
    pub fn state(&self, id: usize) -> Option<&[u8]> {
        let s = self.seats.get(id)?;
        s.visitor.as_ref()?;
        Some(&s.sent)
    }

    pub fn active(&self, id: usize) -> bool {
        self.seats.get(id).is_some_and(|s| s.visitor.is_some())
    }
    pub fn leave(&mut self, id: usize) {
        if let Some(s) = self.seats.get_mut(id) {
            *s = Seat::default();
        }
    }
    /// Guest UP presses on confirmed container targets for a room trace.
    pub fn stock_presses(&self, g: &Game) -> u8 {
        let mut mask = 0;
        for (i, s) in self.seats.iter().enumerate() {
            let Some(v) = s.visitor.as_ref() else {
                continue;
            };
            let Some((_, BuildView::Remote(Some((hit, kind, _))))) = s.confirmed else {
                continue;
            };
            if v.building
                && !v.panel
                && self.frames.wrapping_add(1).wrapping_sub(s.last) <= 15
                && s.input.keys & !v.old & crate::input::UP != 0
                && v.hit == Some(hit)
                && crate::depot::container(kind)
                && g.sim
                    .node(hit.cell)
                    .is_some_and(|n| n.kind == kind && n.count > 0)
            {
                mask |= 1 << (i + 1);
            }
        }
        mask
    }
    /// Rising L/R inputs for comparing attempted and successful edits in a trace.
    pub fn building_presses(&self, g: &Game, pad: Input) -> u8 {
        fn edit_pressed(v: &Game, pad: Input) -> u8 {
            use crate::input::{L, R};
            u8::from(v.building && !v.panel && (pad.keys & !v.old & (L | R)) != 0)
        }
        let mut mask = edit_pressed(g, pad);
        for (i, s) in self.seats.iter().enumerate() {
            if let Some(v) = s.visitor.as_ref() {
                if self.frames.wrapping_add(1).wrapping_sub(s.last) <= 15 {
                    mask |= edit_pressed(v, s.input) << (i + 1);
                }
            }
        }
        mask
    }
    /// Camera angles in seat order for the local emulator trace.
    pub fn building_yaws(&self, g: &Game) -> [f32; SEATS + 1] {
        core::array::from_fn(|i| {
            if i == 0 {
                g.player.yaw
            } else {
                self.seats[i - 1]
                    .visitor
                    .as_ref()
                    .map_or(0., |v| v.player.yaw)
            }
        })
    }
    /// Applied player actions only. Automatic machine edits do not count.
    pub fn building_counts(&self, g: &Game) -> [u32; SEATS + 1] {
        core::array::from_fn(|i| {
            if i == 0 {
                g.edit_count
            } else {
                self.seats[i - 1]
                    .visitor
                    .as_ref()
                    .map_or(0, |v| v.edit_count)
            }
        })
    }
    pub fn poses(&self) -> impl Iterator<Item = Player> + '_ {
        self.seats
            .iter()
            .filter_map(|s| s.visitor.as_ref().map(|g| g.player))
    }
    pub fn tick(&mut self, g: &mut Game, pad: Input) {
        self.frames = self.frames.wrapping_add(1);
        g.visitors.clear();
        g.visitors.extend(self.poses().map(|p| p.xyz()));
        let local = if g.visitors.is_empty() {
            BuildView::Local
        } else {
            self.host_view
        };
        g.tick_with_view(
            Input {
                keys: pad.keys & !START,
                ..pad
            },
            local,
        );
        self.host_view = BuildView::at(g, g.hit);
        for i in 0..SEATS {
            if !self.active(i) {
                continue;
            }
            let age = self.frames.wrapping_sub(self.seats[i].last);
            if age > TIMEOUT {
                self.leave(i);
                continue;
            }
            self.update_visitors(g, i);
            let s = &mut self.seats[i];
            if let Some(v) = s.visitor.as_mut() {
                let old = v.player;
                share(g, v);
                let view = s
                    .confirmed
                    .map_or(BuildView::Remote(None), |(_, view)| view);
                v.tick_with_view(if age > 15 { Input::default() } else { s.input }, view);
                if !crate::dynamics::awake(v.player.base, g.player.base) {
                    v.player = if crate::dynamics::awake(old.base, g.player.base) {
                        old
                    } else {
                        g.player
                    };
                }
                share(g, v);
            }
        }
        g.visitors.clear();
        g.visitors.extend(self.poses().map(|p| p.xyz()));
    }
    fn update_visitors(&mut self, g: &Game, i: usize) {
        let mut other = core::mem::take(&mut self.seats[i].visitor.as_mut().unwrap().visitors);
        other.clear();
        let others = core::iter::once(g.player.xyz()).chain(
            self.seats.iter().enumerate().filter_map(|(j, s)| {
                if j != i {
                    s.visitor.as_ref().map(|v| v.player.xyz())
                } else {
                    None
                }
            }),
        );
        other.extend(others);
        self.seats[i].visitor.as_mut().unwrap().visitors = other;
    }
    pub fn reply(&mut self, g: &mut Game, id: usize, mut r: &[u8]) -> Option<Vec<u8>> {
        if !g.bag.creative || u32::read(&mut r).ok()? != MAGIC {
            return None;
        }
        let seq = u32::read(&mut r).ok()?;
        let ack = u32::read(&mut r).ok()?;
        let page = u16::read(&mut r).ok()? as usize;
        let mut pad = Input::unpack(r.try_into().ok()?);
        if seq == 0 {
            return None;
        }
        pad.keys &= !START;
        let s = self.seats.get_mut(id)?;
        if s.visitor.is_none() {
            let mut guest = Box::new(Game::new(g.terrain));
            guest.visitor = true;
            guest.player = g.player;
            let world = crate::play::Local {
                terrain: g.terrain,
                tile: &g.tile,
                edits: &g.edits,
                origin: g.origin,
            };
            // Start beside the host. Keep a clear view even when the guest descends.
            let side = if guest.player.pos[0] < 8. { 1. } else { -1. };
            for dy in [2., 4., 6., 0.] {
                guest.player.pos[0] = g.player.pos[0]
                    + if dy == 0. {
                        0.
                    } else {
                        (2 + id * 2) as f32 * side
                    };
                guest.player.pos[1] = (g.player.pos[1] + dy).min(380.);
                if !guest.player.blocked(&world, guest.player.pos) {
                    break;
                }
            }
            guest.player.switch(crate::simulation::Mode::Fly);
            s.visitor = Some(guest);
        }
        if seq <= s.seq {
            return None;
        }
        s.seq = seq;
        s.last = self.frames;
        s.input = pad;
        // A guest can still see the previous revision while a multi-page
        // response is in flight. A reconnect has no confirmed target yet.
        if ack != 0 && ack == s.revision {
            s.confirmed = Some((ack, s.sent_view));
        } else if s.confirmed.is_some_and(|(id, _)| id != ack) {
            s.confirmed = None;
        }
        if page == 0 && (s.pending.is_empty() || ack == s.revision || ack == 0 && s.revision > 1) {
            self.update_visitors(g, id);
            let s = &mut self.seats[id];
            let v = s.visitor.as_mut()?;
            s.revision = s.revision.wrapping_add(1).max(1);
            share(g, v);
            s.sent_view = BuildView::at(v, v.crosshair());
            let bytes = save::encode(v, s.revision);
            share(g, v);
            let mut payload = Vec::new();
            v.panel.put(&mut payload);
            (v.cursor as u8).put(&mut payload);
            (v.visitors.len() as u8).put(&mut payload);
            for x in &v.visitors {
                x.put(&mut payload);
            }
            let base = if ack == 0 { &[][..] } else { &s.sent };
            self.skipped += delta(base, &bytes, &mut payload);
            s.sent = bytes;
            s.pending = payload;
        }
        let s = &self.seats[id];
        let start = page * PAGE;
        if start >= s.pending.len() {
            return None;
        }
        let mut out = Vec::with_capacity(PAGE + 20);
        MAGIC.put(&mut out);
        seq.put(&mut out);
        s.revision.put(&mut out);
        (page as u16).put(&mut out);
        (s.pending.len() as u32).put(&mut out);
        out.extend_from_slice(&s.pending[start..(start + PAGE).min(s.pending.len())]);
        Some(out)
    }
}
// The save's region table is sorted by chunk. Replace only the changed interval of
// ten-byte records. Retain equal leading and trailing regions on the receiver.
fn table(b: &[u8]) -> &[u8] {
    if b.is_empty() {
        return b;
    }
    let n = u32::from_le_bytes(b[64..68].try_into().unwrap()) as usize;
    &b[68..68 + n * 10]
}
fn delta(old: &[u8], new: &[u8], p: &mut Vec<u8>) -> usize {
    let (a, b) = (table(old), table(new));
    let left = a
        .chunks_exact(10)
        .zip(b.chunks_exact(10))
        .take_while(|(x, y)| x == y)
        .count()
        * 10;
    let right = a[left..]
        .rchunks_exact(10)
        .zip(b[left..].rchunks_exact(10))
        .take_while(|(x, y)| x == y)
        .count()
        * 10;
    (left as u32).put(p);
    (right as u32).put(p);
    p.extend_from_slice(&new[..68]);
    p.extend_from_slice(&b[left..b.len() - right]);
    p.extend_from_slice(&new[68 + b.len()..]);
    left + right
}
#[derive(Default)]
pub struct Client {
    seq: u32,
    received: u32,
    pub revision: u32,
    assembling: u32,
    partial: Vec<u8>,
    base: Vec<u8>,
}
impl Client {
    pub fn request(&mut self, pad: Input) -> Vec<u8> {
        self.seq = self.seq.wrapping_add(1).max(1);
        let mut b = Vec::new();
        MAGIC.put(&mut b);
        self.seq.put(&mut b);
        self.revision.put(&mut b);
        ((self.partial.len() / PAGE) as u16).put(&mut b);
        b.extend_from_slice(&pad.pack());
        b
    }
    pub fn reconnect(&mut self) {
        self.partial.clear();
        self.base.clear();
        self.revision = 0;
        self.received = self.seq;
    }
    pub fn accept(&mut self, g: &mut Game, mut r: &[u8]) -> Result<bool, Error> {
        use Error::Invalid;
        if u32::read(&mut r)? != MAGIC {
            return Err(Invalid);
        }
        let seq = u32::read(&mut r)?;
        let revision = u32::read(&mut r)?;
        let offset = u16::read(&mut r)? as usize * PAGE;
        let len = u32::read(&mut r)? as usize;
        if seq <= self.received
            || seq > self.seq
            || offset != self.partial.len()
            || revision == self.revision
        {
            return Ok(false);
        }
        if len > MAX || offset >= len || r.len() != PAGE.min(len - offset) || revision == 0 {
            return Err(Invalid);
        }
        if offset == 0 {
            self.assembling = revision;
        }
        if revision != self.assembling {
            return Err(Invalid);
        }
        self.received = seq;
        self.partial.extend_from_slice(r);
        if self.partial.len() != len {
            return Ok(false);
        }
        let result = self.install(g);
        self.partial.clear();
        if result.is_err() {
            self.reconnect();
        }
        result.map(|_| true)
    }
    fn install(&mut self, g: &mut Game) -> Result<(), Error> {
        use Error::Invalid;
        let mut r = &self.partial[..];
        let panel = bool::read(&mut r)?;
        let cursor = u8::read(&mut r)? as usize;
        let n = u8::read(&mut r)? as usize;
        if cursor >= crate::inventory::NAMES.len() - 1 || n > SEATS {
            return Err(Invalid);
        }
        let mut visitors = Vec::new();
        for _ in 0..n {
            let p = <[i32; 3]>::read(&mut r)?;
            if p.iter().any(|x| x.unsigned_abs() > LIMIT as u32) {
                return Err(Invalid);
            }
            visitors.push(p);
        }
        let (left, right) = (u32::read(&mut r)? as usize, u32::read(&mut r)? as usize);
        let old = table(&self.base);
        if left > old.len()
            || right > old.len() - left
            || left % 10 != 0
            || right % 10 != 0
            || r.len() < 68
        {
            return Err(Invalid);
        }
        let count = u32::from_le_bytes(r[64..68].try_into().unwrap()) as usize;
        if count > edit::MAX_EDITS || count * 10 < left + right {
            return Err(Invalid);
        }
        let cut = 68 + count * 10 - left - right;
        if cut > r.len() {
            return Err(Invalid);
        }
        let mut full = r[..68].to_vec();
        full.extend_from_slice(&old[..left]);
        full.extend_from_slice(&r[68..cut]);
        full.extend_from_slice(&old[old.len() - right..]);
        full.extend_from_slice(&r[cut..]);
        let snap = save::decode_for(&full, Some(&visitors))?;
        if snap.sequence != self.assembling || !snap.bag.creative {
            return Err(Invalid);
        }
        let prev = core::mem::take(&mut g.edits);
        let pending = core::mem::take(&mut g.pending);
        // Do not regenerate a full terrain tile on every incoming snapshot.
        let origin = snap.player.base.map(|x| x * 16);
        if g.origin != origin
            || g.terrain.seed != snap.terrain.seed
            || g.terrain.islands != snap.terrain.islands
        {
            g.tile.generate(snap.terrain, origin[0], origin[1]);
        }
        g.origin = origin;
        g.terrain = snap.terrain;
        g.player = snap.player;
        g.edits = snap.edits;
        g.sim = snap.sim;
        g.life = snap.life;
        g.sprint = snap.sprint;
        g.bag = snap.bag;
        g.material = snap.material;
        g.building = snap.building;
        g.sun_offset = snap.sun_offset;
        g.ticks = snap.ticks;
        g.hit = g.crosshair();
        g.pending = pending;
        g.paused = false;
        g.visitors = visitors;
        g.visitor = true;
        g.panel = panel;
        g.cursor = cursor;
        for c in &prev.0 {
            if g.edits.get(c.cell) != Some(c.material) {
                g.changed(c.cell, Some(c.material));
            }
        }
        for i in 0..g.edits.0.len() {
            let c = g.edits.0[i];
            if prev.get(c.cell).is_none() {
                g.changed(c.cell, None);
            }
        }
        self.revision = self.assembling;
        self.base = full;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{input::*, pulse::CLOCK, terrain::Terrain};
    #[test]
    fn seated_host_is_visible_even_on_first_guest_snapshot() {
        use crate::rail::{CART, RAIL};
        let mut g = Game::new(Terrain::islands(7));
        for x in 15..=21 {
            assert!(g.modify([x, 80, 4], RAIL));
        }
        g.bag.facing = 1;
        assert!(g.launch_cart([15, 80, 4], CART));
        assert!(g.board([15, 80, 4]));
        let mut other = Game::new(Terrain::classic(3));
        let mut host = Host::default();
        let mut link = Client::default();
        for frame in 0..20 {
            if frame == 12 {
                link.reconnect();
            }
            let req = link.request(Input::default());
            let reply = host.reply(&mut g, 0, &req).unwrap();
            assert_eq!(link.accept(&mut other, &reply), Ok(true));
            assert!(other.rider().is_none());
            assert_eq!(other.visitors.first(), Some(&g.player.xyz()));
            assert_eq!(shared_state(&g), shared_state(&other));
            assert!(save::decode(&save::encode(&g, 1)).is_ok());
            let guest_record = host.state(0).unwrap();
            assert!(save::decode(guest_record).is_err());
            assert!(save::decode_for(guest_record, Some(&[])).is_err());
            assert!(save::decode_for(guest_record, Some(&[other.player.xyz()])).is_err());
            host.tick(&mut g, Input::default());
        }
        assert_eq!(g.player.base, [1, 0]);
    }

    #[test]
    fn shared_stock_survives_guest_interaction_and_departure() {
        use crate::{depot::CHEST, simulation::Mode};
        let mut g = Game::new(Terrain::classic(7));
        g.player.switch(Mode::Fly);
        g.player.pos = [6.5, 80., 9.5];
        g.player.yaw = 0.;
        g.player.pitch = 0.;
        let chest = [8, 83, 4];
        assert!(g.modify(chest, CHEST));
        assert!(g.deposit(chest, 6, 24));
        let before = g.sim.node(chest).unwrap().signal;
        let mut host = Host::default();
        let mut link = Client::default();
        let mut view = Game::new(g.terrain);
        for key in [DOWN, 0, 0, UP, 0, L, 0] {
            let request = link.request(Input {
                keys: key,
                ..Default::default()
            });
            let response = host.reply(&mut g, 0, &request).unwrap();
            assert_eq!(link.accept(&mut view, &response), Ok(true));
            assert_eq!(shared_state(&g), shared_state(&view));
            if key == UP {
                assert_eq!(view.hit.unwrap().cell, chest);
                assert_eq!(view.sim.node(chest).unwrap().count, 24);
            }
            assert_eq!(host.stock_presses(&g), if key == UP { 2 } else { 0 });
            host.tick(&mut g, Input::default());
            assert_eq!(g.total(6), 24);
            assert_eq!(view.bag.count(6), 0);
        }
        host.leave(0);
        assert_eq!(g.sim.node(chest).unwrap().signal, before);
        assert!(g.interact(chest));
        assert_eq!(g.bag.count(6), 24);
        assert_eq!(g.sim.node(chest).unwrap().count, 0);
        assert_eq!(g.sim.node(chest).unwrap().signal, 0);
        assert_eq!(g.total(6), 24);
    }

    #[test]
    fn changing_material_during_a_partial_reply_cannot_redirect_a_guest_press() {
        use crate::simulation::Mode;
        let mut g = Game::new(Terrain::classic(7));
        g.player.switch(Mode::Fly);
        g.player.pos = [6.5, 80., 9.5];
        g.player.yaw = 0.;
        g.player.pitch = 0.;
        let wall = [8, 83, 4];
        assert!(g.modify(wall, 3));
        let mut h = Host::default();
        let mut c = Client::default();
        let mut view = Game::new(g.terrain);
        let pad = |keys| Input {
            keys,
            ..Default::default()
        };
        for key in [DOWN, 0, 0] {
            let b = h.reply(&mut g, 0, &c.request(pad(key))).unwrap();
            assert!(c.accept(&mut view, &b).unwrap());
            h.tick(&mut g, pad(0));
        }
        assert_eq!(view.hit.unwrap().cell, wall);
        assert_eq!(view.block(wall), 3);
        // Make the new snapshot span at least three pages. The old point
        // is still in the same place, but the material is now different.
        assert!(g.modify(wall, 6));
        for x in 30..230 {
            assert!(g.modify([x, 90, 7], 3));
        }
        let old = c.revision;
        for key in [0, L] {
            let b = h.reply(&mut g, 0, &c.request(pad(key))).unwrap();
            assert!(!c.accept(&mut view, &b).unwrap());
            h.tick(&mut g, pad(0));
            assert_eq!(g.block(wall), 6);
            assert_eq!(c.revision, old);
        }
        let b = h.reply(&mut g, 0, &c.request(pad(L))).unwrap();
        assert!(c.accept(&mut view, &b).unwrap());
        assert_eq!(view.block(wall), 6);
        h.tick(&mut g, pad(0));
        assert_eq!(h.building_counts(&g), [0; 4]);
        for key in [0, L] {
            let b = h.reply(&mut g, 0, &c.request(pad(key))).unwrap();
            assert!(c.accept(&mut view, &b).unwrap());
            h.tick(&mut g, pad(0));
        }
        assert_eq!(g.block(wall), 0);
        assert_eq!(h.building_counts(&g), [0, 1, 0, 0]);
    }

    #[test]
    fn reconnect_and_repair_missing_pages() {
        let mut g = Game::new(Terrain::islands(7));
        let mut other = Game::new(Terrain::classic(3));
        let mut host = Host::default();
        let mut link = Client::default();
        for x in -128..128 {
            assert!(g.modify([x, 87, 15], 3));
        }
        g.modify([2, 90, 3], CLOCK);
        let mut states = Vec::new();
        let mut sent = 0;
        for i in 0..125 {
            if i == 40 || i == 60 {
                link.reconnect();
            }
            if i == 31 {
                assert!(g.modify([-15, 87, 15], 0));
            }
            if i == 42 {
                assert!(g.modify([23, 87, 15], 10));
            }
            let req = link.request(Input {
                keys: if i == 17 { DOWN } else { 0 },
                ..Default::default()
            });
            if i % 7 == 1 {
                continue;
            }
            states.push((g.edits.clone(), g.sim.clone()));
            let reply = host.reply(&mut g, 0, &req).unwrap();
            assert!(host.reply(&mut g, 0, &req).is_none());
            sent += reply.len();
            if i % 5 != 3 {
                if link.accept(&mut other, &reply).unwrap() {
                    let (edits, sim) = &states[other.ticks as usize];
                    assert!(other.edits == *edits && other.sim == *sim);
                }
                assert_eq!(link.accept(&mut other, &reply), Ok(false));
            }
            host.tick(&mut g, Input::default());
        }
        assert!(other.building && host.skipped > sent && other.visitors.len() == 1);
        for _ in 0..=TIMEOUT {
            host.tick(&mut g, Input::default());
        }
        assert!(!host.active(0));
        link.reconnect();
        let old = save::encode(&other, 1);
        let mut corrupted = false;
        for _ in 0..5 {
            let req = link.request(Input::default());
            let mut reply = host.reply(&mut g, 0, &req).unwrap();
            if reply.len() < PAGE + 18 {
                *reply.last_mut().unwrap() ^= 1;
            }
            if link.accept(&mut other, &reply).is_err() {
                corrupted = true;
                break;
            }
        }
        assert!(corrupted && save::encode(&other, 1) == old);
    }
}
