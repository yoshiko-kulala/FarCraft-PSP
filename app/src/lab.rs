//! PPSSPP ONLY. All I/O and graphics stay on the main CPU.
#[path = "load_lab.rs"]
mod load_lab;
use super::{clock, emit, game, graphics as ge, scene::Scene, storage, ui};
use alloc::{format, string::String};
use core::ptr;
use farcraft::{input::*, play::Game, simulation::Mode as Travel, terrain::Terrain};
use farcraft_me::game::{Mode, Packet, Pipeline, Timer};
use psp::sys::*;

#[cfg(feature = "me-game")]
type WireTask = Packet;
#[cfg(feature = "me-game")]
#[path = "../../experiments/media-engine/psp-me-sys/ppsspp.rs"]
mod ppsspp;
#[cfg(feature = "me-game")]
type Driver = ppsspp::Me;
#[cfg(not(feature = "me-game"))]
type Driver = farcraft_me::Cpu<alloc::boxed::Box<Packet>>;
pub type GamePipe = Pipeline<Driver>;
pub unsafe fn emulator() -> bool {
    let mut id = 0u32;
    sceIoDevctl(
        c"emulator:".as_ptr().cast(),
        3,
        ptr::null_mut(),
        0,
        ptr::addr_of_mut!(id).cast(),
        4,
    ) >= 0
        && id == 1
}
pub unsafe fn plan() -> Option<[u8; 20]> {
    let f = sceIoOpen(c"ms0:/FCPLAN.BIN".as_ptr().cast(), IoOpenFlags::RD_ONLY, 0);
    if f.0 < 0 {
        return None;
    }
    let mut p = [0; 20];
    let ok = sceIoRead(f, p.as_mut_ptr().cast(), 20) >= 8;
    sceIoClose(f);
    ok.then_some(p)
}
fn now() -> u64 {
    unsafe { sceKernelGetSystemTimeWide() as u64 }
}
fn idle() {
    unsafe {
        sceKernelDelayThread(60);
    }
}
pub unsafe fn attach(batch: usize, split: bool, lock: bool) -> GamePipe {
    #[cfg(feature = "me-game")]
    let backend = Driver::boot();
    #[cfg(not(feature = "me-game"))]
    let backend: Option<Driver> = None;
    let mode = if backend.is_none() {
        Mode::Cpu
    } else if split {
        Mode::Split
    } else {
        Mode::Full
    };
    emit(&format!(
        "LAB PPSSPP ONLY core={} mode={mode:?} batch={batch} lock={}\n",
        backend.is_some() as u8,
        lock as u8
    ));
    let mut l = GamePipe::new(backend, mode, batch, Timer { now, idle });
    l.lockstep = lock;
    l
}
pub unsafe fn finish(scene: &mut Scene) {
    let l = scene.lab.as_mut().unwrap();
    let stopped = l.stop();
    #[cfg(feature = "me-game")]
    let stack = if stopped && l.mode != Mode::Cpu {
        ppsspp::stack_high_water()
    } else {
        0
    };
    #[cfg(not(feature = "me-game"))]
    let stack = 0;
    let s = l.stats;
    emit(&format!("LAB END sent={} done={} cpu={} cols={} chunks={} far={} scfar={} cancelled={} stale={} waste={} errors={} fallback={} pending={} stack={} stopped={}\n",
    s.sent,s.done,s.cpu,s.columns,s.chunks,s.patches,s.cpu_far,s.cancelled,s.stale,s.waste,s.errors,s.fallback,l.pending(),stack,stopped as u8));
}
pub unsafe fn hud(scene: &Scene, dt: u32, cpu: u32) {
    let l = scene.lab.as_ref().unwrap();
    let s = l.stats;
    let h = scene.horizon.as_ref().unwrap();
    let text=format!("PPSSPP ONLY   {} FPS   SC {} US\nME {} / {}  Q {}  WAIT {} MS\nCH {}  FAR {}  FILL {}  {} KB\0",
        1_000_000/dt.max(1),cpu,s.done,s.sent,l.pending(),s.wait_us/1000,s.chunks+s.cpu,s.patches+s.cpu_far,h.fallback,s.peak_bytes/1024);
    game::label(14, 94, &text);
}
unsafe fn write_frame(fd: SceUid, index: usize) -> bool {
    // The normal 8888 renderer alternates the two buffers starting at VRAM offset zero.
    let size = 512 * 272 * 4;
    let base = sceGeEdramGetAddr().add(index % 2 * size);
    sceIoWrite(fd, base.cast(), size) == size as i32
}
unsafe fn load(scene: &mut Scene, g: &Game, r: i32, far: i32) {
    let t = now();
    scene.preload_with(g.terrain, g.player.base, r, &g.edits);
    let mid = now();
    scene.extend(far, true);
    let l = scene.lab.as_ref().unwrap();
    emit(&format!(
        "LAB LOAD seed={} near_us={} far_us={} buffer={} resident={}\n",
        g.terrain.seed,
        mid - t,
        now() - mid,
        l.buffer_bytes(),
        scene.stream.as_ref().unwrap().bytes() + scene.horizon.as_ref().unwrap().bytes()
    ));
}
unsafe fn replay(p: [u8; 20], scene: &mut Scene, fd: SceUid) -> Result<(), &'static str> {
    let [kind, r, d, _, _, _, show, n, _, flags, ..] = p;
    let opt = p[12];
    let extra = p[13] as u32 * 1000;
    let mut load_work = load_lab::Load::new();
    let mut samples = alloc::vec::Vec::<[u32; 28]>::with_capacity(496);
    let seed = if p[15] == 0 { 7 } else { p[15] as u32 };
    let capture = flags & 1 == 0;
    let mut rows = alloc::vec::Vec::<[u32; 48]>::with_capacity(496);
    let far = [256, 512, 1024, 2048][d as usize];
    let mut g = Game::new(Terrain::islands(seed));
    let r = r as i32;
    ui::loading("PPSSPP ONLY   /   GENERATING...\0");
    if capture && !write_frame(fd, 0) {
        return Err("title");
    }
    let tour = kind == 0;
    if !tour {
        g.route("high");
        if kind == 6 {
            g.player.base = [0; 2];
        }
    }
    load(scene, &g, r, far);
    let mut text = String::with_capacity(512);
    let mut saved = None;
    let mut broken = 0;
    let mut placed = 0;
    let mut landed = false;
    let frames = if tour {
        495
    } else if kind == 6 && n == 0 {
        480
    } else {
        n.max(1) as usize
    };
    let mut last = clock();
    let mut total = 0u64;
    let mut fill = 0usize;
    let mut max_fill = 0usize;
    let mut previous = g.player.xyz();
    let mut walked = false;
    let mut turn = false;
    let mut high = false;
    let mut flips = 0;
    let align = clock();
    if opt & 2 != 0 {
        sceDisplayWaitVblankStart();
    }
    let align_us = clock().wrapping_sub(align);
    let mut last_flip = clock();
    for i in 0..frames {
        ge::reset_frame();
        let l = scene.lab.as_mut().unwrap();
        l.meter = Default::default();
        let prev_wait = l.stats.wait_us;
        let prev_done = l.stats.done;
        let prev_sent = l.stats.sent;
        let before_depth = l.pending();
        let start = clock();
        let batches = load_work.count;
        let mut work_us = 0;
        if opt & 16 == 0 {
            work_us = load_work.run(extra, p[14]);
        }
        let edits_before = g.edit_count;
        let mut phase = "range";
        if tour {
            match i {
                0..=59 => {
                    g.player.pitch = -0.72;
                    phase = if i < 20 { "break" } else { "place" };
                    for t in i * 2..i * 2 + 2 {
                        g.tick(Input::build(t as u32));
                    }
                    if i < 20 {
                        broken += g.edit_count - edits_before
                    } else {
                        placed += g.edit_count - edits_before
                    }
                }
                60..=107 => {
                    phase = "walk";
                    g.building = false;
                    g.player.pitch = -0.18;
                    let keys = if i >= 86 { CIRCLE } else { 0 };
                    g.advance(33334, |_| Input {
                        x: 0,
                        y: -124,
                        keys,
                    });
                    walked |= g.player.xyz() != previous;
                    turn |= g.player.yaw.abs() > 0.2;
                }
                108 => {
                    phase = "save";
                    let seq = storage::write(&g).map_err(|_| "save")?;
                    saved = Some(farcraft::save::encode(&g, seq));
                    emit(&format!("LAB SAVE seq={seq} edits={}\n", g.edits.0.len()));
                    g.paused = true;
                    g.selected = 3;
                }
                109..=116 => phase = "save",
                117 => {
                    phase = "world";
                    storage::vacant(1).map_err(|_| "occupied")?;
                    g = Game::new(Terrain::islands(73));
                    g.bind(1);
                    load(scene, &g, r, far);
                    storage::write(&g).map_err(|_| "world2")?;
                    emit("LAB WORLD slot=1 seed=73\n");
                }
                118..=130 => phase = "world",
                131 => {
                    phase = "load";
                    let (snap, _) = storage::load(0).map_err(|_| "load")?;
                    let seq = snap.sequence;
                    snap.restore(&mut g);
                    g.bind(0);
                    if saved.as_deref() != Some(farcraft::save::encode(&g, seq).as_slice()) {
                        return Err("restore");
                    }
                    load(scene, &g, r, far);
                    emit("LAB LOAD_OK slot=0 restored=1\n");
                }
                132..=139 => phase = "load",
                _ => {
                    if i == 140 {
                        g.paused = false;
                        g.building = false;
                        g.route("high");
                        if kind == 6 {
                            g.player.base = [0; 2];
                        }
                    }
                    if i < 315 {
                        phase = "glide";
                        let a = (i - 140) as f32 / 175.;
                        g.player.yaw = 0.9 * libm::sinf(a * 4.);
                        g.player.pitch = -0.48 - 0.24 * libm::sinf(a * 3.);
                        high |= g.player.pos[1] > 180. && g.player.mode == Travel::Glide;
                    } else {
                        phase = if landed { "land" } else { "dive" };
                        g.route_name = Some("dive");
                        g.player.pitch = if landed { -0.18 } else { -0.76 };
                    }
                    g.advance(33334, |_| Input::default());
                    if i >= 315 && g.player.mode == Travel::Walk && g.player.grounded {
                        landed = true;
                    }
                }
            }
        } else if kind == 6 {
            // Extra camera stress. Out and back at 100 m/s, orbit, reverse,
            // then stop. This does not replace the gameplay replay.
            let k = (i.min(216) as i32 - 108).unsigned_abs();
            let t = (108 - k) as f32;
            let dir = if i < 108 {
                1.
            } else if i < 216 {
                -1.
            } else {
                0.
            };
            g.player.yaw = t * 0.074 + if i >= 108 { core::f32::consts::PI } else { 0. };
            g.player.pitch = -1.47 + 0.94 * libm::cosf(t * 0.058).abs();
            let pos = 8. + t * 100. / 30.;
            g.player.base = [(pos / 16.) as i32, 0];
            g.player.pos = [pos % 16., 215. - 128. * libm::sinf(t * 0.029), 8.];
            g.player.velocity = [dir * 100., -dir * 111.36 * libm::cosf(t * 0.029), 0.];
            if i < 216 && i % 6 == 0 {
                g.modify(
                    [16 * g.player.base[0] + 15, 80, if i < 108 { 1 } else { 2 }],
                    if i % 24 == 0 { 15 } else { 10 },
                );
            }
            phase = "reverse";
        } else if (kind == 2 || kind == 4) && i < 180 {
            let u = i % 30;
            let speed = [0., 5., 15., 30., 60., 100.][(i / 30) % 6];
            let dir = if u < 10 {
                0.
            } else if u < 18 {
                0.7853982
            } else if u < 26 {
                3.1415927
            } else {
                0.
            };
            let v = if u >= 26 { 0. } else { speed };
            g.player.yaw = dir;
            let (x, z) = libm::sincosf(dir);
            g.player.velocity = [v * x, -4., -v * z];
            for (axis, velocity) in [(0, v * x), (2, -v * z)] {
                let b = axis / 2;
                g.player.pos[axis] += velocity / 30.;
                let offset = libm::floorf(g.player.pos[axis] / 16.) as i32;
                g.player.base[b] += offset;
                g.player.pos[axis] -= (offset * 16) as f32;
            }
            g.player.pos[1] = 145. + 25. * libm::sinf(i as f32 / 30.);
            if u == 14 {
                let [a, b] = g.player.base;
                g.modify([16 * a + 7, 75, 16 * b + 8], 10);
            }
            phase = "stress";
        } else if kind == 4 || kind == 5 {
            phase = "idle";
            g.player.velocity = [0.; 3];
        } else {
            g.advance(33334, |_| Input::default());
            g.player.pitch = -0.47;
        }
        previous = g.player.xyz();
        let logic = clock().wrapping_sub(start);
        scene.lab.as_mut().unwrap().budget.elapsed = logic;
        let (faces, _) = game::frame(&mut g, scene);
        sceGuFinish();
        let finish = clock().wrapping_sub(start);
        scene.prepare_next(&g);
        if opt & 16 != 0 {
            work_us = load_work.run(extra, p[14]);
        }
        let sc = clock().wrapping_sub(start);
        ge::wait();
        let t = clock();
        let gpu = t.wrapping_sub(start);
        let dt = t.wrapping_sub(last);
        last = t;
        game::hud(&g, dt, faces, &mut text);
        if show != 0 {
            hud(scene, dt, sc);
        }
        let hud_end = clock().wrapping_sub(start);
        sceDisplayWaitVblankStart();
        let flip = clock().wrapping_sub(start);
        sceGuSwapBuffers();
        let elapsed = clock().wrapping_sub(start);
        let cadence = start.wrapping_add(elapsed).wrapping_sub(last_flip);
        last_flip = start.wrapping_add(elapsed);
        total += elapsed as u64;
        let l = scene.lab.as_mut().unwrap();
        l.presented();
        let s = l.stats;
        let fallback = scene.horizon.as_ref().unwrap().fallback;
        fill += fallback;
        max_fill = max_fill.max(fallback);
        let [calls, refs, tris, indexed] = ge::draws();
        let [matrices, textures, wb] = ge::counters();
        let [begin, vis, visible] = scene.timing;
        let list = begin.wrapping_sub(start);
        let m = l.meter;
        let dt = finish.saturating_sub(list);
        let fence = gpu.saturating_sub(finish);
        let predicted = l.budget.prior_ge;
        l.budget.prior_sc =
            (l.budget.prior_sc * 2 + dt + list.saturating_sub(logic + m.apply) + 100) / 3;
        l.budget.prior_ge = (l.budget.prior_ge + fence * 3) / 4;
        samples.push([
            m.detail[0],
            m.detail[1],
            m.detail[2],
            m.detail[3],
            m.detail[4],
            m.seam,
            m.flush,
            m.shaded,
            m.deferred,
            m.forced,
            m.cap,
            m.far_count,
            m.ready,
            m.bypass,
            m.estimate,
            work_us,
            load_work.count - batches,
            load_work.sum,
            cadence,
            predicted,
            if i == 0 { align_us } else { 0 },
            g.player.yaw.to_bits(),
            g.player.pitch.to_bits(),
            scene.horizon.as_ref().unwrap().deferred as u32,
            ge::types(),
            scene.reduced[0],
            scene.reduced[1],
            scene.reduced[2],
        ]);
        let [x, y, z] = g.player.xyz();
        rows.push([
            i as u32,
            x as u32,
            y as u32,
            z as u32,
            logic,
            list - logic,
            vis,
            finish - list - vis,
            sc - finish,
            gpu - sc,
            hud_end - gpu,
            flip - hud_end,
            elapsed - flip,
            elapsed,
            m.send,
            m.collect,
            m.apply,
            m.copy,
            (s.wait_us - prev_wait) as u32,
            m.moved,
            wb,
            (s.peak_bytes + scene.packets.bytes() + scene.groups.as_ref().map_or(0, |g| g.bytes()))
                as u32,
            scene.vertex_count as u32,
            refs,
            tris,
            calls,
            indexed,
            matrices,
            textures,
            visible,
            s.sent - prev_sent,
            s.done - prev_done,
            before_depth as u32,
            l.pending() as u32,
            s.cpu,
            s.chunks,
            s.patches,
            s.cpu_far,
            s.cancelled,
            s.stale,
            fallback as u32,
            scene.gaps,
            m.skips,
            m.blocked,
            m.rejected,
            m.max_depth,
            m.speculative,
            scene.stream.as_ref().unwrap().pending() as u32,
        ]);
        if capture && kind != 3 && !write_frame(fd, i + 1) {
            return Err("capture");
        }
        flips += 1;
        if capture {
            emit(&format!("LAB FRAME {i} {phase} {x} {y} {z} {faces} {sc} {elapsed} {} {} {} {} {} {fallback} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}\n",
            s.sent,s.done,s.cpu,s.chunks,s.patches,s.cpu_far,s.cancelled,s.fallback,l.pending(),s.busy_us,s.wait_us,s.screen_us,s.screen_n,s.peak_bytes,scene.gaps,s.oldest_us,s.max_pending,s.bytes,s.peak_vertices,scene.stream.as_ref().unwrap().pending()));
        }
    }
    // Keep file and console writes out of the silent measurement loop.
    let stats = sceIoOpen(
        c"ms0:/FCSTATS.BIN".as_ptr().cast(),
        IoOpenFlags::WR_ONLY | IoOpenFlags::CREAT | IoOpenFlags::EXCL,
        0o600,
    );
    if stats.0 < 0 {
        return Err("stats open");
    }
    let bytes = core::mem::size_of_val(rows.as_slice());
    let written = sceIoWrite(stats, rows.as_ptr().cast(), bytes);
    sceIoClose(stats);
    if written != bytes as i32 {
        return Err("stats write");
    }
    let fd2 = sceIoOpen(
        c"ms0:/FCTIMES.BIN".as_ptr().cast(),
        IoOpenFlags::WR_ONLY | IoOpenFlags::CREAT | IoOpenFlags::EXCL,
        0o600,
    );
    if fd2.0 < 0 {
        return Err("times");
    }
    let bytes = core::mem::size_of_val(samples.as_slice());
    let wrote = sceIoWrite(fd2, samples.as_ptr().cast(), bytes);
    sceIoClose(fd2);
    if wrote != bytes as i32 {
        return Err("times write");
    }
    emit(&format!("LAB PLAY walk={} rotate={} break={broken} place={placed} high={} landed={} frames={flips} elapsed={total} fill={fill} maxfill={max_fill} gaps={}\n",walked as u8,turn as u8,high as u8,landed as u8,scene.gaps));
    if tour && !(walked && turn && broken > 0 && placed > 0 && high && landed) {
        return Err("tour");
    }
    Ok(())
}
pub unsafe fn run(mut p: [u8; 20]) {
    let grouped = p[8] & 128 != 0;
    p[8] &= 127;
    if p[10] > 5
        || p[11] > 6
        || p[13] > 5
        || p[14] > 6
        || p[0] > 6
        || !matches!(p[8], 0 | 1 | 2 | 3 | 4 | 8)
        || !matches!(p[1], 4 | 6 | 8)
        || p[2] > 3
        || !matches!(p[3], 1 | 2 | 4 | 8 | 16)
    {
        emit("LAB FAIL plan\n");
        return;
    }
    let fd = sceIoOpen(
        c"ms0:/FCFRAMES.RAW".as_ptr().cast(),
        IoOpenFlags::WR_ONLY | IoOpenFlags::CREAT | IoOpenFlags::EXCL,
        0o600,
    );
    if fd.0 < 0 {
        emit("LAB FAIL open\n");
        return;
    }
    ge::init(false);
    let mut scene = Scene::new();
    scene.flags = p[9];
    scene.draw_flags = p[16];
    scene.groups = grouped.then(Default::default);
    scene.lab = Some(attach(p[3] as usize, p[4] != 0, p[5] != 0));
    if p[8] != 0 {
        scene
            .lab
            .as_mut()
            .unwrap()
            .parallel(p[8] as usize, p[9] & 32 != 0);
    }
    let l = scene.lab.as_mut().unwrap();
    l.budget.policy = p[10];
    l.budget.limit = p[11] as u32 * 250;
    l.budget.offload = p[12] & 1 != 0;
    l.budget.prior_ge = 8000;
    l.budget.prior_sc = 4000;
    if let Err(reason) = replay(p, &mut scene, fd) {
        emit(&format!("LAB FAIL {reason}\n"));
    }
    sceIoClose(fd);
    finish(&mut scene);
    sceGuTerm();
}
