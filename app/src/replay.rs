//! PPSSPP-only diagnostic. Run the same numbered simulation ticks per image,
//! including the very last image. Never publish an unpresented extra frame.
use crate::{clock, game, graphics as ge, scene::Scene, RENDER, SCENE};
use alloc::{string::String, vec::Vec};
use farcraft::{clip::Near, input::Input, play::Game};
use psp::sys::*;

const EMULATOR: bool = matches!(env!("PV_LINK").as_bytes(), b"0");
pub const COPIED: bool = EMULATOR && matches!(RENDER.as_bytes(), b"staged" | b"ahead");
pub const ENABLED: bool = COPIED || EMULATOR && matches!(RENDER.as_bytes(), b"paced");
pub const FIXED: bool = EMULATOR && matches!(RENDER.as_bytes(), b"buffered" | b"pipeline");
#[derive(Default)]
pub struct Replay {
    ready: Option<(usize, usize)>,
    spare: Vec<Near>,
    text: String,
    labels: Vec<(i32, i32, usize)>,
    pub max_bytes: i32,
    pub sim_us: u32,
    pub overlapped: usize,
}
impl Replay {
    unsafe fn record(
        &mut self,
        i: usize,
        g: &mut Game,
        scene: &mut Scene,
        steps: usize,
    ) -> (usize, usize) {
        let start = clock();
        for _ in 0..steps {
            g.tick(match SCENE {
                "build" => Input::build(g.ticks),
                "walk" => Input::demo(g.ticks),
                _ => Input::default(),
            });
        }
        self.sim_us += clock().wrapping_sub(start);
        if COPIED {
            // The other bank and its clip vertices are owned by the GE.
            core::mem::swap(&mut scene.near, &mut self.spare);
            ge::recording(i & 1);
        }
        let counts = game::frame(g, scene);
        if COPIED {
            self.max_bytes = self.max_bytes.max(sceGuFinish());
        }
        counts
    }

    pub unsafe fn submit(
        &mut self,
        i: usize,
        g: &mut Game,
        scene: &mut Scene,
        steps: usize,
    ) -> (usize, usize) {
        let result = self
            .ready
            .take()
            .unwrap_or_else(|| self.record(i, g, scene, steps));
        if COPIED {
            ge::issue(i & 1);
        }
        result
    }

    /// Called after Finish on the Direct list. Save HUD labels before advancing
    /// the camera. The shared colour buffer cannot be touched until the fence.
    pub unsafe fn prepare(
        &mut self,
        i: usize,
        count: usize,
        g: &mut Game,
        scene: &mut Scene,
        faces: usize,
        line: &mut String,
        steps: usize,
    ) {
        scene.prepare_next(g);
        assert!(!g.panel && !g.paused);
        self.labels.clear();
        self.text.clear();
        game::overlay(g, 16667 * steps as u32, faces, line, false, |x, y, s| {
            self.labels.push((x, y, self.text.len()));
            self.text.push_str(s);
        });
        if RENDER == "ahead" && i + 1 < count {
            self.ready = Some(self.record(i + 1, g, scene, steps));
            self.overlapped += 1;
        }
    }
    pub unsafe fn complete(&mut self, scene: &mut Scene) {
        scene.release_after_wait();
        for &(x, y, offset) in &self.labels {
            game::label(x, y, &self.text[offset..]);
        }
        sceGuDebugFlush();
    }
}
