use crate::{clock, emit, game, graphics as ge, scene::Scene};
use alloc::{string::String, vec::Vec};
use core::fmt::Write;
use farcraft::{
    input::{Input, START},
    play::{Game, Notice},
    terrain::Terrain,
    trial::{Power, Result},
};
use psp::sys::*;

pub unsafe fn ready(power: &mut Power) -> bool {
    power.safe(
        scePowerIsPowerOnline() == 1,
        scePowerIsBatteryExist() == 1,
        scePowerGetBatteryLifePercent(),
        scePowerGetBatteryTemp(),
    )
}
pub unsafe fn run(line: &mut String) -> Notice {
    let mut power = Power::default();
    if !ready(&mut power) {
        return Notice::Power;
    }
    if sceKernelTotalFreeMemSize() < 12 << 20 || sceKernelMaxFreeMemSize() < 2 << 20 {
        return Notice::Memory;
    }
    crate::ui::loading("PREPARING FLIGHT\0");
    let mut g = Game::new(Terrain::classic(7));
    g.route("high");
    let mut scene = Scene::new();
    scene.preload(g.terrain, g.player.base, 6);
    if !ready(&mut power) {
        return Notice::Power;
    }
    scene.extend(512, true);
    let mut frames = Vec::with_capacity(320);
    let mut elapsed = 0;
    let mut previous = clock();
    let mut us = 16667;
    let mut next_check = 0;
    while elapsed < 5_000_000 {
        if elapsed >= next_check {
            if !ready(&mut power) {
                return Notice::Power;
            }
            next_check = elapsed + 500_000;
        }
        if game::read().keys & START != 0 {
            return Notice::Stopped;
        }
        g.advance(us, |_| Input::default());
        let (faces, _) = game::frame(&mut g, &mut scene);
        sceGuFinish();
        scene.prepare_next(&g);
        ge::wait();
        game::hud(&g, us, faces, line);
        game::label(263, 17, "TEST  /  START TO STOP\0");
        sceDisplayWaitVblankStart();
        sceGuSwapBuffers();
        let now = clock();
        us = now.wrapping_sub(previous);
        previous = now;
        elapsed += us;
        frames.push(us);
    }
    let stats = &scene.stream.as_ref().unwrap().stats;
    let result = Result::summarize(
        &mut frames,
        scene.gaps + stats.rejected,
        scene.peak_fallback,
        stats.peak,
    );
    line.clear();
    writeln!(
        line,
        "FC TRIAL {} {} {} {} {} {} {} {}",
        frames.len(),
        elapsed,
        result.tenths,
        result.low_tenths,
        result.p99_us,
        result.missing,
        result.fallback,
        result.mesh_kib
    )
    .unwrap();
    emit(line);
    Notice::Trial(result)
}
