#![no_std]
#![no_main]
extern crate alloc;
mod adhoc;
mod game;
mod graphics;
mod replay;
mod scene;
const RENDER: &str = env!("FC_RENDER");
/// Collision and prediction trials share the same mesher and publication rules.
fn seam_renderer() -> &'static str {
    match RENDER {
        "splice-slide" | "splice-prefix" | "splice-early" | "splice-xz" | "splice-quads" => {
            "splice-slopes"
        }
        other => other,
    }
}
fn detail_renderer() -> &'static str {
    match seam_renderer() {
        "splice-perimeter" | "splice-neighbors" | "splice-corners" | "splice-slopes" => {
            "splice-next-crest"
        }
        other => other,
    }
}
fn horizon_renderer() -> &'static str {
    match detail_renderer() {
        "splice-fused"
        | "splice-crest"
        | "splice-arrival"
        | "splice-next"
        | "splice-arrival-crest"
        | "splice-next-crest" => "splice-cross",
        other => other,
    }
}
const VIEW: &str = env!("FC_VIEW");
// Restrict draw isolation to the two short PPSSPP trials. Keep both
// streaming systems active and never strip a pass from the console build.
const TERRAIN_PASS: &str = if matches!(env!("PV_LINK").as_bytes(), b"0")
    && matches!(VIEW.as_bytes(), b"current" | b"tower-deck")
    && matches!(SCENE.as_bytes(), b"walk")
{
    env!("FC_TERRAIN_PASS")
} else {
    "both"
};
mod sky;
mod storage;
#[cfg(feature = "tower")]
mod tower;
mod trial;
mod ui;
use alloc::{string::String, vec::Vec};
use core::{fmt::Write, ptr};
use farcraft::{benchmark::*, camera, meshing::Method};
use graphics as ge;
use psp::sys::*;
psp::module!("FarCraft", 1, 0);
const RUN: &str = env!("PV_RUN");
const SCENE: &str = env!("FC_SCENE");
const MODE: &str = env!("FC_MODE");
fn emit(s: &str) {
    unsafe {
        sceIoWrite(sceKernelStdout(), s.as_ptr().cast(), s.len());
    }
}
fn clock() -> u32 {
    unsafe { sceKernelGetSystemTimeLow() }
}
unsafe fn capture() {
    if env!("PV_CAPTURE") == "1" && env!("PV_LINK") == "0" {
        sceIoDevctl(
            c"emulator:".as_ptr().cast(),
            0x20,
            ptr::null_mut(),
            0,
            ptr::null_mut(),
            0,
        );
    }
}

unsafe fn submit(b: &Batch) {
    let mut fmt = VertexType::COLOR_8888
        | match MODE {
            "i8" | "greedy" | "binary" | "visible" | "all" => VertexType::VERTEX_8BIT,
            "i16" => VertexType::VERTEX_16BIT,
            _ => VertexType::VERTEX_32BITF,
        };
    if textured(MODE) {
        fmt |= VertexType::TEXTURE_16BIT;
    }
    let index = if MODE == "indexed" {
        fmt |= VertexType::INDEX_16BIT;
        b.indices.as_ptr().cast()
    } else {
        ptr::null()
    };
    let prim = if MODE == "strip" {
        GuPrimitive::TriangleStrip
    } else {
        GuPrimitive::Triangles
    };
    for i in (0..b.count()).step_by(step(MODE)) {
        sceGuDrawArray(
            prim,
            fmt,
            step(MODE).min(b.count() - i) as i32,
            index,
            b.words.as_ptr().add(i * b.stride / 4).cast(),
        );
    }
}

// Identical work before or after the sync point. Keep the GE's inputs immutable.
fn cpu_task(mut v: u32) {
    for _ in 0..256 {
        v = v.wrapping_mul(1664525).wrapping_add(1013904223) ^ v.rotate_left(7);
    }
    core::hint::black_box(v);
}
unsafe fn benchmark() {
    let mut line = String::with_capacity(512);
    let mut frames = Vec::with_capacity(4096);
    let duration = env!("PV_SECONDS").parse::<u32>().unwrap() * 1_000_000;
    let build_start = clock();
    let interactive = matches!(SCENE, "walk" | "pause" | "glide" | "build");
    let lod = SCENE == "horizon" || interactive;
    let stream = SCENE == "stream" || lod;
    let panorama = SCENE == "panorama" || stream;
    let mut landscape = panorama.then(scene::Scene::new);
    let seed = env!("FC_SEED").parse::<u32>().unwrap();
    let world = if matches!(
        VIEW,
        "geology"
            | "underground"
            | "workshop"
            | "relamp"
            | "tower"
            | "tower-pass"
            | "tower-lines"
            | "tower-unload"
            | "tower-water"
            | "tower-deck"
            | "tower-farm"
            | "current"
            | "bend"
    ) {
        farcraft::terrain::Terrain::islands(seed)
    } else {
        farcraft::terrain::Terrain::classic(seed)
    };
    let mut session = interactive.then(|| farcraft::play::Game::new(world));
    #[cfg(feature = "tower")]
    let mut tower = match session.as_mut().and_then(tower::Trial::load) {
        Some(trial) => trial,
        None => {
            emit("FC INVALID TOWER\n");
            return;
        }
    };
    if VIEW == "underground" {
        let g = session.as_mut().unwrap();
        game::underground(g);
    }
    if SCENE == "build" {
        let g = session.as_mut().unwrap();
        g.player.pitch = -0.72;
        if VIEW == "archive" {
            g.edits = farcraft::benchmark::archive();
        } else if VIEW == "workshop" {
            farcraft::benchmark::workshop(g);
        } else if VIEW == "relamp" {
            farcraft::benchmark::relamp(g);
        }
    }
    if SCENE == "glide" {
        session.as_mut().unwrap().route(MODE);
    }
    let initial_changes = session.as_ref().map_or(0, |g| g.edits.0.len());
    let buffered = replay::FIXED && VIEW == "fixed";
    let mut spare = Vec::new();
    let mut ready = None;
    let mut replay = replay::Replay::default();
    let count = duration as usize / 1_000_000 * 60;
    // PPSSPP only. Reserve before the start clock and defer all output.
    #[cfg(feature = "timeline")]
    let mut timeline = Vec::with_capacity(count + 2);
    let mut last_us = 0;
    let mut sim_us = 0;
    if stream {
        let scene = landscape.as_mut().unwrap();
        if matches!(
            VIEW,
            "workshop"
                | "relamp"
                | "tower"
                | "tower-pass"
                | "tower-lines"
                | "tower-unload"
                | "tower-water"
                | "tower-deck"
                | "tower-farm"
                | "current"
                | "bend"
        ) {
            let g = session.as_ref().unwrap();
            scene.preload_with(
                world,
                g.player.base,
                env!("FC_RADIUS").parse().unwrap(),
                &g.edits,
            );
        } else {
            scene.preload(
                world,
                session.as_ref().map_or([0, 0], |g| g.player.base),
                if interactive {
                    env!("FC_RADIUS").parse().unwrap()
                } else if MODE == "wide" {
                    8
                } else {
                    6
                },
            );
        }
        if lod {
            scene.extend(
                match MODE {
                    "wide" | "far" => 512,
                    _ if interactive => env!("FC_FAR").parse().unwrap(),
                    "km" => 1024,
                    _ => 256,
                },
                MODE != "unculled",
            );
        }
    } else if panorama {
        landscape
            .as_mut()
            .unwrap()
            .load(farcraft::terrain::Terrain::classic(seed));
    }
    let b = if SCENE == "arch" {
        sceCtrlSetSamplingMode(CtrlMode::Analog);
        arch(match MODE {
            "greedy" => Method::Greedy,
            "binary" => Method::Binary,
            "visible" => Method::Visible,
            _ => Method::All,
        })
    } else {
        encode(SCENE, MODE)
    };
    let mut submitted = (b.faces, b.calls(MODE));
    let build_us = clock().wrapping_sub(build_start);
    let mut vram = ge::init(MODE == "rgb565");
    if interactive {
        game::upload_actors();
    }
    let (pal, data) = texture(MODE);
    let pal = psp::Align16(pal);
    let mut pixels = psp::Align16([0u8; 4096]);
    pixels.0[..data.len()].copy_from_slice(&data);
    ge::writeback(&b.words);
    ge::writeback(&b.indices);
    ge::writeback(&pal.0);
    ge::writeback(&pixels.0);
    ge::start();
    if textured(MODE) {
        let mut base = pixels.0.as_ptr();
        if MODE == "vram" {
            let addr = (sceGeEdramGetAddr().add(vram) as usize | 0x4000_0000) as *mut u8;
            ptr::copy_nonoverlapping(base, addr, data.len());
            base = sceGeEdramGetAddr().add(vram);
            vram += data.len();
        }
        let format = match MODE {
            "clut4" => TexturePixelFormat::PsmT4,
            "clut8" => TexturePixelFormat::PsmT8,
            _ => TexturePixelFormat::Psm8888,
        };
        ge::texture(
            format,
            MODE == "swizzle",
            base.cast(),
            if matches!(MODE, "clut4" | "clut8") {
                pal.0.as_ptr().cast()
            } else {
                ptr::null()
            },
        );
    }
    matrix_setup(&b);
    let mut recorded = if MODE == "reuse" {
        ge::record();
        submit(&b);
        sceGuFinish()
    } else {
        0
    };
    sceGuFinish();
    ge::wait();
    let free = sceKernelTotalFreeMemSize();
    let largest = sceKernelMaxFreeMemSize();
    let (cpu, bus) = (
        scePowerGetCpuClockFrequencyInt(),
        scePowerGetBusClockFrequencyInt(),
    );
    let (bat, ac, chg, temp) = (
        scePowerGetBatteryLifePercent(),
        scePowerIsPowerOnline(),
        scePowerIsBatteryCharging(),
        scePowerGetBatteryTemp(),
    );
    writeln!(
        line,
        "PV {RUN} START {} {}",
        env!("PV_BUILD"),
        env!("PV_GIT")
    )
    .unwrap();
    emit(&line);
    let (mut yaw, mut pitch) = (-0.625f32, -0.495f32);
    let mut view = camera::view([19., 18., 24.], -0.625, -0.495);
    let (mut elapsed, mut cpu_us, mut sync_us, mut blank_us, mut dl) = (0, 0, 0, 0, 0);
    let mut totals = [0u64; 5];
    let mut max_pending = 0;
    #[cfg(feature = "timeline")]
    let initial = landscape.as_ref().unwrap().terrain_counters();
    #[cfg(feature = "timeline")]
    let mut previous = initial;
    ge::reset_counts();
    let mut blank_count = sceDisplayGetVcount();
    let mut vblanks = 0u32;
    let mut missed = 0u32;
    let start = clock();
    while if replay::ENABLED {
        frames.len() < count
    } else {
        elapsed < duration && frames.len() < 4096
    } {
        let prev = start.wrapping_add(elapsed);
        #[cfg(feature = "timeline")]
        let before = (sim_us, landscape.as_ref().unwrap().profile, totals);
        #[cfg(all(feature = "timeline", feature = "splice-prepare"))]
        let guard_before = landscape.as_ref().unwrap().guard_us;
        if SCENE == "arch" {
            let mut pad = SceCtrlData::default();
            if sceCtrlPeekBufferPositive(&mut pad, 1) > 0 {
                for (val, axis) in [(pad.lx, &mut yaw), (pad.ly, &mut pitch)] {
                    let d = val as i32 - 128;
                    if d.abs() > 26 {
                        *axis -= d as f32 * 0.00035;
                    }
                }
                pitch = pitch.clamp(-1.52, 1.52);
            }
            let f = camera::view([0.; 3], yaw, pitch);
            view = camera::view(
                [8. + f[0][2] * 22., 5. + f[1][2] * 22., 8. + f[2][2] * 22.],
                yaw,
                pitch,
            );
        }
        if replay::ENABLED {
            submitted = replay.submit(
                frames.len(),
                session.as_mut().unwrap(),
                landscape.as_mut().unwrap(),
                1,
            );
        } else if interactive {
            let g = session.as_mut().unwrap();
            if SCENE == "pause" {
                g.paused = true;
            }
            g.advance(elapsed - last_us, |tick| {
                #[cfg(feature = "tower")]
                if matches!(
                    VIEW,
                    "tower"
                        | "tower-pass"
                        | "tower-lines"
                        | "tower-unload"
                        | "tower-water"
                        | "tower-deck"
                        | "tower-farm"
                        | "current"
                        | "bend"
                ) {
                    return tower.input(tick);
                }
                if VIEW == "relamp" {
                    farcraft::benchmark::lamp_input(tick)
                } else if SCENE == "build" {
                    farcraft::input::Input::build(tick)
                } else if SCENE == "glide"
                    || matches!(VIEW, "still" | "spin" | "underground" | "fixed")
                {
                    farcraft::input::Input::default()
                } else {
                    farcraft::input::Input::demo(tick)
                }
            });
            if matches!(VIEW, "spin" | "underground" | "fixed") {
                g.player.yaw = if matches!(RENDER, "direct" | "linear") {
                    frames.len() as f32
                } else {
                    g.ticks as f32
                } * (0.8 / 60.);
            }
            #[cfg(feature = "tower")]
            tower.observe(g);
            sim_us += clock().wrapping_sub(prev);
            last_us = elapsed;
            if buffered {
                let bank = frames.len() & 1;
                if let Some(metrics) = ready.take() {
                    submitted = metrics;
                } else {
                    ge::recording(bank);
                    g.player.yaw = frames.len() as f32 * (0.8 / 60.);
                    submitted = game::frame(g, landscape.as_mut().unwrap());
                    recorded = recorded.max(sceGuFinish());
                }
                ge::issue(bank);
            } else {
                submitted = game::frame(g, landscape.as_mut().unwrap());
            }
        } else if stream {
            let z = 8. - elapsed as f32 * 0.00003;
            let center = farcraft::stream::key(0, (z as i32) - ((z as i32 as f32) > z) as i32);
            let land = landscape.as_mut().unwrap();
            land.update(
                center,
                [0., -1.],
                [0., -1.],
                MODE == "sliced" || lod,
                &farcraft::edit::Edits::default(),
                None,
            );
            submitted = land.frame(
                [8., 65., z - (center[1] * 16) as f32],
                0.,
                if lod { -0.27 } else { -0.5 },
            );
        } else if panorama {
            let y = farcraft::terrain::Terrain::classic(seed)
                .ground(0, 0)
                .surface() as f32;
            submitted = landscape
                .as_mut()
                .unwrap()
                .frame([0., y + 22., 24.], 0., -0.77);
        } else {
            ge::begin(0xff584028, view);
            if MODE == "flush" {
                sceKernelDcacheWritebackAll();
            }
            if MODE == "reuse" {
                ge::replay()
            } else {
                submit(&b)
            }
        }
        #[cfg(feature = "tower")]
        tower.published(
            session.as_ref().unwrap(),
            landscape.as_ref().unwrap().cutter_mask,
        );
        dl = dl.max(sceGuFinish());
        if let Some(land) = &landscape {
            let queued = land.stream.as_ref().map_or(0, |s| s.pending());
            max_pending = max_pending.max(queued);
            let fallback = land.horizon.as_ref().map_or(0, |h| h.fallback);
            for (sum, n) in totals.iter_mut().zip([
                submitted.0,
                land.vertex_count,
                submitted.1,
                fallback,
                queued,
            ]) {
                *sum += n as u64;
            }
        }
        if buffered && RENDER == "pipeline" && elapsed + 16_667 < duration {
            // The submitted generation and its clipped vertices stay alive until
            // the finish fence below. Only the unused bank may be written here.
            let land = landscape.as_mut().unwrap();
            core::mem::swap(&mut spare, &mut land.near);
            let g = session.as_mut().unwrap();
            let yaw = g.player.yaw;
            g.player.yaw = (frames.len() + 1) as f32 * (0.8 / 60.);
            ge::recording((frames.len() + 1) & 1);
            ready = Some(game::frame(g, land));
            recorded = recorded.max(sceGuFinish());
            g.player.yaw = yaw;
        }
        if replay::ENABLED {
            replay.prepare(
                frames.len(),
                count,
                session.as_mut().unwrap(),
                landscape.as_mut().unwrap(),
                submitted.0,
                &mut line,
                1,
            );
        } else if let Some(g) = &session {
            if VIEW != "fixed" {
                landscape.as_mut().unwrap().prepare_next(g);
            }
        } else if lod {
            landscape
                .as_mut()
                .unwrap()
                .prepare_step(&farcraft::edit::Edits::default(), None);
        }
        let id = frames.len() as u32;
        if MODE == "overlap" {
            cpu_task(id);
        }
        let t = clock();
        ge::wait();
        let u = clock();
        #[cfg(feature = "postwait")]
        if matches!(RENDER, "postwait" | "postwait30") {
            landscape
                .as_mut()
                .unwrap()
                .post_wait(session.as_ref().unwrap(), u);
        }
        if replay::ENABLED {
            replay.complete(landscape.as_mut().unwrap());
        } else if interactive && !matches!(VIEW, "nohud" | "sky" | "faronly" | "nearonly") {
            game::hud(
                session.as_ref().unwrap(),
                frames.last().copied().unwrap_or(16667),
                submitted.0,
                &mut line,
            );
            #[cfg(feature = "tower")]
            {
                tower.hud(&mut line);
                if VIEW == "tower-farm" {
                    game::building_labels(landscape.as_ref().unwrap(), &mut line);
                }
            }
        } else if !interactive && MODE != "overlap" {
            cpu_task(id);
        }
        let v = clock();
        sceDisplayWaitVblankStart();
        let w = clock();
        sceGuSwapBuffers();
        let next = sceDisplayGetVcount();
        let difference = next.wrapping_sub(blank_count);
        vblanks = vblanks.wrapping_add(difference);
        missed = missed.wrapping_add(difference.saturating_sub(1));
        blank_count = next;
        cpu_us += t.wrapping_sub(prev) + v.wrapping_sub(u);
        sync_us += u.wrapping_sub(t);
        blank_us += w.wrapping_sub(v);
        #[cfg(feature = "timeline")]
        {
            let scene = landscape.as_ref().unwrap();
            let profile = scene.profile;
            let current = scene.terrain_counters();
            let phase = |i: usize| profile[i].wrapping_sub(before.1[i]);
            let draws = |i: usize| (totals[i] - before.2[i]) as u32;
            // Use the same four timestamps as the summary. Recording cost
            // stays in the tail after VBlank and before the end timestamp.
            timeline.push([
                difference,
                t.wrapping_sub(prev),
                v.wrapping_sub(u),
                u.wrapping_sub(t),
                w.wrapping_sub(v),
                sim_us - before.0,
                phase(0),
                phase(1),
                phase(2),
                phase(3),
                draws(0),
                draws(1),
                draws(2),
                draws(3),
                draws(4),
                scene.horizon_us,
                u32::from(current.0 != previous.0),
                current.1 - previous.1,
                current.2 - previous.2,
                current.3 - previous.3,
                scene.horizon.as_ref().unwrap().deferred as u32,
                #[cfg(feature = "splice-prepare")]
                scene.guard_us.wrapping_sub(guard_before),
            ]);
            previous = current;
        }
        let now = clock().wrapping_sub(start);
        frames.push(now - elapsed);
        elapsed = now;
    }
    if replay::ENABLED {
        recorded = replay.max_bytes;
        sim_us = replay.sim_us;
    }
    capture();
    sceGuTerm();
    line.clear();
    let triangles = if SCENE == "triangle" {
        1
    } else {
        submitted.0 * 2
    };
    #[cfg(feature = "postwait")]
    if matches!(RENDER, "postwait" | "postwait30") {
        landscape.as_ref().unwrap().report_post_wait();
    }
    let (faces, calls) = submitted;
    let (vertices, bytes, index, tex) = if panorama {
        (
            faces * 4,
            landscape.as_ref().unwrap().vertex_bytes(),
            landscape.as_ref().unwrap().index_bytes(),
            farcraft::voxel::BYTES,
        )
    } else {
        (
            b.vertices(),
            b.words.len() * 4,
            b.indices.len() * 2,
            if textured(MODE) { data.len() } else { 0 },
        )
    };
    writeln!(line,"PV {RUN} GE {SCENE} {MODE} {vertices} {triangles} {faces} {calls} {dl} {recorded} {bytes} {index} {vram} {tex} {build_us} {cpu_us} {sync_us} {blank_us}").unwrap();
    emit(&line);
    if stream {
        let land = landscape.as_ref().unwrap();
        let stats = &land.stream.as_ref().unwrap().stats;
        line.clear();
        writeln!(
            line,
            "PV {RUN} STREAM {seed} {} {} {} {} {} {} {}",
            stats.generated,
            stats.discarded,
            stats.rejected,
            stats.peak,
            land.gaps,
            land.late,
            land.worst_step
        )
        .unwrap();
        emit(&line);
    }
    if lod {
        let land = landscape.as_ref().unwrap();
        let h = land.horizon.as_ref().unwrap();
        line.clear();
        writeln!(
            line,
            "PV {RUN} LOD {} {} {} {} {} {}",
            h.distance,
            land.stream.as_ref().unwrap().radius,
            h.bytes(),
            h.changes,
            land.peak_fallback,
            h.updates
        )
        .unwrap();
        emit(&line);
    }
    if matches!(
        horizon_renderer(),
        "guard" | "splice-prepare" | "splice-lead" | "splice-lead-strips" | "splice-cross"
    ) {
        let land = landscape.as_ref().unwrap();
        let h = land.horizon.as_ref().unwrap();
        line.clear();
        writeln!(
            line,
            "PV {RUN} GUARD {} {} {}",
            land.guard_us, h.predictions, h.reused
        )
        .unwrap();
        emit(&line);
    }
    if let Some(mut g) = session {
        let [x, y, z] = g.player.xyz();
        line.clear();
        writeln!(
            line,
            "PV {RUN} PLAYER {} {x} {y} {z} {} {}",
            g.ticks, g.paused as u8, g.player.impacts
        )
        .unwrap();
        emit(&line);
        #[cfg(feature = "tower")]
        tower.report(&mut g, &mut line);
        #[cfg(feature = "tower-recall")]
        {
            let stream = landscape.as_ref().unwrap().stream.as_ref().unwrap();
            line.clear();
            writeln!(line, "PV {RUN} RECALL {}", stream.stats.recalled).unwrap();
            emit(&line);
        }
        #[cfg(feature = "shallows")]
        {
            let s = &landscape.as_ref().unwrap().shallows;
            line.clear();
            writeln!(
                line,
                "PV {RUN} SHALLOWS 4 {} {} {} {}",
                s.beds.len(),
                s.surfaces.len(),
                s.bytes(),
                s.fallbacks
            )
            .unwrap();
            emit(&line);
        }
        if SCENE == "build" {
            let land = landscape.as_ref().unwrap();
            line.clear();
            writeln!(
                line,
                "PV {RUN} EDIT {} {} {} {}",
                g.edit_count,
                g.edits.0.len(),
                land.edit_batches,
                land.edit_worst
            )
            .unwrap();
            emit(&line);

            if VIEW == "archive" {
                line.clear();
                writeln!(line, "PV {RUN} ARCHIVE {initial_changes}").unwrap();
                emit(&line);
            } else if VIEW == "workshop" {
                line.clear();
                writeln!(line, "PV {RUN} WORKSHOP {initial_changes}").unwrap();
                emit(&line);
            } else if VIEW == "relamp" {
                line.clear();
                writeln!(line, "PV {RUN} RELAMP {initial_changes}").unwrap();
                emit(&line);
            }

            // After timing, simulate a torn second generation entirely in RAM.
            // Never open either storage device from a benchmark.
            let start = clock();
            let bytes = farcraft::save::encode(&g, 1);
            let mut torn = farcraft::save::encode(&g, 2);
            torn.pop();
            g.edits.0.clear();
            g.ticks = 0;
            let matched = match farcraft::save::newest([Some(&bytes), Some(&torn)]) {
                Ok((0, snapshot, farcraft::save::LoadState::Recovered(_)))
                    if snapshot.sequence == 1 =>
                {
                    snapshot.restore(&mut g);
                    farcraft::save::encode(&g, 1) == bytes
                }
                _ => false,
            };
            let us = clock().wrapping_sub(start);
            line.clear();
            let extension = bytes
                .len()
                .saturating_sub(farcraft::save::BASE + 10 * g.edits.0.len());
            writeln!(
                line,
                "PV {RUN} RAM {} {us} {} {} {extension}",
                bytes.len(),
                matched as u8,
                bytes[4]
            )
            .unwrap();
            emit(&line);
        }
        if SCENE == "glide" {
            line.clear();
            writeln!(
                line,
                "PV {RUN} AIR {} {}",
                (g.player.airspeed() * 100.) as i32,
                (g.player.mode == farcraft::simulation::Mode::Glide) as u8
            )
            .unwrap();
            emit(&line);
        }
    }
    if let Some(land) = &landscape {
        let [terrain, meshing, seams, submit] = land.profile;
        line.clear();
        writeln!(
            line,
            "PV {RUN} PARTS {sim_us} {terrain} {meshing} {seams} {submit}"
        )
        .unwrap();
        emit(&line);
    }
    if replay::ENABLED {
        line.clear();
        writeln!(
            line,
            "PV {RUN} REPLAY {RENDER} {} {}",
            landscape.as_ref().unwrap().page_bytes(),
            replay.overlapped
        )
        .unwrap();
        emit(&line);
    }
    if interactive {
        let [f, v, c, h, q] = totals;
        if RENDER == "offsets" {
            line.clear();
            writeln!(line, "PV {RUN} OFFSETS {}", ge::translations()).unwrap();
            emit(&line);
        }
        if RENDER == "formats" {
            line.clear();
            let [sets, reused] = ge::format_counts();
            writeln!(line, "PV {RUN} FORMATS {sets} {reused}").unwrap();
            emit(&line);
        }
        if TERRAIN_PASS != "both" {
            line.clear();
            writeln!(line, "PV {RUN} ISOLATED {TERRAIN_PASS}").unwrap();
            emit(&line);
        }
        let [m, t, w] = ge::counters();
        line.clear();
        writeln!(
            line,
            "PV {RUN} DETAIL {f} {v} {c} {m} {t} {w} {h} {q} {max_pending} {vblanks} {missed}"
        )
        .unwrap();
        emit(&line);
    }
    #[cfg(feature = "timeline")]
    {
        line.clear();
        writeln!(
            line,
            "PV {RUN} PRELOAD {} {} {}",
            initial.1, initial.2, initial.3
        )
        .unwrap();
        emit(&line);
    }
    #[cfg(feature = "timeline")]
    for (index, sample) in timeline.iter().enumerate() {
        line.clear();
        write!(line, "PV {RUN} FRAME {index}").unwrap();
        for value in sample {
            write!(line, " {value}").unwrap();
        }
        line.push('\n');
        emit(&line);
    }
    for chunk in frames.chunks(24) {
        line.clear();
        write!(line, "PV {RUN} US").unwrap();
        for t in chunk {
            write!(line, " {t}").unwrap();
        }
        line.push('\n');
        emit(&line);
    }
    line.clear();
    writeln!(
        line,
        "PV {RUN} END {} {elapsed} {free} {largest} {cpu} {bus} {bat} {ac} {chg} {temp}",
        frames.len()
    )
    .unwrap();
    emit(&line);
}
unsafe fn matrix_setup(b: &Batch) {
    ge::matrix(MatrixMode::Model, camera::model(b.scale, [0.; 3]));
}
fn psp_main() {
    unsafe {
        if SCENE == "save" && env!("PV_LINK") == "0" {
            storage::probe();
        } else if SCENE == "movie" && env!("PV_LINK") == "0" {
            game::movie();
        } else if SCENE == "play" {
            game::run();
        } else {
            benchmark();
        }
        if env!("PV_LINK") == "1" {
            sceKernelSelfStopUnloadModule(1, 0, ptr::null_mut());
        } else {
            sceKernelExitGame();
        }
    }
}
