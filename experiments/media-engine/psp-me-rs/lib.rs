//! Jobs move into the queue. A discarded reply can reclaim storage, never geometry.
#![cfg_attr(target_os = "psp", no_std)]
extern crate alloc;
#[cfg(not(target_os = "psp"))]
pub mod host;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct Ticket {
    pub generation: u32,
    pub id: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Cancelled,
    Obsolete,
    Timeout,
    Invalid,
    Overflow,
    Fault,
}
pub trait Job {
    fn execute(&mut self) -> Result<(), Error>;
}
pub struct Reply<T> {
    pub ticket: Ticket,
    pub buffer: T,
    pub status: Result<(), Error>,
}
pub trait Backend<T> {
    /// On backpressure return the original buffer, still exclusively owned.
    fn start(&mut self, ticket: Ticket, buffer: T) -> Result<(), T>;
    fn poll(&mut self) -> Option<Reply<T>>;
    /// Called only after all acknowledged jobs have been drained.
    fn stop(&mut self) -> bool;
}
pub struct Cpu<T>(Option<Reply<T>>);
impl<T> Default for Cpu<T> {
    fn default() -> Self {
        Self(None)
    }
}
impl<T: Job> Backend<T> for Cpu<T> {
    fn start(&mut self, ticket: Ticket, mut buffer: T) -> Result<(), T> {
        if self.0.is_some() {
            return Err(buffer);
        }
        let status = buffer.execute();
        self.0 = Some(Reply {
            ticket,
            buffer,
            status,
        });
        Ok(())
    }
    fn poll(&mut self) -> Option<Reply<T>> {
        self.0.take()
    }
    fn stop(&mut self) -> bool {
        self.0.is_none()
    }
}
struct Slot<T> {
    ticket: Ticket,
    deadline: u64,
    // None while the worker owns it. Never recycle on a deadline alone.
    pending: Option<T>,
    discard: Option<Error>,
}
pub struct Queue<T, B, const N: usize> {
    backend: B,
    slots: [Option<Slot<T>>; N],
    generation: u32,
    id: u32,
    closed: bool,
}
impl<T, B: Backend<T>, const N: usize> Queue<T, B, N> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            slots: core::array::from_fn(|_| None),
            generation: 1,
            id: 0,
            closed: false,
        }
    }
    /// Keep ticket IDs distinct across a confirmed shutdown. Never migrate live pointers.
    pub fn into_cpu(mut self) -> Result<Queue<T, Cpu<T>, N>, Self>
    where
        T: Job,
    {
        if !self.stop() {
            return Err(self);
        }
        let mut cpu = Queue::new(Cpu::default());
        cpu.generation = self.generation;
        cpu.id = self.id;
        Ok(cpu)
    }
    pub fn active(&self) -> usize {
        self.slots.iter().flatten().count()
    }
    pub fn submit(&mut self, buffer: T, deadline: u64) -> Result<Ticket, T> {
        if self.closed {
            return Err(buffer);
        }
        let Some(cell) = self.slots.iter_mut().find(|c| c.is_none()) else {
            return Err(buffer);
        };
        let Some(id) = self.id.checked_add(1).filter(|id| *id < u32::MAX) else {
            return Err(buffer);
        };
        self.id = id;
        let ticket = Ticket {
            generation: self.generation,
            id,
        };
        *cell = Some(Slot {
            ticket,
            deadline,
            pending: Some(buffer),
            discard: None,
        });
        Ok(ticket)
    }
    pub fn cancel(&mut self, ticket: Ticket) -> bool {
        if let Some(s) = self.slots.iter_mut().flatten().find(|s| s.ticket == ticket) {
            s.discard = Some(Error::Cancelled);
            true
        } else {
            false
        }
    }
    pub fn change_world(&mut self) {
        self.generation = self
            .generation
            .checked_add(1)
            .expect("generation exhausted");
        for s in self.slots.iter_mut().flatten() {
            s.discard = Some(Error::Obsolete);
        }
    }
    pub fn discarded(&self, ticket: Ticket) -> Option<Error> {
        self.slots
            .iter()
            .flatten()
            .find(|s| s.ticket == ticket)?
            .discard
    }
    /// Nonblocking except for the inline CPU backend. Time is supplied by the caller.
    pub fn poll(&mut self, now: u64) -> Option<Reply<T>> {
        for cell in &mut self.slots {
            let Some(s) = cell else { continue };
            if now >= s.deadline {
                s.discard.get_or_insert(Error::Timeout);
            }
            if let (Some(err), Some(_)) = (s.discard, &s.pending) {
                let s = cell.take().unwrap();
                return Some(Reply {
                    ticket: s.ticket,
                    buffer: s.pending.unwrap(),
                    status: Err(err),
                });
            }
        }
        let mut ready = self.backend.poll();
        if let Some(reply) = &mut ready {
            let cell = self
                .slots
                .iter_mut()
                .find(|c| {
                    c.as_ref()
                        .is_some_and(|s| s.ticket == reply.ticket && s.pending.is_none())
                })
                .expect("unexpected reply");
            if let Some(reason) = cell.take().unwrap().discard {
                reply.status = Err(reason);
            }
        }
        // Oldest first even if a lower slot has just been recycled.
        while let Some(s) = self
            .slots
            .iter_mut()
            .flatten()
            .filter(|s| s.pending.is_some())
            .min_by_key(|s| s.ticket)
        {
            if let Err(buffer) = self.backend.start(s.ticket, s.pending.take().unwrap()) {
                s.pending = Some(buffer);
                break;
            }
        }
        ready
    }
    /// Reject new jobs and drain existing ones with poll until stop returns true.
    pub fn stop(&mut self) -> bool {
        self.closed = true;
        self.active() == 0 && self.backend.stop()
    }
}

#[path = "../me-worker/mod.rs"]
pub mod worker;

impl<T: Job> Job for alloc::boxed::Box<T> {
    fn execute(&mut self) -> Result<(), Error> {
        (**self).execute()
    }
}
pub mod trace;

#[cfg(feature = "game")]
pub mod game;
