//! Host-authoritative creative and shared-pack expeditions. Transport binds each seat to a local endpoint.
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

// One byte per remote body. X and Z cover the foot cell and at most
// one neighbour each. At a vertical boundary the epsilon in Player::bounds
// can move the lower limit up one cell. Keep that case distinct.
const BOUNDS: u32 = u32::from_le_bytes(*b"FCN3");
const TEAM_MINING: u32 = u32::from_le_bytes(*b"FCT3");
const TEAM_BOUNDS: u32 = u32::from_le_bytes(*b"FCT2");

fn pack_body(p: edit::Cell, (lo, hi): (edit::Cell, edit::Cell)) -> u8 {
    let side = |i: usize| u8::from(lo[i] < p[i]) | (u8::from(hi[i] > p[i]) << 1);
    side(0) | (side(2) << 2) | (u8::from(lo[1] > p[1]) << 4) | (u8::from(hi[1] > p[1] + 1) << 5)
}

fn unpack_body(p: edit::Cell, code: u8) -> Result<(edit::Cell, edit::Cell), Error> {
    if code & 0xc0 != 0 || code & 3 == 3 || code & 12 == 12 || code & 0x30 == 0x10 {
        return Err(Error::Invalid);
    }
    let [x, y, z] = p;
    let bit = |m: u8| i32::from(code & m != 0);
    Ok((
        [x - bit(1), y + bit(16), z - bit(4)],
        [x + bit(2), y + 1 + bit(32), z + bit(8)],
    ))
}

pub const SEATS: usize = 3;
pub const PAGE: usize = 920;
mod team;
const TEAM: u32 = u32::from_le_bytes(*b"FCT1");
const MAGIC: u32 = u32::from_le_bytes(*b"FCN1");
const PACKED: u32 = u32::from_le_bytes(*b"FCN2");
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
    team: bool,
    host_view: BuildView,
    allow_pack: bool,
    pace_large_updates: bool,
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
    issued: u32,
    packed: bool,
    precise: bool,
    mining: bool,
}
fn share(g: &mut Game, guest: &mut Game) {
    // Return ownership before another seat may act or a reply is sent.
    // No stock or recovery site is ever stored in a disconnected seat.
    if !g.bag.creative {
        swap(&mut g.bag.counts, &mut guest.bag.counts);
        swap(&mut g.life.lost, &mut guest.life.lost);
        swap(&mut g.life.grave, &mut guest.life.grave);
    }
    swap(&mut g.sim, &mut guest.sim);
    swap(&mut g.edits, &mut guest.edits);
    swap(&mut g.pending, &mut guest.pending);
    guest.ticks = g.ticks;
    guest.sun_offset = g.sun_offset;
}
fn arrival(g: &Game, id: usize) -> Player {
    let world = crate::play::Local {
        terrain: g.terrain,
        tile: &g.tile,
        edits: &g.edits,
        origin: g.origin,
    };
    if let Some(car) = g.rider() {
        // A rider may look behind the train. Keep guests off the track,
        // stagger the views and aim a little ahead of the current seat.
        let [fx, _, fz] = crate::inventory::DIRECTIONS[car.face as usize];
        let (back, side) = [(6, 2), (6, -3), (6, 5)][id];
        for lateral in [side, -side] {
            let dx = -back * fx - lateral * fz;
            let dz = -back * fz + lateral * fx;
            for dy in [5, 3, 2] {
                let [x, y, z] = car.cell;
                let cell = [x + dx, y + dy, z + dz];
                let mut p = crate::rail::seated(g.player, cell);
                if p.blocked(&world, p.pos)
                    || g.occupied(cell)
                    || g.occupied(crate::dynamics::above(cell))
                {
                    continue;
                }
                let a = (5 * fx - dx) as f32;
                let b = (5 * fz - dz) as f32;
                p.yaw = libm::atan2f(a, -b);
                p.pitch = libm::atan2f(-(dy as f32 + 0.6), libm::sqrtf(a * a + b * b));
                return p;
            }
        }
    }
    // Start beside a walking or flying host, or when both sides of
    // the track are obstructed. Stay in the same local coordinate range.
    let mut p = g.player;
    let side = if p.pos[0] < 8. { 1. } else { -1. };
    for dy in [2., 4., 6., 0.] {
        p.pos[0] = g.player.pos[0]
            + if dy == 0. {
                0.
            } else {
                (2 + id * 2) as f32 * side
            };
        p.pos[1] = (g.player.pos[1] + dy).min(380.);
        if !p.blocked(&world, p.pos) {
            break;
        }
    }
    p
}

impl Game {
    pub fn clear_peers(&mut self) {
        self.visitors.clear();
        self.peer_bounds.clear();
    }
    fn peers(&mut self, players: impl Iterator<Item = Player>) {
        self.clear_peers();
        for p in players {
            self.visitors.push(p.xyz());
            self.peer_bounds.push(p.bounds(p.pos));
        }
    }
}

impl Host {
    pub fn team() -> Self {
        Self {
            team: true,
            ..Self::default()
        }
    }
    pub fn accepts(&self, packet: &[u8]) -> bool {
        if self.team {
            packet.starts_with(b"FCT1")
                || packet.starts_with(b"FCT2")
                || packet.starts_with(b"FCT3")
        } else {
            packet.starts_with(b"FCN1")
                || packet.starts_with(b"FCN3")
                || self.allow_pack && packet.starts_with(b"FCN2")
        }
    }
    /// Local experiments only. Clients requesting FCN1 keep that layout.
    pub fn packed(paced: bool) -> Self {
        Self {
            allow_pack: true,
            pace_large_updates: paced,
            ..Self::default()
        }
    }
    /// Let the host send one last revision even if simulation has stopped.
    pub fn drain(&mut self) {
        self.pace_large_updates = false;
    }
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
    /// Trace only a continuous L hold on the same acknowledged pipe.
    /// Count stocked and empty views separately, after checking the host too.
    pub fn pipe_holds(&self, g: &Game) -> [u8; 2] {
        use crate::{
            depot::PIPE,
            input::{L, R},
            play::TargetState,
        };
        let mut masks = [0; 2];
        for (i, s) in self.seats.iter().enumerate() {
            let Some(v) = s.visitor.as_ref() else {
                continue;
            };
            let Some((_, BuildView::Remote(Some((hit, PIPE, TargetState::Stock(_, count)))))) =
                s.confirmed
            else {
                continue;
            };
            if v.building
                && !v.panel
                && v.hit == Some(hit)
                && self.frames.wrapping_add(1).wrapping_sub(s.last) <= 15
                && s.input.keys & (L | R) == L
                && g.sim
                    .node(hit.cell)
                    .is_some_and(|n| n.kind == PIPE && (n.count == 0) == (count == 0))
            {
                masks[usize::from(count == 0)] |= 2 << i;
            }
        }
        masks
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
    /// Horizontal position and yaw before or after a host tick. The
    /// trace checks actual movement, including collisions and idle peers.
    pub fn building_poses(&self, g: &Game) -> [Option<[f32; 3]>; SEATS + 1] {
        core::array::from_fn(|i| {
            let player = if i == 0 {
                &g.player
            } else {
                &self.seats[i - 1].visitor.as_ref()?.player
            };
            Some([player.pos[0], player.pos[2], player.yaw])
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
        if self.team == g.bag.creative {
            return;
        }
        let previous = g.ticks;
        let edits = g.edit_count;
        self.frames = self.frames.wrapping_add(1);
        // Expire all seats before sampling positions. Otherwise the world
        // and earlier seats still see a departed visitor on the first tick
        // past the timeout, while the final room snapshot omits them.
        for i in 0..SEATS {
            if self.active(i) && self.frames.wrapping_sub(self.seats[i].last) > TIMEOUT {
                self.leave(i);
            }
        }
        g.peers(self.poses());
        let local = if g.visitors.is_empty() {
            BuildView::Local
        } else {
            self.host_view
        };
        g.tick_with_view(
            Input {
                keys: if self.team && g.panel {
                    pad.keys
                } else {
                    pad.keys & !START
                },
                ..pad
            },
            local,
        );
        // Opening a menu never freezes the other survivors or their machines.
        if self.team && previous == g.ticks && !g.paused {
            g.advance_world();
        }
        let check_life = self.team && previous != g.ticks && g.ticks % 6 == 0;
        self.host_view = BuildView::at(g, g.hit);
        if self.team && !g.visitors.is_empty() {
            self.check_mining(g, check_life || g.edit_count != edits);
        }
        let mut guest_edited = false;
        for i in 0..SEATS {
            if !self.active(i) {
                continue;
            }
            let age = self.frames.wrapping_sub(self.seats[i].last);
            self.update_visitors(g, i);
            let s = &mut self.seats[i];
            if let Some(v) = s.visitor.as_mut() {
                // The host can cross a boundary on this tick. Discard the old aim
                // before handling any input that would edit a sleeping chunk.
                if !crate::dynamics::awake(v.player.base, g.player.base) {
                    team::relocate(g, v, i, false);
                    s.input = Input::default();
                    s.confirmed = None;
                    s.sent_view = BuildView::Remote(None);
                }
                let old = v.player;
                share(g, v);
                let view = s
                    .confirmed
                    .map_or(BuildView::Remote(None), |(_, view)| view);
                let mut input = if age > 15 { Input::default() } else { s.input };
                if !self.team || !v.panel {
                    input.keys &= !START;
                }
                let edits = v.edit_count;
                v.tick_with_view(input, view);
                let edited = v.edit_count != edits;
                guest_edited |= edited;
                if !crate::dynamics::awake(v.player.base, g.player.base) {
                    v.player = old;
                }
                let died = check_life && v.vitals();
                share(g, v);
                if died {
                    team::relocate(g, v, i, true);
                    s.input = Input::default();
                    s.confirmed = None;
                    s.sent_view = BuildView::Remote(None);
                }
                if self.team {
                    self.check_mining(g, edited);
                }
            }
        }
        if guest_edited && g.building {
            // Refresh the outline without granting the previous press
            // permission to act through a block a guest just removed.
            g.refresh_aim();
        }
        g.peers(self.poses());
    }
    // Run between seats with the edits and inventory back on the host.
    // A later builder can replace the same material or free the last slot
    // again before the end of this tick. Neither revives a cancelled swing.
    fn check_mining(&mut self, g: &mut Game, blocks_changed: bool) {
        let valid = |m: &crate::play::Mining| {
            g.full_drop(m.material).is_none() && (!blocks_changed || g.block(m.cell) == m.material)
        };
        for seat in &mut self.seats {
            if let Some(v) = seat.visitor.as_mut() {
                v.mining = v.mining.filter(valid);
            }
        }
        g.mining = g.mining.filter(valid);
    }
    fn update_visitors(&mut self, g: &Game, i: usize) {
        let (left, rest) = self.seats.split_at_mut(i);
        let (seat, right) = rest.split_first_mut().unwrap();
        let others = left
            .iter()
            .chain(right.iter())
            .filter_map(|s| s.visitor.as_ref().map(|v| v.player));
        seat.visitor
            .as_mut()
            .unwrap()
            .peers(core::iter::once(g.player).chain(others));
    }
    pub fn reply(&mut self, g: &mut Game, id: usize, mut r: &[u8]) -> Option<Vec<u8>> {
        if self.team == g.bag.creative || !self.accepts(r) {
            return None;
        }
        let version = u32::read(&mut r).ok()?;
        let seq = u32::read(&mut r).ok()?;
        let ack = u32::read(&mut r).ok()?;
        let page = u16::read(&mut r).ok()? as usize;
        let pad = Input::unpack(r.try_into().ok()?);
        if seq == 0 {
            return None;
        }
        let s = self.seats.get(id)?;
        let mining = version == TEAM_MINING;
        let precise = matches!(version, BOUNDS | TEAM_BOUNDS | TEAM_MINING);
        let switching = precise != s.precise || mining != s.mining;
        // Change layout only with a fresh, unpaged request. A retry
        // cannot reinterpret any bytes of a previously queued revision.
        if switching && (page != 0 || ack != 0) {
            return None;
        }
        if s.visitor.is_none() {
            // Several joins or departures can precede the next world tick.
            // Choose the landing against the seats still in the room now.
            g.peers(self.poses());
            let mut guest = Box::new(Game::new(g.terrain));
            guest.visitor = true;
            guest.bag.creative = !self.team;
            team::relocate(g, &mut guest, id, false);
            self.seats[id].visitor = Some(guest);
        }
        let s = &mut self.seats[id];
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
        // Keep accepting input and acknowledgements at their normal rate.
        // For the optional large-room experiment only, generate at most
        // six new states per second per seat. Never delay a retry.
        if self.pace_large_updates
            && version == PACKED
            && page == 0
            && ack != 0
            && ack == s.revision
            && self.frames.wrapping_sub(s.issued) < 10
            && s.sent.len() - table(&s.sent).len() > 2 * PAGE
        {
            return None;
        }
        if page == 0
            && (switching
                || s.pending.is_empty()
                || ack == s.revision
                || ack == 0 && s.revision > 1)
        {
            self.update_visitors(g, id);
            let s = &mut self.seats[id];
            let v = s.visitor.as_mut()?;
            s.revision = s.revision.wrapping_add(1).max(1);
            share(g, v);
            let hit = v.crosshair();
            s.sent_view = BuildView::at(v, hit);
            // 0 idle, 1 held, 2..100 held with 1..99 percent progress.
            // A later seat may have interposed a closer block.
            let dig = if mining && v.digging() {
                1 + if hit == v.hit { v.mining_percent() } else { 0 }
            } else {
                0
            };
            let bytes = save::encode(v, s.revision);
            share(g, v);
            let mut payload = Vec::new();
            v.panel.put(&mut payload);
            (v.cursor as u8).put(&mut payload);
            s.mining = mining;
            if mining {
                dig.put(&mut payload);
            }
            (v.visitors.len() as u8).put(&mut payload);
            s.precise = precise;
            for (i, x) in v.visitors.iter().enumerate() {
                x.put(&mut payload);
                if precise {
                    pack_body(*x, v.peer_bounds[i]).put(&mut payload);
                }
            }
            let base = if ack == 0 { &[][..] } else { &s.sent };
            let (skipped, packed) = delta(base, &bytes, &mut payload, version == PACKED);
            s.issued = self.frames;
            s.packed = packed;
            self.skipped = self.skipped.wrapping_add(skipped);
            s.sent = bytes;
            s.pending = payload;
        }
        let s = &self.seats[id];
        let start = page * PAGE;
        if start >= s.pending.len() || (s.packed && version != PACKED) {
            return None;
        }
        let mut out = Vec::with_capacity(PAGE + 20);
        (if s.precise {
            version
        } else if self.team {
            TEAM
        } else if s.packed {
            PACKED
        } else {
            MAGIC
        })
        .put(&mut out);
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
fn delta(old: &[u8], new: &[u8], p: &mut Vec<u8>, allow_pack: bool) -> (usize, bool) {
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
    let tail = &new[68 + b.len()..];
    let start = p.len();
    if allow_pack && !old.is_empty() && pack(&old[68 + a.len()..], tail, p) {
        return (left + right + tail.len() - (p.len() - start), true);
    }
    p.extend_from_slice(tail);
    (left + right, false)
}

// Encode equal offsets in the acknowledged save after the edit table.
// Each little-endian length either copies from the same offset in the
// base or, with bit 15 set, reads new literal bytes. An unchanged island
// still has a new header, sequence number and checksum.
const LITERAL: u16 = 1 << 15;
const RUN: usize = LITERAL as usize - 1;
fn pack(base: &[u8], new: &[u8], out: &mut Vec<u8>) -> bool {
    let start = out.len();
    let same = |i: usize| i < base.len() && new[i] == base[i];
    let mut pos = 0;
    while pos < new.len() {
        let from = pos;
        let copy = same(from);
        let limit = new.len().min(from + RUN);
        pos += 1;
        while pos < limit && same(pos) == copy {
            pos += 1;
        }
        let n = (pos - from) as u16;
        if copy {
            n.put(out);
        } else {
            (n | LITERAL).put(out);
            out.extend_from_slice(&new[from..pos]);
        }
        if out.len() - start >= new.len() {
            out.truncate(start);
            return false;
        }
    }
    !new.is_empty()
}

fn unpack(base: &[u8], mut data: &[u8], full: &mut Vec<u8>) -> Result<(), Error> {
    let start = full.len();
    while !data.is_empty() {
        let tag = u16::read(&mut data)?;
        let n = (tag & !LITERAL) as usize;
        let pos = full.len() - start;
        if n == 0 || full.len() + n > save::MAX_BYTES {
            return Err(Error::Invalid);
        }
        if tag & LITERAL == 0 {
            full.extend_from_slice(base.get(pos..pos + n).ok_or(Error::Invalid)?);
        } else {
            let (bytes, rest) = data.split_at_checked(n).ok_or(Error::Invalid)?;
            full.extend_from_slice(bytes);
            data = rest;
        }
    }
    Ok(())
}
#[derive(Default)]
pub struct Client {
    team: bool,
    precise: bool,
    mining: bool,
    seq: u32,
    received: u32,
    pub revision: u32,
    assembling: u32,
    expected: usize,
    packed: bool,
    allow_pack: bool,
    partial: Vec<u8>,
    base: Vec<u8>,
}
impl Client {
    pub fn team() -> Self {
        Self {
            team: true,
            ..Self::default()
        }
    }
    /// Both endpoints must opt in before the first page is requested.
    pub fn packed() -> Self {
        Self {
            allow_pack: true,
            ..Self::default()
        }
    }
    /// Select the optional body layout only at discovery, before any pages.
    pub fn with_bounds(mut self) -> Self {
        assert!(!self.allow_pack && self.revision == 0 && self.partial.is_empty());
        self.precise = true;
        self
    }
    /// Selected only by a team guest after the host advertises FCT3.
    pub fn with_mining(mut self) -> Self {
        assert!(self.team);
        self.mining = true;
        self.with_bounds()
    }
    pub fn request(&mut self, pad: Input) -> Vec<u8> {
        self.seq = self.seq.wrapping_add(1).max(1);
        let mut b = Vec::new();
        (if self.mining {
            TEAM_MINING
        } else if self.precise {
            if self.team {
                TEAM_BOUNDS
            } else {
                BOUNDS
            }
        } else if self.team {
            TEAM
        } else if self.allow_pack {
            PACKED
        } else {
            MAGIC
        })
        .put(&mut b);
        self.seq.put(&mut b);
        self.revision.put(&mut b);
        ((self.partial.len() / PAGE) as u16).put(&mut b);
        b.extend_from_slice(&pad.pack());
        b
    }
    /// A reopened island at the same address may use an older host.
    /// Discard the old base but keep sequence numbers monotonic.
    pub fn reconnect_classic(&mut self) {
        self.allow_pack = false;
        self.precise = false;
        self.mining = false;
        self.reconnect();
    }
    pub fn reconnect(&mut self) {
        self.partial.clear();
        self.base.clear();
        self.revision = 0;
        self.received = self.seq;
    }
    pub fn accept(&mut self, g: &mut Game, r: &[u8]) -> Result<bool, Error> {
        self.receive(g, r, false)
    }
    /// Only for the first full snapshot when the caller will build all
    /// meshes from scratch. Never skip invalidation on an existing island.
    pub fn accept_before_preload(&mut self, g: &mut Game, r: &[u8]) -> Result<bool, Error> {
        if self.revision != 0 || !self.base.is_empty() {
            return Err(Error::Invalid);
        }
        self.receive(g, r, true)
    }
    fn receive(&mut self, g: &mut Game, mut r: &[u8], cold: bool) -> Result<bool, Error> {
        use Error::Invalid;
        let packed = match u32::read(&mut r)? {
            TEAM_MINING if self.mining => false,
            TEAM_BOUNDS if self.precise && self.team && !self.mining => false,
            BOUNDS if self.precise && !self.team => false,
            TEAM if !self.precise && self.team => false,
            MAGIC if !self.precise && !self.team => false,
            PACKED if self.allow_pack => true,
            _ => return Err(Invalid),
        };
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
        if (packed && self.base.is_empty())
            || len > MAX
            || offset >= len
            || r.len() != PAGE.min(len - offset)
            || revision == 0
        {
            return Err(Invalid);
        }
        if offset == 0 {
            self.assembling = revision;
            self.expected = len;
            self.packed = packed;
        }
        if revision != self.assembling || self.packed != packed || self.expected != len {
            return Err(Invalid);
        }
        self.received = seq;
        self.partial.extend_from_slice(r);
        if self.partial.len() != len {
            return Ok(false);
        }
        let result = self.install(g, cold);
        self.partial.clear();
        if result.is_err() {
            self.reconnect();
        }
        result.map(|_| true)
    }
    fn install(&mut self, g: &mut Game, cold: bool) -> Result<(), Error> {
        use Error::Invalid;
        let mut r = &self.partial[..];
        let panel = bool::read(&mut r)?;
        let cursor = u8::read(&mut r)? as usize;
        let dig = if self.mining { u8::read(&mut r)? } else { 0 };
        if dig > 100 || (panel && dig != 0) {
            return Err(Invalid);
        }
        let n = u8::read(&mut r)? as usize;
        if cursor >= crate::inventory::PACK_LEN || n > SEATS {
            return Err(Invalid);
        }
        let mut visitors = Vec::new();
        let mut bounds = Vec::new();
        for _ in 0..n {
            let p = <[i32; 3]>::read(&mut r)?;
            if p.iter().any(|x| x.unsigned_abs() > LIMIT as u32) {
                return Err(Invalid);
            }
            if self.precise {
                bounds.push(unpack_body(p, u8::read(&mut r)?)?);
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
        if self.packed {
            unpack(&self.base[68 + old.len()..], &r[cut..], &mut full)?;
        } else {
            full.extend_from_slice(&r[cut..]);
        }
        let snap = save::decode_for(&full, Some(&visitors))?;
        if snap.sequence != self.assembling
            || snap.bag.creative == self.team
            || (dig != 0 && !snap.building)
        {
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
        g.mining = None;
        g.guest_mining = dig.checked_sub(1);
        g.pending = pending;
        g.paused = false;
        g.peer_bounds = bounds;
        g.visitors = visitors;
        g.visitor = true;
        g.panel = panel;
        g.cursor = cursor;
        if cold {
            g.pending.clear();
        } else {
            mark_changes(g, &prev);
        }
        self.revision = self.assembling;
        self.base = full;
        Ok(())
    }
}
// Compare the decoded edits with the actual guest world, including
// when reconnecting without a delta base. Both tables are sorted and
// contain unique cells. Preserve removal order before additions.
fn mark_changes(g: &mut Game, prev: &edit::Edits) {
    let mut begin = 0;
    let mut old_end = prev.0.len();
    let mut new_end = g.edits.0.len();
    while begin < old_end.min(new_end) && prev.0[begin] == g.edits.0[begin] {
        begin += 1;
    }
    while begin < old_end.min(new_end) && prev.0[old_end - 1] == g.edits.0[new_end - 1] {
        old_end -= 1;
        new_end -= 1;
    }
    for c in &prev.0[begin..old_end] {
        if g.edits.get(c.cell) != Some(c.material) {
            g.changed(c.cell, Some(c.material));
        }
    }
    for i in begin..new_end {
        let c = g.edits.0[i];
        if prev.get(c.cell).is_none() {
            g.changed(c.cell, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{input::*, pulse::CLOCK, terrain::Terrain};
    #[test]
    fn guests_arrive_behind_a_riding_host_even_when_looking_back() {
        use crate::{
            inventory::DIRECTIONS,
            rail::{CART, RAIL},
        };
        for (face, [fx, _, fz]) in DIRECTIONS.into_iter().enumerate() {
            let mut g = Game::new(Terrain::islands(7));
            let rail = [-16, 80, 15];
            assert!(g.modify(rail, RAIL));
            g.bag.facing = face as u8;
            assert!(g.launch_cart(rail, CART));
            assert!(g.board(rail));
            g.player.pitch = 1.;
            g.player.yaw = libm::atan2f(-fx as f32, fz as f32);
            let mut host = Host::default();
            let mut spots = Vec::new();
            for i in 0..SEATS {
                let mut link = Client::default();
                let mut view = Game::new(Terrain::islands(7));
                let mut installed = false;
                for _ in 0..4 {
                    let reply = host
                        .reply(&mut g, i, &link.request(Input::default()))
                        .unwrap();
                    if link.accept(&mut view, &reply).unwrap() {
                        installed = true;
                        break;
                    }
                }
                assert!(installed);
                let at = view.player.xyz();
                let [x, y, z] = core::array::from_fn(|k| at[k] - g.player.xyz()[k]);
                assert!(x * fx + z * fz < 0 && x * fz - z * fx != 0 && y > 0);
                assert!(!spots.contains(&at));
                spots.push(at);
                let [a, b, c] = view.player.direction();
                let dist =
                    libm::sqrtf((x * x + z * z) as f32 + (y as f32 + 0.6) * (y as f32 + 0.6));
                assert!((-a * x as f32 - b * (y as f32 + 0.6) - c * z as f32) / dist > 0.92);
                assert_eq!(view.visitors[0], g.player.xyz());
                assert_eq!(shared_state(&g), shared_state(&view));
            }
        }
    }

    #[test]
    fn riding_arrival_checks_tall_obstacles_and_other_visitors() {
        use crate::rail::{CART, RAIL};
        let mut g = Game::new(Terrain::islands(7));
        let rail = [1, 80, 2];
        assert!(g.modify(rail, RAIL));
        g.bag.facing = 1;
        assert!(g.launch_cart(rail, CART));
        assert!(g.board(rail));
        assert_eq!(arrival(&g, 0).xyz(), [-5, 86, 4]);
        g.visitors.push([-5, 84, 4]);
        assert!(g.modify([-5, 86, 4], 3));
        assert!(g.modify([-5, 87, 4], 3));
        // Check the other side, then the existing fallback in the host's chunk.
        assert_eq!(arrival(&g, 0).xyz(), [-5, 86, 0]);
        for y in [83, 85, 87] {
            assert!(g.modify([-5, y, 0], 3));
        }
        assert_eq!(arrival(&g, 0).xyz(), [3, 83, 2]);
    }

    #[test]
    fn trailing_guest_reenters_beside_the_track_not_in_the_driver_seat() {
        use crate::rail::{CART, RAIL};
        let mut g = Game::new(Terrain::islands(7));
        for x in 47..=50 {
            assert!(g.modify([x, 80, 1], RAIL));
        }
        g.bag.facing = 1;
        assert!(g.launch_cart([47, 80, 1], CART));
        assert!(g.board([47, 80, 1]));
        let mut host = Host::default();
        let mut link = Client::default();
        host.reply(&mut g, 0, &link.request(Input::default()))
            .unwrap();
        let seat = &mut host.seats[0];
        let visitor = seat.visitor.as_mut().unwrap();
        visitor.player.base = [0, 0];
        visitor.player.pos = [1.5, 83., 1.5];
        visitor.player.yaw = 0.;
        visitor.player.pitch = 0.;
        visitor.building = true;
        let target = [1, 84, -2];
        assert!(g.modify(target, 3));
        let world = crate::play::Local {
            terrain: g.terrain,
            tile: &g.tile,
            edits: &g.edits,
            origin: g.origin,
        };
        let hit = crate::edit::ray(&world, visitor.player).unwrap();
        assert_eq!(hit.cell, target);
        seat.sent_view = BuildView::at(&g, Some(hit));
        seat.confirmed = Some((seat.revision, seat.sent_view));
        seat.input.keys = L;
        assert!(crate::dynamics::awake(visitor.player.base, g.player.base));
        g.ticks = 5;
        host.tick(&mut g, Input::default());
        assert_eq!(g.player.xyz(), [48, 81, 1]);
        assert_eq!(g.block(target), 3);
        let seat = &host.seats[0];
        let guest = seat.visitor.as_ref().unwrap().player;
        assert_eq!(guest.mode, crate::simulation::Mode::Fly);
        assert_ne!(guest.xyz(), g.player.xyz());
        assert!(!guest.overlaps(g.rider().unwrap().cell));
        assert_eq!(g.visitors.as_slice(), &[guest.xyz()]);
        assert!(seat.confirmed.is_none() && seat.sent_view == BuildView::Remote(None));
        assert!(crate::dynamics::awake(guest.base, g.player.base));
    }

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
    fn an_empty_chest_requires_a_new_guest_view_before_supply_or_removal() {
        use crate::{depot::CHEST, simulation::Mode};
        for key in [UP, L] {
            let mut g = Game::new(Terrain::classic(7));
            g.player.switch(Mode::Fly);
            g.player.pos = [6.5, 80., 9.5];
            g.player.yaw = 0.;
            g.player.pitch = 0.;
            let chest = [8, 83, 4];
            assert!(g.modify(chest, CHEST));
            assert!(g.deposit(chest, 6, 24));
            let mut host = Host::default();
            let mut link = Client::default();
            let mut view = Game::new(g.terrain);
            for button in [DOWN, 0, 0] {
                let packet = link.request(Input {
                    keys: button,
                    ..Default::default()
                });
                let reply = host.reply(&mut g, 0, &packet).unwrap();
                assert_eq!(link.accept(&mut view, &reply), Ok(true));
                host.tick(&mut g, Input::default());
            }
            assert_eq!(view.hit.unwrap().cell, chest);
            assert_eq!(view.sim.node(chest).unwrap().count, 24);
            // The host extracts everything before the guest's press arrives.
            assert!(g.interact(chest));
            let packet = link.request(Input {
                keys: key,
                ..Default::default()
            });
            let reply = host.reply(&mut g, 0, &packet).unwrap();
            host.tick(&mut g, Input::default());
            assert_eq!(g.block(chest), CHEST);
            assert_eq!(g.sim.node(chest).unwrap().count, 0);
            assert_eq!(g.bag.count(6), 24);
            assert_eq!(link.accept(&mut view, &reply), Ok(true));
            assert_eq!(view.sim.node(chest).unwrap().count, 0);
            for _ in 0..15 {
                let packet = link.request(Input {
                    keys: key,
                    ..Default::default()
                });
                let reply = host.reply(&mut g, 0, &packet).unwrap();
                assert_eq!(link.accept(&mut view, &reply), Ok(true));
                host.tick(&mut g, Input::default());
                assert_eq!(g.block(chest), CHEST);
                assert_eq!(g.sim.node(chest).unwrap().count, 0);
            }
            for button in [0, key] {
                let packet = link.request(Input {
                    keys: button,
                    ..Default::default()
                });
                let reply = host.reply(&mut g, 0, &packet).unwrap();
                assert_eq!(link.accept(&mut view, &reply), Ok(true));
                host.tick(&mut g, Input::default());
            }
            if key == L {
                assert_eq!(g.block(chest), 0);
            } else {
                assert_eq!(g.sim.node(chest).unwrap().count, 1);
            }
            assert_eq!(g.bag.count(6), 24);
        }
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
    fn a_guest_opening_a_wall_updates_the_host_outline_without_retargeting_input() {
        let mut g = Game::new(Terrain::classic(7));
        g.player.switch(crate::simulation::Mode::Fly);
        g.player.pos = [6.5, 80., 9.5];
        g.player.yaw = 0.;
        g.player.pitch = 0.;
        let front = [8, 83, 4];
        let rear = [8, 83, 3];
        assert!(g.modify(front, 3) && g.modify(rear, 2));
        let mut host = Host::default();
        let mut link = Client::default();
        let mut client = Game::new(g.terrain);
        let pad = |keys| Input {
            keys,
            ..Default::default()
        };
        for key in [DOWN, 0, 0] {
            let reply = host.reply(&mut g, 0, &link.request(pad(key))).unwrap();
            assert!(link.accept(&mut client, &reply).unwrap());
            host.tick(&mut g, pad(0));
        }
        assert_eq!(client.hit.unwrap().cell, front);
        g.player.pos = [8.5, 82., 7.5];
        g.building = true;
        host.tick(&mut g, pad(0));
        assert_eq!(g.hit.unwrap().cell, front);
        let reply = host.reply(&mut g, 0, &link.request(pad(L))).unwrap();
        assert!(link.accept(&mut client, &reply).unwrap());
        host.tick(&mut g, pad(0));
        assert_eq!(g.block(front), 0);
        assert_eq!(g.hit.unwrap().cell, rear);
        host.tick(&mut g, pad(L));
        assert_eq!(g.block(rear), 2);
        assert_eq!(host.building_counts(&g), [0, 1, 0, 0]);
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
    fn tail_encoding_covers_insertions_shrinks_and_run_boundaries() {
        for n in [
            0,
            1,
            2,
            3,
            17,
            919,
            920,
            921,
            RUN - 1,
            RUN,
            RUN + 1,
            2 * RUN + 7,
        ] {
            let base: Vec<u8> = (0..n).map(|i| i as u8).collect();
            for m in [n / 2, n, n + 8] {
                for step in [1, 2, 9, 251, usize::MAX] {
                    let mut next = base.clone();
                    next.resize(m, 57);
                    for b in next.iter_mut().step_by(step) {
                        *b ^= 1;
                    }
                    let mut data = alloc::vec![13, 23];
                    if pack(&base, &next, &mut data) {
                        assert!(data.len() - 2 < next.len());
                        let mut full = alloc::vec![7];
                        unpack(&base, &data[2..], &mut full).unwrap();
                        assert_eq!(full[0], 7);
                        assert_eq!(&full[1..], next);
                    } else {
                        assert_eq!(data, [13, 23]);
                    }
                }
            }
        }
    }
    #[test]
    fn reject_impossible_runs_and_oversize_output() {
        for bad in [
            &[0u8][..],
            &[0, 0],
            &[0, 128],
            &[3, 0],
            &[2, 128, 1],
            &[1, 128, 0, 2, 0],
        ] {
            assert_eq!(unpack(&[1, 2], bad, &mut Vec::new()), Err(Error::Invalid));
        }
        let mut full = alloc::vec![0;save::MAX_BYTES - 1];
        assert_eq!(unpack(&[1, 2], &[2, 0], &mut full), Err(Error::Invalid));
        assert_eq!(full.len(), save::MAX_BYTES - 1);
    }
    #[test]
    fn reconnect_to_a_classic_host_ignores_previous_packed_replies() {
        let t = Terrain::islands(7);
        let mut g = Game::new(t);
        let mut view = Game::new(t);
        let mut host = Host::packed(false);
        let mut client = Client::packed();
        let pad = Input::default();
        let raw = host.reply(&mut g, 0, &client.request(pad)).unwrap();
        assert_eq!(client.accept(&mut view, &raw), Ok(true));
        host.tick(&mut g, pad);
        let late = host.reply(&mut g, 0, &client.request(pad)).unwrap();
        assert_eq!(&late[..4], b"FCN2");
        client.reconnect_classic();
        let request = client.request(pad);
        assert_eq!(&request[..4], b"FCN1");
        assert_eq!(&request[4..8], &3u32.to_le_bytes());
        assert_eq!(&request[8..14], &[0; 6]);
        assert_eq!(client.accept(&mut view, &late), Err(Error::Invalid));
        assert_eq!(client.accept(&mut view, &raw), Ok(false));
        let mut classic = Host::default();
        let fresh = classic.reply(&mut g, 0, &request).unwrap();
        assert_eq!(client.accept(&mut view, &fresh), Ok(true));
        assert_eq!(shared_state(&view), shared_state(&g));
    }
    #[test]
    fn packing_is_per_seat_and_requires_a_valid_base() {
        let t = Terrain::islands(7);
        let mut host = Host::packed(false);
        let mut g = Game::new(t);
        for i in 0..45 {
            assert!(g.modify([i, 87, 2], CLOCK));
        }
        let mut a = Client::packed();
        let mut b = Client::default();
        let mut view = Game::new(t);
        let mut other = Game::new(t);
        for (id, client, world) in [(0, &mut a, &mut view), (1, &mut b, &mut other)] {
            loop {
                let page = host
                    .reply(&mut g, id, &client.request(Input::default()))
                    .unwrap();
                assert_eq!(&page[..4], b"FCN1");
                if client.accept(world, &page).unwrap() {
                    break;
                }
            }
        }
        host.tick(&mut g, Input::default());
        let before = save::encode(&view, 0);
        let mut small = host.reply(&mut g, 0, &a.request(Input::default())).unwrap();
        let raw = host.reply(&mut g, 1, &b.request(Input::default())).unwrap();
        assert_eq!(&small[..4], b"FCN2");
        assert_eq!(&raw[..4], b"FCN1");
        assert!(small.len() < raw.len());
        assert_eq!(b.accept(&mut other, &small), Err(Error::Invalid));
        *small.last_mut().unwrap() ^= 1;
        assert_eq!(a.accept(&mut view, &small), Err(Error::Invalid));
        assert_eq!(save::encode(&view, 0), before);
        assert_eq!(a.revision, 0);
        loop {
            let page = host.reply(&mut g, 0, &a.request(Input::default())).unwrap();
            assert_eq!(&page[..4], b"FCN1");
            if a.accept(&mut view, &page).unwrap() {
                break;
            }
        }
        assert_eq!(shared_state(&view), shared_state(&g));
    }

    #[test]
    fn large_snapshots_can_wait_without_losing_input_or_retries() {
        let t = Terrain::islands(7);
        let mut g = Game::new(t);
        for i in 0..100 {
            assert!(g.modify([i, 87, 2], CLOCK));
        }
        let mut view = Game::new(t);
        let mut link = Client::packed();
        let mut host = Host::default();
        assert!(host
            .reply(&mut g, 0, &link.request(Input::default()))
            .is_none());
        assert!(!host.active(0));
        host = Host::packed(true);
        loop {
            let page = host
                .reply(&mut g, 0, &link.request(Input::default()))
                .unwrap();
            if link.accept(&mut view, &page).unwrap() {
                break;
            }
        }
        let key = Input {
            keys: DOWN,
            ..Input::default()
        };
        assert!(host.reply(&mut g, 0, &link.request(key)).is_none());
        for _ in 0..10 {
            host.tick(&mut g, Input::default());
        }
        let page = host
            .reply(&mut g, 0, &link.request(Input::default()))
            .unwrap();
        assert_eq!(&page[..4], b"FCN2");
        let retry = host
            .reply(&mut g, 0, &link.request(Input::default()))
            .unwrap();
        assert_eq!(&page[8..], &retry[8..]);
        assert!(link.accept(&mut view, &retry).unwrap());
        assert!(view.building);
        assert_eq!(view.ticks, 10);
        assert!(host
            .reply(&mut g, 0, &link.request(Input::default()))
            .is_none());
        link.reconnect();
        let first = host
            .reply(&mut g, 0, &link.request(Input::default()))
            .unwrap();
        assert_eq!(&first[..4], b"FCN1");
        assert!(!link.accept(&mut view, &first).unwrap());
    }

    #[test]
    fn partial_pages_must_agree_on_format_and_total_size() {
        let t = Terrain::islands(7);
        let mut g = Game::new(t);
        let mut view = Game::new(t);
        let mut link = Client::packed();
        let mut host = Host::packed(false);
        let first = host
            .reply(&mut g, 0, &link.request(Input::default()))
            .unwrap();
        assert!(link.accept(&mut view, &first).unwrap());
        let before = save::encode(&view, 0);
        for i in 0..250 {
            assert!(g.modify([i, 87, 2], 3));
        }
        let first = host
            .reply(&mut g, 0, &link.request(Input::default()))
            .unwrap();
        assert!(!link.accept(&mut view, &first).unwrap());
        let mut next = host
            .reply(&mut g, 0, &link.request(Input::default()))
            .unwrap();
        next[14] ^= 1;
        assert_eq!(link.accept(&mut view, &next), Err(Error::Invalid));
        next[14] ^= 1;
        next[3] ^= 3;
        assert_eq!(link.accept(&mut view, &next), Err(Error::Invalid));
        assert_eq!(save::encode(&view, 0), before);
    }

    #[test]
    fn only_a_complete_initial_load_can_replace_all_pending_edits() {
        let mut host = Host::packed(false);
        let t = Terrain::islands(7);
        let mut g = Game::new(t);
        for i in -128..128 {
            assert!(g.modify([i, 83, 1], 3));
        }
        let mut view = Game::new(t);
        assert!(view.modify([-1, 80, 3], 4));
        let before = save::encode(&view, 1);
        let dirty = view.pending.clone();
        let mut client = Client::packed();
        let mut failed_once = false;
        loop {
            let mut page = host
                .reply(&mut g, 0, &client.request(Input::default()))
                .unwrap();
            if page.len() < 18 + PAGE && !failed_once {
                *page.last_mut().unwrap() ^= 1;
                assert_eq!(
                    client.accept_before_preload(&mut view, &page),
                    Err(Error::Invalid)
                );
                failed_once = true;
            } else if client.accept_before_preload(&mut view, &page).unwrap() {
                break;
            }
            assert_eq!(save::encode(&view, 1), before);
            assert_eq!(view.pending, dirty);
        }
        assert!(failed_once && view.pending.is_empty());
        assert_eq!(shared_state(&g), shared_state(&view));
        assert!(g.modify([-1, 83, 1], crate::light::PEARL));
        host.tick(&mut g, Input::default());
        let page = host
            .reply(&mut g, 0, &client.request(Input::default()))
            .unwrap();
        assert_eq!(
            client.accept_before_preload(&mut view, &page),
            Err(Error::Invalid)
        );
        assert!(client.accept(&mut view, &page).unwrap());
        assert!(!view.pending.is_empty());
        assert_eq!(shared_state(&g), shared_state(&view));
    }

    #[test]
    fn trimmed_changes_match_all_cell_lookups_including_existing_dirty_regions() {
        fn rebuild(g: &mut Game, prev: &edit::Edits) {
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
        }
        let t = Terrain::islands(7);
        let mut guest = Game::new(t);
        let mut edits = edit::Edits::default();
        for i in -64..64 {
            assert!(edits.set(
                t,
                [i, 80, i.rem_euclid(9)],
                if i % 7 == 0 { crate::light::PEARL } else { 3 }
            ));
        }
        for i in 0..=128 {
            for kind in 0..5 {
                let mut next = edits.clone();
                let p = [i - 64, 80, (i - 64i32).rem_euclid(9)];
                match kind {
                    0 => {}
                    1 => {
                        next.set(t, p, crate::light::PEARL);
                    }
                    2 => {
                        next.set(t, p, t.block(p[0], p[1], p[2]));
                    }
                    3 => {
                        next.set(t, [p[0], 81, p[2]], 4);
                    }
                    _ => {
                        next.0.truncate(i as usize);
                        next.set(t, [-1, 80, -16], 2);
                        next.set(t, [64, 80, 16], 4);
                    }
                }
                for (prev, new) in [(&edits, &next), (&next, &edits)] {
                    guest.edits.clone_from(new);
                    let baseline = alloc::vec![([-7, 1], 3)];
                    guest.pending = baseline.clone();
                    rebuild(&mut guest, prev);
                    let expected = core::mem::replace(&mut guest.pending, baseline);
                    mark_changes(&mut guest, prev);
                    assert_eq!(guest.pending, expected, "cell={i} case={kind}");
                }
            }
        }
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

#[cfg(test)]
mod precise {
    use super::*;
    use crate::{edit::Hit, life::Placement, terrain::Terrain};

    fn snapshot(host: &mut Host, g: &mut Game, link: &mut Client, world: &mut Game) {
        for _ in 0..64 {
            let p = host.reply(g, 0, &link.request(Input::default())).unwrap();
            if link.accept(world, &p).unwrap() {
                return;
            }
        }
        panic!("guest snapshot did not finish");
    }

    #[test]
    fn guest_outline_must_reject_a_block_crossing_the_host_shoulder() {
        let t = Terrain::islands(7);
        let mut g = Game::new(t);
        g.player = Player::on_ground([-1, -1], [15.9, 81.52, 15.9]);
        let mut host = Host::default();
        let mut link = Client::default().with_bounds();
        let mut view = Game::new(t);
        snapshot(&mut host, &mut g, &mut link, &mut view);
        let hit = Hit {
            cell: [0, 82, 0],
            adjacent: [0, 83, 0],
        };
        assert!(g.player.overlaps(hit.adjacent));
        assert!(!view.player.overlaps(hit.adjacent));
        assert!(matches!(view.placement(hit, 3), Placement::Blocked));
    }
    #[test]
    fn body_code_round_trips_at_both_sides_of_an_island_boundary() {
        let offsets = [0., 0.1, 0.285, 0.5, 0.91, 15.99];
        for x in offsets {
            for z in offsets {
                for y in [81., 81.25, 81.99, 81.99995] {
                    let p = Player::on_ground([-1, 1], [x, y, z]);
                    let bounds = p.bounds(p.pos);
                    assert_eq!(
                        unpack_body(p.xyz(), pack_body(p.xyz(), bounds)).unwrap(),
                        bounds
                    );
                }
            }
        }
    }

    #[test]
    fn old_and_new_guests_can_share_a_room_and_fall_back_on_reconnect() {
        for team in [false, true] {
            let t = Terrain::islands(7);
            let mut g = Game::new(t);
            g.bag.creative = !team;
            let mut host = if team { Host::team() } else { Host::default() };
            let make = || {
                if team {
                    Client::team()
                } else {
                    Client::default()
                }
            };
            let mut old = make();
            let mut view = Game::new(t);
            for _ in 0..64 {
                let reply = host
                    .reply(&mut g, 1, &old.request(Input::default()))
                    .unwrap();
                assert!(reply.starts_with(if team { b"FCT1" } else { b"FCN1" }));
                if old.accept(&mut view, &reply).unwrap() {
                    break;
                }
            }
            assert_eq!(view.visitors.len(), 1);
            assert!(view.peer_bounds.is_empty());
            let mut link = make().with_bounds();
            snapshot(&mut host, &mut g, &mut link, &mut view);
            let other = host.seats[1].visitor.as_ref().unwrap().player;
            assert_eq!(
                view.peer_bounds,
                [g.player.bounds(g.player.pos), other.bounds(other.pos)]
            );
            let bytes = host.state(0).unwrap().to_vec();
            link.reconnect_classic();
            snapshot(&mut host, &mut g, &mut link, &mut view);
            assert_eq!(view.visitors.len(), 2);
            assert!(view.peer_bounds.is_empty());
            assert!(!host.seats[0].precise);
            assert_eq!(bytes.len(), host.state(0).unwrap().len());
        }
    }

    #[test]
    fn invalid_body_never_replaces_the_displayed_view() {
        for code in [0xc0, 3, 12, 16] {
            let t = Terrain::islands(7);
            let mut g = Game::new(t);
            let mut host = Host::default();
            let mut link = Client::default().with_bounds();
            let mut view = Game::new(t);
            snapshot(&mut host, &mut g, &mut link, &mut view);
            let before = view.peer_bounds.clone();
            let cells = view.visitors.clone();
            g.player.pos[0] += 1.;
            let mut rejected = false;
            for i in 0..64 {
                let mut reply = host
                    .reply(&mut g, 0, &link.request(Input::default()))
                    .unwrap();
                if i == 0 {
                    assert_eq!(reply[20], 1);
                    reply[18 + 3 + 12] = code;
                }
                match link.accept(&mut view, &reply) {
                    Ok(false) => (),
                    Ok(true) => panic!("accepted bad body"),
                    Err(_) => {
                        rejected = true;
                        break;
                    }
                }
            }
            assert!(rejected && link.revision == 0);
            assert_eq!(view.peer_bounds, before);
            assert_eq!(view.visitors, cells);
            snapshot(&mut host, &mut g, &mut link, &mut view);
            assert_eq!(view.visitors, [g.player.xyz()]);
        }
    }

    #[test]
    fn never_switch_body_layout_between_pages() {
        let t = Terrain::islands(7);
        let mut g = Game::new(t);
        for i in 0..150 {
            assert!(g.modify([i, 90, 12], 3));
        }
        let mut host = Host::default();
        let mut link = Client::default().with_bounds();
        let mut view = Game::new(t);
        let first = host
            .reply(&mut g, 0, &link.request(Input::default()))
            .unwrap();
        assert!(!link.accept(&mut view, &first).unwrap());
        let mut next = link.request(Input::default());
        assert_eq!(next[12], 1);
        next[..4].copy_from_slice(b"FCN1");
        assert!(host.reply(&mut g, 0, &next).is_none());
        next[12] = 0;
        next[8] = 1;
        assert!(host.reply(&mut g, 0, &next).is_none());
        assert!(view.peer_bounds.is_empty());
        snapshot(&mut host, &mut g, &mut link, &mut view);
        assert_eq!(view.peer_bounds, [g.player.bounds(g.player.pos)]);
        assert_eq!(view.edits.0.len(), 150);
    }
}
