//! A short, read-only benchmark of a running two-floor trap.
//! Gameplay owns the equipment, creatures, drops and inventory.
use crate::{clock, emit, game, RUN};
use alloc::string::String;
use core::fmt::Write;
use farcraft::{
    life::{GRAIN, PLUME},
    play::Game,
    save,
    wild::KEEL,
};

pub(super) struct Trial {
    start: u32,
    observed: u32,
    first: [u32; 2],
    stock: [u32; 2],
    falling: u8,
    peak: usize,
    delivered: u32,
    states: [[u32; 2]; 3],
    previous: [u8; 3],
    switches: [u32; 3],
}

fn chests(g: &Game) -> [u32; 2] {
    [(55, 0), (53, 5)].map(|(y, z)| {
        [9, 11]
            .into_iter()
            .filter_map(|x| g.sim.node([x, y, z]))
            .filter(|n| n.item == PLUME)
            .map(|n| u32::from(n.count))
            .sum()
    })
}

impl Trial {
    pub(super) fn load(g: &mut Game) -> Option<Self> {
        let input = include_bytes!(env!("FC_TOWER"));
        save::decode(input).ok()?.restore(g);
        g.paused = false;
        if save::encode(g, 1).as_slice() != input {
            return None;
        }
        let first = chests(g);
        let mut trial = Self {
            start: g.ticks,
            observed: u32::MAX,
            first,
            stock: first,
            falling: 0,
            peak: 0,
            delivered: 0,
            states: [[0; 2]; 3],
            previous: [u8::MAX; 3],
            switches: [0; 3],
        };
        trial.observe(g);
        Some(trial)
    }

    pub(super) fn input(&self, tick: u32) -> farcraft::input::Input {
        if crate::VIEW == "tower-pass" {
            farcraft::benchmark::tower_pass(tick - self.start)
        } else {
            farcraft::input::Input::default()
        }
    }

    pub(super) fn observe(&mut self, g: &Game) {
        // Physical updates happen every sixth tick. Read only the four
        // destination boxes and the active bodies once per observed step.
        if self.observed == g.ticks / 6 {
            return;
        }
        self.observed = g.ticks / 6;
        self.stock = chests(g);
        self.peak = self.peak.max(g.sim.bodies);
        for b in g.sim.active(g.player.base) {
            if b.kind == KEEL && b.fall > 0 && b.cell[0] == 7 {
                self.falling |= match b.cell[2] {
                    0 => 1,
                    5 => 2,
                    _ => 0,
                };
            }
        }
    }

    // This stationary fixture edits only three resident chunks. The synchronous
    // path publishes at most one per frame. Report what reached the mesh,
    // including consecutive publications that show the same material.
    pub(super) fn published(&mut self, g: &Game, stream: &farcraft::stream::Stream) {
        if crate::VIEW != "tower-lines" || stream.stats.generated == 169 + self.delivered {
            return;
        }
        if let Some([x @ 0..=2, 0]) = stream.slots[stream.last_slot].key {
            let m = g.block([4 + x * 16, 82, 10]);
            if matches!(m, 0 | 12) {
                let i = x as usize;
                let before = self.previous[i];
                self.switches[i] += u32::from(before != u8::MAX && m != before);
                self.previous[i] = m;
                self.states[i][usize::from(m == 12)] += 1;
                self.delivered += 1;
            }
        }
    }

    pub(super) unsafe fn hud(&self, line: &mut String) {
        line.clear();
        write!(
            line,
            "TRAP TOWER   TOP {}   LOW {}\0",
            self.stock[0], self.stock[1]
        )
        .unwrap();
        game::label(250, 17, line);
    }

    pub(super) fn report(&self, g: &mut Game, line: &mut String) {
        let start = clock();
        let data = save::encode(g, 2);
        let crc = u32::from_le_bytes(data[data.len() - 4..].try_into().unwrap());
        let recovered = if let Ok(state) = save::decode(&data) {
            state.restore(g);
            save::encode(g, 2) == data
        } else {
            false
        };
        let us = clock().wrapping_sub(start);
        line.clear();
        writeln!(
            line,
            "PV {RUN} TOWER {} {} {} {} {} {} {} {} {} {} {} {} {crc} {} {} {} {} {} {us}",
            g.ticks - self.start,
            g.ticks,
            self.stock[0],
            self.stock[1],
            g.total(PLUME),
            g.total(GRAIN),
            g.total(12),
            g.sim.nodes,
            g.sim.bodies,
            g.sim.blocked as u8,
            g.sim.deferred,
            data.len(),
            self.first[0],
            self.first[1],
            self.falling,
            self.peak,
            recovered as u8
        )
        .unwrap();
        emit(line);
        if crate::VIEW == "tower-lines" {
            line.clear();
            write!(line, "PV {RUN} CUTTERS").unwrap();
            for ([air, rock], changed) in self.states.into_iter().zip(self.switches) {
                write!(line, " {air} {rock} {changed}").unwrap();
            }
            line.push('\n');
            emit(line);
        }
    }
}
