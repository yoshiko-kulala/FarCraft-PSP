//! Optional PPSSPP timing of contiguous gameplay between menu visits.
//! Do not print, allocate or change the clock while taking samples.
use super::{clock, Game, Scene};
use alloc::{string::String, vec::Vec};
use core::fmt::Write;
use psp::sys::sceDisplayGetVcount;

// The uninterrupted descent, drowning and respawn alone need 1320 ticks.
// Leave room for the two shorter menu-adjacent segments in this preview.
const LIMIT: usize = if cfg!(feature = "camp-route") {
    1664
} else {
    1024
};
type Sample = [u32; 24];

pub(super) struct Trace {
    rows: Vec<Sample>,
    last: Option<(u32, u32, u32)>,
    segments: u32,
    dropped: u32,
}

impl Trace {
    pub fn new() -> Self {
        Self {
            rows: Vec::with_capacity(LIMIT),
            last: None,
            segments: 0,
            dropped: 0,
        }
    }
    pub fn interrupt(&mut self) {
        self.last = None;
    }
    pub unsafe fn swapped(
        &mut self,
        game: &Game,
        scene: &Scene,
        waits: [u32; 4],
        draws: [usize; 2],
    ) {
        if game.paused || game.panel || game.quit {
            self.interrupt();
            return;
        }
        let vcount = sceDisplayGetVcount();
        let end = clock();
        let Some((prev, blank, guard)) = self.last.replace((end, vcount, scene.guard_us)) else {
            // Exclude the first interval after loading or leaving a menu.
            self.segments += 1;
            return;
        };
        if self.rows.len() == LIMIT {
            self.dropped += 1;
            return;
        }
        let stream = scene.stream.as_ref().unwrap();
        let [ge_start, ge_end, vsync, swap] = waits;
        let p = game.player;
        self.rows.push([
            self.segments,
            game.ticks,
            vcount.wrapping_sub(blank),
            end.wrapping_sub(prev),
            ge_start.wrapping_sub(prev) + vsync.wrapping_sub(ge_end),
            ge_end.wrapping_sub(ge_start),
            swap.wrapping_sub(vsync),
            end.wrapping_sub(swap),
            scene.horizon_us,
            scene.guard_us.wrapping_sub(guard),
            draws[0] as u32,
            draws[1] as u32,
            stream.pending() as u32,
            scene.horizon.as_ref().unwrap().fallback as u32,
            (!stream.has(stream.center)) as u32,
            stream.stats.rejected,
            p.base[0] as u32,
            p.base[1] as u32,
            p.pos[0].to_bits(),
            p.pos[1].to_bits(),
            p.pos[2].to_bits(),
            p.yaw.to_bits(),
            p.pitch.to_bits(),
            game.old as u32,
        ]);
    }
    pub fn report(&self, line: &mut String) {
        for (i, row) in self.rows.iter().enumerate() {
            line.clear();
            write!(line, "FC PLAY {i}").unwrap();
            for value in row {
                write!(line, " {value}").unwrap();
            }
            line.push('\n');
            crate::emit(line);
        }
        line.clear();
        writeln!(
            line,
            "FC INTERVALS {} {} {}",
            if cfg!(feature = "play-cycle") {
                env!("FC_LIGHTING")
            } else {
                crate::RENDER
            },
            self.rows.len(),
            self.dropped
        )
        .unwrap();
        crate::emit(line);
    }
}
