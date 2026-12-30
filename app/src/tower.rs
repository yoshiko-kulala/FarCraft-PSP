//! Short, read-only benchmarks of running traps and channel transport.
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

// Keep the counter clear of the stock or crop display.
pub(super) const HUD_TOP: i32 = if matches!(crate::VIEW.as_bytes(), b"tower-unload" | b"tower-farm")
{
    48
} else {
    12
};

pub(super) struct Trial {
    start: u32,
    observed: u32,
    first: [u32; 2],
    stock: [u32; 2],
    swimmer_x: i32,
    falling: u8,
    farm_stages: u8,
    peak: usize,
    states: [[u32; 2]; 3],
    previous: [u8; 3],
    switches: [u32; 3],
}

fn chests(g: &Game) -> [u32; 2] {
    if crate::VIEW == "tower-deck" {
        // First lane and the other three combined, all on the same level.
        let [first, a, b, c] = [13, 15, 17, 19].map(|z| {
            g.sim
                .node([2, 74, z])
                .filter(|n| n.item == PLUME)
                .map_or(0, |n| u32::from(n.count))
        });
        return [first, a + b + c];
    }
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
            swimmer_x: g.player.xyz()[0],
            falling: 0,
            farm_stages: 0,
            peak: 0,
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
        } else if crate::VIEW == "tower-unload" {
            farcraft::benchmark::tower_unload(tick - self.start)
        } else {
            farcraft::input::Input::default()
        }
    }

    pub(super) fn observe(&mut self, g: &Game) {
        if matches!(crate::VIEW, "current" | "bend") {
            self.swimmer_x = g.player.xyz()[0];
            return;
        }
        // Physical updates happen every sixth tick. Read only the four
        // destination boxes and the active bodies once per observed step.
        if self.observed == g.ticks / 6 {
            return;
        }
        self.observed = g.ticks / 6;
        self.stock = chests(g);
        if crate::VIEW == "tower-farm" {
            if let Some(stage) = g
                .sim
                .node([16, 85, 6])
                .filter(|n| n.kind == farcraft::life::SEED && n.level <= 4)
            {
                self.farm_stages |= 1 << stage.level;
            }
        }
        self.peak = self.peak.max(g.sim.bodies);
        for b in g.sim.active(g.player.base) {
            if crate::VIEW == "tower-deck" {
                let [x, y, z] = b.cell;
                if b.kind == KEEL && z == 13 {
                    if y == 90
                        && (-4..=1).contains(&x)
                        && g.block(b.cell) == farcraft::fluid::STREAM
                    {
                        self.falling |= 1;
                    }
                    if x == 1 && b.fall > 0 && (75..=89).contains(&y) {
                        self.falling |= 2;
                    }
                }
            } else if b.kind == KEEL && b.fall > 0 && b.cell[0] == 7 {
                self.falling |= match b.cell[2] {
                    0 => 1,
                    5 => 2,
                    _ => 0,
                };
            }
        }
    }

    // No simulation step can intervene while this frame uploads the
    // three distinct slots, so one bit suffices for each cutter.
    pub(super) fn published(&mut self, g: &Game, mask: u8) {
        if crate::VIEW != "tower-lines" || mask == 0 {
            return;
        }
        for x in 0..3 {
            if mask & (1 << x) == 0 {
                continue;
            }
            let m = g.block([4 + x * 16, 82, 10]);
            if matches!(m, 0 | 12) {
                let i = x as usize;
                let before = self.previous[i];
                self.switches[i] += u32::from(before != u8::MAX && m != before);
                self.previous[i] = m;
                self.states[i][usize::from(m == 12)] += 1;
            }
        }
    }

    pub(super) unsafe fn hud(&self, line: &mut String) {
        line.clear();
        if crate::VIEW == "bend" {
            write!(line, "BEND  X 14 TO {}\0", self.swimmer_x).unwrap();
        } else if crate::VIEW == "current" {
            write!(line, "CURRENT  X 14 TO {}\0", self.swimmer_x).unwrap();
        } else if crate::VIEW == "tower-deck" {
            write!(line, "NIGHT TRAP  PLUME {}\0", self.stock[0]).unwrap();
        } else {
            write!(
                line,
                "TRAP TOWER  TOP {}  LOW {}\0",
                self.stock[0], self.stock[1]
            )
            .unwrap();
        }
        game::label(250, HUD_TOP + 5, line);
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
        if matches!(crate::VIEW, "current" | "bend") {
            writeln!(
                line,
                "PV {RUN} CURRENT {} {} {} {crc} {} {} {} {} {} {us}",
                g.ticks - self.start,
                g.player.pos[0].to_bits(),
                data.len(),
                g.life.hp,
                g.life.breath,
                g.sim.blocked as u8,
                g.sim.deferred,
                recovered as u8
            )
            .unwrap();
            emit(line);
            return;
        }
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
        if crate::VIEW == "tower-farm" {
            use farcraft::life::{FIELD, SEED};
            let level = |cell, kind| {
                g.sim
                    .node(cell)
                    .filter(|n| n.kind == kind)
                    .map_or(-1, |n| i32::from(n.level))
            };
            let harvest = g
                .sim
                .node([13, 85, 6])
                .filter(|n| n.kind == farcraft::depot::CHEST && n.item == GRAIN)
                .map_or(-1, |n| i32::from(n.count));
            line.clear();
            writeln!(
                line,
                "PV {RUN} FARM {} {} {} {harvest}",
                self.farm_stages,
                level([16, 84, 6], FIELD),
                level([16, 85, 6], SEED)
            )
            .unwrap();
            emit(line);
        }
        if crate::VIEW == "tower-unload" {
            use farcraft::depot::{CHEST, INTAKE};
            line.clear();
            write!(line, "PV {RUN} UNLOAD {}", g.bag.count(12)).unwrap();
            for x in [5, 21, 37] {
                for (slot, kind) in [(x, CHEST), (x - 1, INTAKE)] {
                    let count = g
                        .sim
                        .node([slot, 82, 12])
                        .filter(|n| n.kind == kind && (n.item == 12 || n.count == 0))
                        .map_or(-1, |n| i32::from(n.count));
                    write!(line, " {count}").unwrap();
                }
            }
            line.push('\n');
            emit(line);
        }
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
