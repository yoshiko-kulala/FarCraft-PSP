use crate::{clock, graphics as ge, scene::Scene, sky};
use alloc::string::String;
use core::fmt::Write;
use farcraft::{
    camera,
    edit::{MATERIALS, NAMES},
    input::Input,
    play::{Action, Game, Notice},
    simulation::Mode,
    terrain::Terrain,
    voxel::PALETTE,
};
use psp::sys::*;
unsafe fn read() -> Input {
    let mut pad = SceCtrlData::default();
    if sceCtrlPeekBufferPositive(&mut pad, 1) <= 0 {
        return Input::default();
    }
    Input {
        keys: pad.buttons.bits() as u16,
        x: (pad.lx as i16 - 128) as i8,
        y: (pad.ly as i16 - 128) as i8,
    }
}
#[repr(C)]
struct Corner {
    color: u32,
    pos: [f32; 3],
}
unsafe fn outline(game: &Game) {
    let Some(hit) = game.hit else { return };
    let [x, y, z] = hit.cell;
    let [a, b] = game.player.base;
    ge::matrix(
        MatrixMode::Model,
        camera::model(1., [(x - a * 16) as f32, y as f32, (z - b * 16) as f32]),
    );
    let v = sceGuGetMemory((24 * size_of::<Corner>()) as i32).cast::<Corner>();
    let mut i = 0;
    for axis in 0..3 {
        for j in 0..4 {
            for k in 0..2 {
                let mut pos = [0.; 3];
                for (n, val) in [k, j & 1, j >> 1].into_iter().enumerate() {
                    pos[(axis + n) % 3] = if val == 0 { -0.009 } else { 1.009 };
                }
                v.add(i).write(Corner {
                    color: 0xff87ffff,
                    pos,
                });
                i += 1;
            }
        }
    }
    sceGuDrawArray(
        GuPrimitive::Lines,
        VertexType::COLOR_8888 | VertexType::VERTEX_32BITF,
        24,
        core::ptr::null(),
        v.cast(),
    );
}
pub unsafe fn frame(game: &mut Game, scene: &mut Scene) -> (usize, usize) {
    let p = game.player;
    let (s, c) = libm::sincosf(p.yaw);
    let speed = libm::sqrtf(p.velocity[0] * p.velocity[0] + p.velocity[2] * p.velocity[2]).max(1.);
    if !game.pending.is_empty() {
        scene.edit_started.get_or_insert(clock());
        let stream = scene.stream.as_mut().unwrap();
        for k in game.pending.drain(..) {
            stream.dirty(k);
        }
    }
    scene.update(
        p.base,
        [s, -c],
        [p.velocity[0] / speed, p.velocity[2] / speed],
        true,
        &game.edits,
        Some((game.origin, &game.tile)),
    );
    let metrics = scene.frame(p.eye(), p.yaw, p.pitch);
    if game.building {
        outline(game);
    }
    sceGuDisable(GuState::DepthTest);
    sceGuDepthMask(1);
    if game.paused {
        sky::rect(108, 28, 264, 216, 0xff342319);
        sky::rect(108, 28, 264, 3, 0xffa2eb65);
        sky::rect(120, 65 + game.selected as i32 * 20, 240, 18, 0xff674630);
    } else {
        sky::rect(12, 12, 110, 18, 0xff322318);
        sky::rect(12, 12, 4, 18, 0xffa2eb65);
        sky::rect(235, 135, 11, 3, 0xff382819);
        sky::rect(239, 131, 3, 11, 0xff382819);
        sky::rect(236, 136, 9, 1, 0xffffffff);
        sky::rect(240, 132, 1, 9, 0xffffffff);
        if p.mode == Mode::Glide {
            sky::rect(12, 244, 246, 18, 0xff322318);
            sky::rect(15, 249, (p.airspeed() * 2.3) as i32, 7, 0xff80e5ff);
        }
        if game.building {
            sky::rect(12, 238, 456, 22, 0xff322318);
            sky::rect(17, 242, 14, 14, PALETTE[MATERIALS[game.material] as usize]);
        }
        if game.debug {
            sky::rect(12, 34, 260, 38, 0xff322318);
        }
    }
    sceGuDepthMask(0);
    sceGuEnable(GuState::DepthTest);
    metrics
}
unsafe fn label(x: i32, y: i32, s: &str) {
    sceGuDebugPrint(x, y, 0xffffffff, s.as_ptr());
    sceGuDebugFlush();
}
pub unsafe fn hud(game: &Game, us: u32, faces: usize, line: &mut String) {
    let p = game.player;
    if game.paused {
        label(136, 44, "FARCRAFT   /   PAUSED\0");
        label(136, 70, "RESUME\0");
        label(
            136,
            90,
            if p.mode == Mode::Walk {
                "FREE FLIGHT\0"
            } else {
                "WALK\0"
            },
        );
        line.clear();
        write!(line, "LOOK SPEED    < {} >\0", p.sensitivity).unwrap();
        label(136, 110, line);
        label(136, 130, "SAVE WORLD\0");
        label(136, 150, "LOAD WORLD\0");
        label(136, 170, "EXIT\0");
        label(
            128,
            216,
            match game.notice {
                Some(Notice::Saved) => "SAVED AND VERIFIED\0",
                Some(Notice::Loaded) => "WORLD LOADED\0",
                Some(Notice::Recovered) => "USED VALID BACKUP\0",
                Some(Notice::ConfirmLoad) => "X AGAIN TO REPLACE WORLD\0",
                Some(Notice::Failed(e)) => crate::storage::message(e),
                None => "X OK       START BACK\0",
            },
        );
    } else {
        label(
            23,
            17,
            if game.building {
                "BUILD\0"
            } else if p.mode == Mode::Glide {
                "GLIDE\0"
            } else if p.mode == Mode::Fly {
                "FREE FLIGHT\0"
            } else {
                "EXPLORE\0"
            },
        );
        if p.mode == Mode::Glide {
            line.clear();
            write!(
                line,
                "{} M/S   {} M\0",
                p.airspeed() as i32,
                p.pos[1] as i32
            )
            .unwrap();
            label(136, 249, line);
        }
        if game.building {
            line.clear();
            write!(
                line,
                "< {:6} >   L REMOVE   R PLACE   DOWN EXPLORE\0",
                NAMES[game.material]
            )
            .unwrap();
            label(39, 245, line);
        }
        if game.debug {
            let [x, y, z] = p.xyz();
            line.clear();
            write!(
                line,
                "{x} {y} {z}\n{} FPS  {faces} QUADS\0",
                1_000_000 / us.max(1)
            )
            .unwrap();
            label(20, 41, line);
        }
    }
    sceGuDebugFlush();
}
pub unsafe fn run() {
    if env!("PV_LINK") == "0" {
        psp::enable_home_button();
    }
    let t = Terrain(env!("FC_SEED").parse().unwrap());
    let mut game = Game::new(t);
    let mut scene = Scene::new();
    sceCtrlSetSamplingMode(CtrlMode::Analog);
    ge::init(false);
    scene.preload(t, game.player.base, 6);
    scene.extend(512, true);
    let mut line = String::with_capacity(128);
    let mut previous = clock().wrapping_sub(16667);
    while !game.quit {
        let now = clock();
        let us = now.wrapping_sub(previous);
        previous = now;
        let input = read();
        game.advance(us, |_| input);
        if let Some(action) = game.action.take() {
            game.notice = Some(match action {
                Action::Save => match crate::storage::write(&game) {
                    Ok(_) => Notice::Saved,
                    Err(e) => Notice::Failed(e),
                },
                Action::Load => match crate::storage::load() {
                    Ok((s, backup)) => {
                        s.restore(&mut game);
                        game.old = input.keys;
                        scene.preload_with(game.terrain, game.player.base, 6, &game.edits);
                        scene.extend(512, true);
                        if backup {
                            Notice::Recovered
                        } else {
                            Notice::Loaded
                        }
                    }
                    Err(e) => Notice::Failed(e),
                },
            });
            previous = clock();
        }
        let (faces, _) = frame(&mut game, &mut scene);
        sceGuFinish();
        ge::wait();
        hud(&game, us, faces, &mut line);
        sceDisplayWaitVblankStart();
        sceGuSwapBuffers();
    }
    sceGuTerm();
    crate::emit("FC EXIT\n");
}

// Headless PPSSPP only. A fixed step per frame keeps file I/O out of timing trials.
pub unsafe fn movie() {
    let path = c"ms0:/FCFRAMES.RAW";
    let fd = sceIoOpen(
        path.as_ptr().cast(),
        IoOpenFlags::WR_ONLY | IoOpenFlags::CREAT | IoOpenFlags::EXCL,
        0o600,
    );
    if fd.0 < 0 {
        return;
    }
    let t = Terrain(env!("FC_SEED").parse().unwrap());
    let mut g = Game::new(t);
    g.route(env!("FC_MODE"));
    ge::init(false);
    let mut scene = Scene::new();
    scene.preload(t, g.player.base, 6);
    scene.extend(512, true);
    let mut line = String::with_capacity(128);
    for i in 0..env!("PV_SECONDS").parse::<usize>().unwrap() * 30 {
        g.advance(33334, |_| Input::default());
        let (faces, _) = frame(&mut g, &mut scene);
        sceGuFinish();
        ge::wait();
        hud(&g, 33334, faces, &mut line);
        sceDisplayWaitVblankStart();
        sceGuSwapBuffers();
        let base = sceGeEdramGetAddr().add((i % 2) * 512 * 272 * 4);
        if sceIoWrite(fd, base.cast(), 512 * 272 * 4) != 512 * 272 * 4 {
            break;
        }
    }
    sceIoClose(fd);
    sceGuTerm();
}
