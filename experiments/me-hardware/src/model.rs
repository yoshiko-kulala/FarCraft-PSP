//! PC only. No background threads or device addresses. Explicit SC, RAM and ME images.
//! Quarantine lasts for the lifetime of this simulated machine, including reinitialization.
use super::*;
use core::sync::atomic::{AtomicU32, Ordering};
use farcraft::render::Work;

// A second controller (notably the fallback) must never accept the same token.
static NEXT: AtomicU32 = AtomicU32::new(0);
fn session(counter: &AtomicU32) -> Result<u32, Error> {
    counter
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
        .map(|n| n + 1)
        .map_err(|_| Error::Exhausted)
}
use std::{boxed::Box, vec::Vec};

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum State {
    Disabled,
    Initializing,
    Ready,
    Running,
    Draining,
    Stopping,
    Stopped,
    Faulted,
    Quarantined,
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Fault {
    None,
    SkipScWriteback,
    SkipMeInvalidate,
    SkipMeWriteback,
    SkipScInvalidate,
    EarlyDone,
    DelayedWrite,
    Concurrent,
    FalseSharing,
    BadDescriptor,
    BadLength,
    BadGuard,
    WrongGeneration,
    CorruptData,
    NoBarrier,
    LostReply,
    GeWriteback,
}
#[derive(Debug, Default, Copy, Clone)]
pub struct Stats {
    pub submitted: u64,
    pub retired: u64,
    pub cancelled: u64,
    pub published: u64,
    pub fallback: u64,
    pub fenced: u64,
    pub dropped: u64,
    pub faults: u64,
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum Owner {
    Free,
    Worker,
    Returned,
    Graphics,
}
struct Slot {
    sc: Box<Wire>,
    ram: Box<Wire>,
    me: Box<Wire>,
    token: Option<Token>,
    fingerprint: u32,
    owner: Owner,
    cancel: bool,
    fault: Fault,
}
impl Slot {
    fn new() -> Self {
        Self {
            sc: Box::new(Wire::empty()),
            ram: Box::new(Wire::empty()),
            me: Box::new(Wire::empty()),
            token: None,
            fingerprint: 0,
            owner: Owner::Free,
            cancel: false,
            fault: Fault::None,
        }
    }
    fn release(&mut self) {
        self.owner = Owner::Free;
        self.token = None;
    }
    fn step(&mut self) -> Result<(), Error> {
        use Fault::*;
        let f = self.fault;
        match f {
            Concurrent | FalseSharing => return Err(Error::Ownership),
            NoBarrier => return Err(Error::Order),
            LostReply => return Ok(()),
            _ => {}
        }
        if f != SkipScWriteback {
            self.ram.request = self.sc.request;
            self.ram.input = self.sc.input;
            self.ram.done = [0; 16];
            self.ram.guard = self.sc.guard;
        }
        if f == BadDescriptor {
            self.ram.request[12] = u32::MAX;
        }
        if f != SkipMeInvalidate {
            self.me.request = self.ram.request;
            self.me.input = self.ram.input;
            self.me.guard = self.ram.guard;
            self.me.done = self.ram.done;
        }
        // Simulator knows which transfer should have occurred, independently of worker data.
        if self.me.request != self.sc.request || self.me.input != self.sc.input {
            return Err(Error::Descriptor);
        }
        compute(&mut self.me)?;
        let n = self.me.response[6] as usize;
        if f == EarlyDone || f == DelayedWrite {
            self.ram.done = self.me.done;
            return Err(Error::Order);
        }
        if f != SkipMeWriteback {
            self.ram.response = self.me.response;
            self.ram.output[..n].copy_from_slice(&self.me.output[..n]);
            self.ram.guard = self.me.guard;
        }
        self.ram.done = self.me.done;
        match f {
            BadLength => self.ram.response[6] = MAX as u32 + 1,
            BadGuard => self.ram.guard[0] ^= 1,
            WrongGeneration => self.ram.response[1] ^= 1,
            CorruptData => self.ram.output[0] ^= 1,
            _ => {}
        }
        self.owner = Owner::Returned;
        Ok(())
    }
    fn acquire(&mut self, t: Token) -> Result<(), Error> {
        self.sc.done = self.ram.done;
        if self.fault != Fault::SkipScInvalidate {
            self.sc.response = self.ram.response;
            self.sc.guard = self.ram.guard;
            let n = self.sc.response[6] as usize;
            if n > MAX {
                return Err(Error::Overflow);
            }
            self.sc.output[..n].copy_from_slice(&self.ram.output[..n]);
        }
        self.sc.read(t, self.fingerprint)?;
        if self.fault == Fault::GeWriteback {
            return Err(Error::Order);
        }
        Ok(())
    }
}
fn compute(w: &mut Wire) -> Result<(), Error> {
    if w.request[5] != 4 {
        return w.execute();
    }
    w.check()?;
    let h = w.request;
    let edited = h[9] != 0;
    let mut work = Work::default();
    work.mesh.vertices.reserve_exact(MAX / 8);
    work.tile
        .generate(Terrain::islands(h[6]), h[7] as i32 * 16, h[8] as i32 * 16);
    let top = work.tile.max_height().max(if edited { 32 } else { 0 });
    for y in (0..=top).step_by(16) {
        work.tile.fill(&mut work.section, y);
        if edited && (-1..=16).contains(&(32 - y)) {
            work.section.set(8, 32 - y, 8, 15);
        }
        if !work.mesh.append_fixed(&work.section, y, MAX / 32) {
            return Err(Error::Overflow);
        }
    }
    let v = &mut work.mesh.vertices;
    if !edited {
        farcraft::light::skylight(&work.tile, v)
    }
    for (p, b) in v.iter().zip(w.output.chunks_exact_mut(8)) {
        b[..2].copy_from_slice(&p.uv);
        b[2..4].copy_from_slice(&p.color.to_le_bytes());
        b[4..7].copy_from_slice(&p.xyz.map(|i| i as u8));
        b[7] = p.pad;
    }
    w.finish(v.len() * 8)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Cpu,
    Mock,
    DisabledHardware,
}
pub struct Controller {
    kind: Kind,
    state: State,
    slots: Vec<Slot>,
    epoch: u32,
    id: u32,
    world: u32,
    edit: u32,
    stats: Stats,
    stop_ack: bool,
}
pub struct HardwareMeBackend;
pub struct HostMockBackend;
pub struct CpuBackend;
impl HardwareMeBackend {
    pub fn disabled() -> Controller {
        Controller::new(Kind::DisabledHardware, 0)
    }
}
impl CpuBackend {
    pub fn create() -> Controller {
        Controller::new(Kind::Cpu, SLOTS)
    }
}
impl HostMockBackend {
    pub fn create(count: usize) -> Result<Controller, Error> {
        if !(1..=SLOTS).contains(&count) {
            return Err(Error::Range);
        }
        Ok(Controller::new(Kind::Mock, count))
    }
}
impl Controller {
    fn new(kind: Kind, n: usize) -> Self {
        Self {
            kind,
            state: State::Disabled,
            slots: (0..n).map(|_| Slot::new()).collect(),
            epoch: 0,
            id: 0,
            world: 1,
            edit: 0,
            stats: Stats::default(),
            stop_ack: false,
        }
    }
    pub fn capabilities(&self) -> (Kind, usize) {
        (self.kind, self.slots.len())
    }
    pub fn health(&self) -> State {
        self.state
    }
    pub fn statistics(&self) -> Stats {
        self.stats
    }
    pub fn pending(&self) -> usize {
        self.slots.iter().filter(|s| s.owner != Owner::Free).count()
    }
    pub fn safe_to_release(&self) -> bool {
        matches!(
            self.state,
            State::Stopped | State::Disabled | State::Faulted
        ) && self.pending() == 0
    }
    pub fn initialize(&mut self) -> Result<(), Error> {
        if self.kind == Kind::DisabledHardware {
            return Err(Error::Unavailable);
        }
        if !self.safe_to_release() {
            return Err(Error::State);
        }
        let epoch = session(&NEXT)?;
        self.state = State::Initializing;
        self.epoch = epoch;
        self.id = 0;
        self.stop_ack = false;
        self.state = State::Ready;
        Ok(())
    }
    pub fn fail_start(&mut self, possibly_started: bool) -> Result<(), Error> {
        if self.kind != Kind::Mock || !self.safe_to_release() {
            return Err(Error::State);
        }
        self.state = State::Initializing;
        self.stats.faults += 1;
        self.state = if possibly_started {
            State::Quarantined
        } else {
            State::Faulted
        };
        Err(Error::Unavailable)
    }
    pub fn fallback(&self) -> Result<Controller, Error> {
        if !self.safe_to_release() {
            return Err(Error::Ownership);
        }
        let mut cpu = CpuBackend::create();
        cpu.initialize()?;
        Ok(cpu)
    }
    pub fn change_world(&mut self) -> Result<(), Error> {
        self.active()?;
        self.world = self.world.checked_add(1).ok_or(Error::Exhausted)?;
        self.edit = 0;
        Ok(())
    }
    pub fn change_edit(&mut self) -> Result<(), Error> {
        self.active()?;
        self.edit = self.edit.checked_add(1).ok_or(Error::Exhausted)?;
        Ok(())
    }
    fn active(&self) -> Result<(), Error> {
        if !matches!(self.state, State::Ready | State::Running) {
            return Err(Error::State);
        }
        Ok(())
    }
    fn find(&self, t: Token, owner: Owner) -> Result<usize, Error> {
        if !matches!(self.state, State::Ready | State::Running | State::Draining) {
            return Err(Error::State);
        }
        let i = self
            .slots
            .iter()
            .position(|s| s.token == Some(t))
            .ok_or(Error::Stale)?;
        if self.slots[i].owner != owner {
            return Err(Error::Ownership);
        }
        Ok(i)
    }
    fn quarantine(&mut self, e: Error) -> Error {
        self.stats.faults += 1;
        self.state = State::Quarantined;
        e
    }
    pub fn timeout(&mut self) -> Result<(), Error> {
        if self.safe_to_release() || self.state == State::Quarantined {
            return Err(Error::State);
        }
        Err(self.quarantine(Error::Timeout))
    }
    pub fn submit(&mut self, task: Task) -> Result<Token, Error> {
        self.inject(task, Fault::None)
    }
    pub fn inject(&mut self, task: Task, fault: Fault) -> Result<Token, Error> {
        self.active()?;
        if self.kind != Kind::Mock && fault != Fault::None {
            return Err(Error::Unavailable);
        }
        let s = self
            .slots
            .iter_mut()
            .find(|s| s.owner == Owner::Free)
            .ok_or(Error::Full)?;
        let id = self.id.checked_add(1).ok_or(Error::Exhausted)?;
        let t = Token {
            epoch: self.epoch,
            id,
            world: self.world,
            edit: self.edit,
        };
        s.sc.prepare(t, task)?;
        self.id = id;
        s.fingerprint = s.sc.fingerprint();
        s.fault = fault;
        s.token = Some(t);
        s.cancel = false;
        s.owner = Owner::Worker;
        self.stats.submitted += 1;
        self.state = State::Running;
        if self.kind == Kind::Cpu {
            if let Err(e) = compute(&mut s.sc) {
                s.release();
                self.stats.retired += 1;
                self.stats.dropped += 1;
                self.refresh();
                return Err(e);
            }
            s.owner = Owner::Returned;
        }
        Ok(t)
    }
    pub fn step(&mut self, t: Token) -> Result<(), Error> {
        let i = self.find(t, Owner::Worker)?;
        self.slots[i].step().map_err(|e| self.quarantine(e))
    }
    pub fn cancel(&mut self, t: Token) -> Result<(), Error> {
        let i = self
            .find(t, Owner::Worker)
            .or_else(|_| self.find(t, Owner::Returned))?;
        let s = &mut self.slots[i];
        if s.cancel {
            return Err(Error::Stale);
        }
        s.cancel = true;
        self.stats.cancelled += 1;
        Ok(())
    }
    /// The winning CPU result lives separately. Keep the outstanding worker buffer pinned.
    pub fn cpu_won(&mut self, t: Token) -> Result<(), Error> {
        self.active()?;
        if self.kind != Kind::Mock || t.world != self.world || t.edit != self.edit {
            return Err(Error::Stale);
        }
        self.cancel(t)?;
        self.stats.fallback += 1;
        Ok(())
    }
    fn refresh(&mut self) {
        if self.state == State::Running && self.pending() == 0 {
            self.state = State::Ready
        }
    }
    /// True returns a GE lease. Even discarded replies must have a valid ownership transfer.
    pub fn poll(&mut self, t: Token) -> Result<bool, Error> {
        if self.find(t, Owner::Worker).is_ok() {
            return Err(Error::Pending);
        }
        let i = self.find(t, Owner::Returned)?;
        let s = &mut self.slots[i];
        let check = if self.kind == Kind::Mock {
            s.acquire(t)
        } else {
            s.sc.read(t, s.fingerprint).map(|_| ())
        };
        if let Err(e) = check {
            return Err(self.quarantine(e));
        }
        self.stats.retired += 1;
        if s.cancel || t.world != self.world || t.edit != self.edit {
            s.release();
            self.stats.dropped += 1;
            self.refresh();
            return Ok(false);
        }
        s.owner = Owner::Graphics;
        self.stats.published += 1;
        Ok(true)
    }
    pub fn vertices(&self, t: Token) -> Result<&[u8], Error> {
        let s = &self.slots[self.find(t, Owner::Graphics)?];
        if t.world != self.world || t.edit != self.edit {
            return Err(Error::Stale);
        }
        s.sc.read(t, s.fingerprint)
    }
    pub fn fence(&mut self, t: Token) -> Result<(), Error> {
        let i = self.find(t, Owner::Graphics)?;
        self.slots[i].release();
        self.stats.fenced += 1;
        self.refresh();
        Ok(())
    }
    pub fn drain(&mut self) -> Result<(), Error> {
        if self.state != State::Draining {
            self.active()?;
            self.state = State::Draining
        }
        if self.pending() != 0 {
            return Err(Error::Pending);
        }
        self.state = State::Stopping;
        Ok(())
    }
    pub fn acknowledge(
        &mut self,
        epoch: u32,
        worker_idle: bool,
        restored: bool,
    ) -> Result<(), Error> {
        if self.kind != Kind::Mock || self.state != State::Stopping {
            return Err(Error::State);
        }
        if epoch != self.epoch {
            return Err(Error::Stale);
        }
        if !worker_idle || !restored {
            return Err(self.quarantine(Error::Ownership));
        }
        self.stop_ack = true;
        Ok(())
    }
    pub fn epoch(&self) -> u32 {
        self.epoch
    }
    pub fn shutdown(&mut self) -> Result<(), Error> {
        if self.state == State::Stopped {
            return Ok(());
        }
        if self.state != State::Stopping {
            self.drain()?;
        }
        if self.kind != Kind::Cpu && !self.stop_ack {
            return Err(Error::Pending);
        }
        self.state = State::Stopped;
        Ok(())
    }
}
#[test]
fn counters_never_wrap() {
    let mut m = HostMockBackend::create(1).unwrap();
    m.initialize().unwrap();
    m.id = u32::MAX;
    assert_eq!(m.submit(Task::Integer(0)), Err(Error::Exhausted));
    m.world = u32::MAX;
    assert_eq!(m.change_world(), Err(Error::Exhausted));
    m.edit = u32::MAX;
    assert_eq!(m.change_edit(), Err(Error::Exhausted));
    let last = AtomicU32::new(u32::MAX - 1);
    assert_eq!(session(&last), Ok(u32::MAX));
    m.drain().unwrap();
    m.acknowledge(m.epoch(), true, true).unwrap();
    m.shutdown().unwrap();
    assert_eq!(session(&last), Err(Error::Exhausted))
}
