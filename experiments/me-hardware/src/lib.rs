//! Only value fields cross the boundary. No loader, physical address or system binding.
#![no_std]
#![forbid(unsafe_code)]
#[cfg(feature = "host")]
extern crate std;
#[cfg(feature = "host")]
pub mod model;

use core::mem::{align_of, offset_of, size_of};
use farcraft::{
    lod::{FarVertex, Horizon},
    terrain::{Terrain, LIMIT},
};

pub const MAX: usize = 65536;
pub const STRIDE: usize = 66048;
pub const SLOTS: usize = 4;
const MAGIC: u32 = 0x46434801;
const CANARY: u32 = 0xba5ecafe;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub epoch: u32,
    pub id: u32,
    pub world: u32,
    pub edit: u32,
}
impl Token {
    fn words(self) -> [u32; 4] {
        [self.epoch, self.id, self.world, self.edit]
    }
}
#[derive(Clone, Copy, Debug)]
pub enum Task {
    Integer(u32),
    Array([u32; 64]),
    Far {
        seed: u32,
        key: [i32; 2],
        step: u32,
    },
    Near {
        seed: u32,
        key: [i32; 2],
        edited: bool,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Alignment,
    Range,
    Descriptor,
    Overflow,
    Corrupt,
    Pending,
    Unavailable,
    State,
    Full,
    Stale,
    Ownership,
    Order,
    Timeout,
    Exhausted,
}

#[repr(C, align(64))]
#[derive(Clone)]
pub struct Wire {
    request: [u32; 16],
    input: [u32; 64],
    response: [u32; 16],
    output: [u8; MAX],
    guard: [u32; 16],
    done: [u32; 16],
}
const _: () = {
    assert!(size_of::<Wire>() == STRIDE && align_of::<Wire>() == 64);
    assert!(offset_of!(Wire, input) == 64 && offset_of!(Wire, response) == 320);
    assert!(offset_of!(Wire, output) == 384 && offset_of!(Wire, guard) == 65920);
    assert!(offset_of!(Wire, done) == 65984);
};
/// All offsets are relative to a separately reserved window. No alias conversion.
pub fn region(base: u32, bytes: u32, slot: usize) -> Result<core::ops::Range<u32>, Error> {
    if base % 64 != 0 {
        return Err(Error::Alignment);
    }
    if slot >= SLOTS {
        return Err(Error::Range);
    }
    let bound = base.checked_add(bytes).ok_or(Error::Range)?;
    let start = base
        .checked_add((slot * STRIDE) as u32)
        .ok_or(Error::Range)?;
    let end = start.checked_add(STRIDE as u32).ok_or(Error::Range)?;
    if end > bound {
        return Err(Error::Range);
    }
    Ok(start..end)
}
fn hash(bytes: impl Iterator<Item = u8>) -> u32 {
    bytes.fold(0x811c9dc5, |h, b| (h ^ b as u32).wrapping_mul(16777619))
}
fn words(a: &[u32]) -> u32 {
    hash(a.iter().flat_map(|v| v.to_le_bytes()))
}
impl Wire {
    pub const fn empty() -> Self {
        Self {
            request: [0; 16],
            input: [0; 64],
            response: [0; 16],
            output: [0; MAX],
            guard: [CANARY; 16],
            done: [0; 16],
        }
    }
    fn check(&self) -> Result<(), Error> {
        let h = &self.request;
        if h[0] != MAGIC
            || h[1] == 0
            || h[2] == 0
            || h[10..14] != [64, 256, 384, MAX as u32]
            || h[14] != words(&self.input)
            || h[15] != words(&h[..15])
            || self.guard != [CANARY; 16]
        {
            return Err(Error::Descriptor);
        }
        let scale = match (h[5], h[9]) {
            (1 | 2, 0) if h[6..9] == [0; 3] => return Ok(()),
            (3, 8 | 16) => 64,
            (4, 0 | 1) => 16,
            _ => return Err(Error::Descriptor),
        };
        if h[7..9]
            .iter()
            .any(|&v| (v as i32).unsigned_abs() > (LIMIT as u32 - 128) / scale)
        {
            return Err(Error::Range);
        }
        Ok(())
    }
    pub fn prepare(&mut self, t: Token, task: Task) -> Result<(), Error> {
        self.done = [0; 16];
        self.response = [0; 16];
        self.input = [0; 64];
        let (op, seed, [x, z], arg) = match task {
            Task::Integer(n) => {
                self.input[0] = n;
                (1, 0, [0; 2], 0)
            }
            Task::Array(a) => {
                self.input = a;
                (2, 0, [0; 2], 0)
            }
            Task::Far { seed, key, step } => (3, seed, key, step),
            Task::Near { seed, key, edited } => (4, seed, key, edited as u32),
        };
        self.request = [
            MAGIC,
            t.epoch,
            t.id,
            t.world,
            t.edit,
            op,
            seed,
            x as u32,
            z as u32,
            arg,
            64,
            256,
            384,
            MAX as u32,
            words(&self.input),
            0,
        ];
        self.request[15] = words(&self.request[..15]);
        self.check()
    }
    fn finish(&mut self, n: usize) -> Result<(), Error> {
        let data = self.output.get(..n).ok_or(Error::Overflow)?;
        self.response[..6].copy_from_slice(&self.request[..6]);
        self.response[6] = n as u32;
        self.response[7] = hash(data.iter().copied());
        self.response[8] = self.request[15];
        self.done[..5].copy_from_slice(&self.request[..5]);
        self.done[5] = words(&self.response);
        Ok(())
    }
    pub fn execute(&mut self) -> Result<(), Error> {
        self.check()?;
        let h = self.request;
        match h[5] {
            1 | 2 => {
                let len = if h[5] == 1 { 1 } else { 64 };
                for (i, v) in self.input[..len].iter().enumerate() {
                    self.output[i * 4..i * 4 + 4]
                        .copy_from_slice(&v.wrapping_mul(3).wrapping_add(1).to_le_bytes());
                }
                self.finish(4 * len)
            }
            3 => {
                let mut v = [FarVertex::default(); 256];
                Horizon::generate(
                    Terrain::islands(h[6]),
                    [h[7] as i32, h[8] as i32],
                    h[9] as i32,
                    &mut v,
                );
                let n = if h[9] == 8 { 256 } else { 64 };
                for (chunk, p) in self.output.chunks_exact_mut(8).zip(&v[..n]) {
                    chunk[..2].copy_from_slice(&p.color.to_le_bytes());
                    for (dst, d) in chunk[2..].chunks_exact_mut(2).zip(p.xyz) {
                        dst.copy_from_slice(&d.to_le_bytes());
                    }
                }
                self.finish(n * 8)
            }
            _ => Err(Error::Unavailable),
        }
    }
    pub fn fingerprint(&self) -> u32 {
        self.request[15]
    }
    pub fn read(&self, t: Token, expected: u32) -> Result<&[u8], Error> {
        if self.done[0] == 0 {
            return Err(Error::Pending);
        }
        self.check()?;
        if self.request[1..5] != t.words()
            || self.done[..5] != self.request[..5]
            || self.response[..6] != self.request[..6]
            || self.response[8] != expected
            || self.fingerprint() != expected
        {
            return Err(Error::Stale);
        }
        let n = self.response[6] as usize;
        let data = self.output.get(..n).ok_or(Error::Overflow)?;
        let valid = match self.request[5] {
            1 => n == 4,
            2 => n == 256,
            3 => n == if self.request[9] == 8 { 2048 } else { 512 },
            4 => n % 32 == 0,
            _ => false,
        };
        if !valid
            || self.done[5] != words(&self.response)
            || self.response[7] != hash(data.iter().copied())
        {
            return Err(Error::Corrupt);
        }
        Ok(data)
    }
}

/// Private to one processor. Preallocate on the host before any job can run.
/// Never encode this type, its addresses or native Rust layout in Wire.
pub struct Scratch(farcraft::render::Work);
impl Default for Scratch {
    fn default() -> Self {
        let mut work = farcraft::render::Work::default();
        work.mesh.vertices.reserve_exact(MAX / 8);
        Self(work)
    }
}
impl Scratch {
    pub fn compute(&mut self, w: &mut Wire) -> Result<(), Error> {
        if w.request[5] != 4 {
            return w.execute();
        }
        w.check()?;
        let h = w.request;
        let edited = h[9] != 0;
        let work = &mut self.0;
        work.mesh.clear();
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
}
