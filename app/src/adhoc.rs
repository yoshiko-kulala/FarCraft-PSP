//! Optional local sessions in the PBP only. Never entered by PSPLink builds.
use crate::{clock, emit, game, graphics as ge, scene::Scene};
use alloc::{boxed::Box, string::String};
use core::fmt::Write;
use farcraft::{
    crew::*,
    input::{CROSS, DOWN, START, UP},
    play::Game,
    rooms::{self, Address, BEACON, QUERY, TIMEOUT_US},
};
use psp::sys::*;
// The pinned Rust bindings declare these three imports without their ABI mappers.
// The fifth to seventh arguments must be in t0..t2 for the PSP, not on the O32 stack.
// Call the library's existing EABI bridges and import stubs directly.
extern "C" {
    static __sceNetInit_stub: u8;
    static __sceNetAdhocPdpSend_stub: u8;
    static __sceNetAdhocPdpRecv_stub: u8;
    fn i5(a: u32, b: u32, c: u32, d: u32, e: u32, stub: *const u8) -> i32;
    fn i7(a: i32, b: *mut u8, c: u32, d: *const u8, e: u32, f: u32, g: i32, stub: *const u8)
        -> i32;
}
const PORT: u16 = 27841;
const ROOM_RADIUS: i32 = 6;
const ROOM_CHUNKS: usize = ((2 * ROOM_RADIUS + 1) * (2 * ROOM_RADIUS + 1)) as usize;
const LOAD_BATCH: usize = 3;

fn status_row(view: &Game, scene: &Scene) -> i32 {
    if !view.building
        && view.player.mode != farcraft::simulation::Mode::Glide
        && view.route_name.is_none()
    {
        return 17;
    }
    // Tall target panels and the route map use the second row too.
    if view.debug
        || scene.junction.is_some()
        || scene.kiln.is_some()
        || scene.harvester.is_some()
        || scene.sorter.is_some()
        || scene.den.is_some()
        || scene.seed_status.is_some()
    {
        if view.sim.blocked {
            107
        } else {
            99
        }
    } else {
        51
    }
}

#[derive(Default)]
struct Link {
    stage: u8,
    pdp: i32,
}
impl Drop for Link {
    fn drop(&mut self) {
        unsafe {
            if self.stage >= 7 {
                sceNetAdhocPdpDelete(self.pdp, 0);
            }
            if self.stage >= 6 {
                sceNetAdhocctlDisconnect();
            }
            if self.stage >= 5 {
                sceNetAdhocctlTerm();
            }
            if self.stage >= 4 {
                sceNetAdhocTerm();
            }
            if self.stage >= 3 {
                sceNetTerm();
            }
            if self.stage >= 2 {
                sceUtilityUnloadNetModule(NetModule::NetAdhoc);
            }
            if self.stage >= 1 {
                sceUtilityUnloadNetModule(NetModule::NetCommon);
            }
        }
    }
}
impl Link {
    fn check(&mut self, r: i32) -> Result<(), i32> {
        if r < 0 {
            return Err(r);
        }
        self.stage += 1;
        Ok(())
    }
    unsafe fn connect(&mut self) -> Result<(), i32> {
        self.check(sceUtilityLoadNetModule(NetModule::NetCommon))?;
        self.check(sceUtilityLoadNetModule(NetModule::NetAdhoc))?;
        self.check(i5(256 * 1024, 32, 4096, 32, 4096, &__sceNetInit_stub))?;
        self.check(sceNetAdhocInit())?;
        let mut product = SceNetAdhocctlAdhocId {
            unknown: 0,
            adhoc_id: *b"FCRT00001",
            unk: [0; 3],
        };
        self.check(sceNetAdhocctlInit(8192, 48, &mut product))?;
        self.check(sceNetAdhocctlConnect(b"FCISLES\0".as_ptr()))?;
        let start = clock();
        let mut state = 0;
        while clock().wrapping_sub(start) < 10_000_000 {
            if game::read().keys & START != 0 {
                return Err(-1);
            }
            if sceNetAdhocctlGetState(&mut state) >= 0 && state == 1 {
                let mut mac = [0; 6];
                let r = sceNetGetLocalEtherAddr(mac.as_mut_ptr());
                if r < 0 {
                    return Err(r);
                }
                self.pdp = sceNetAdhocPdpCreate(mac.as_mut_ptr(), PORT, 32768, 0);
                self.check(self.pdp)?;
                return Ok(());
            }
            sceDisplayWaitVblankStart();
        }
        Err(-2)
    }
    unsafe fn send(&self, mut target: Address, b: &[u8]) {
        i7(
            self.pdp,
            target.as_mut_ptr(),
            PORT as u32,
            b.as_ptr(),
            b.len() as u32,
            0,
            1,
            &__sceNetAdhocPdpSend_stub,
        );
    }
    unsafe fn receive<'a>(&self, b: &'a mut [u8]) -> Option<(Address, &'a [u8])> {
        let mut addr = [0; 6];
        let mut port = 0u16;
        let mut len = b.len() as i32;
        if i7(
            self.pdp,
            addr.as_mut_ptr(),
            &mut port as *mut u16 as u32,
            b.as_mut_ptr(),
            &mut len as *mut i32 as u32,
            0,
            1,
            &__sceNetAdhocPdpRecv_stub,
        ) < 0
            || port != PORT
        {
            return None;
        }
        Some((addr, b.get(..len as usize)?))
    }
}
// Present only in the separately built emulator probe. Keep the transport
// unchanged; the controller harness reads the trace from each local stdout.
fn trace_world(g: &Game, line: &mut String) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let raw = shared_state(g);
    for (index, chunk) in raw.chunks(160).enumerate() {
        line.clear();
        write!(line, "FC DATA {} {} {} ", g.ticks, index * 160, raw.len()).unwrap();
        for &b in chunk {
            line.push(HEX[(b >> 4) as usize] as char);
            line.push(HEX[(b & 15) as usize] as char);
        }
        line.push('\n');
        emit(line);
    }
}
pub unsafe fn run(g: &mut Game, scene: &mut Scene, line: &mut String, hosting: bool) {
    let mut link = Link::default();
    crate::ui::loading("AD HOC   START CANCEL\0");
    if let Err(e) = link.connect() {
        line.clear();
        writeln!(line, "FC ROOM ERROR {} {e}", link.stage).unwrap();
        emit(line);
        crate::ui::loading("AD HOC UNAVAILABLE\0");
        sceKernelDelayThread(900000);
        return;
    }
    emit(if hosting {
        "FC ROOM HOST\n"
    } else {
        "FC ROOM SEARCH\n"
    });
    let tracing = option_env!("FC_ROOM_TRACE") == Some("1") && env!("PV_LINK") == "0";
    let stride = tracing && option_env!("FC_ROOM_STRIDE") == Some("1");
    let ordinary = !tracing
        && (crate::RENDER == "stable" || cfg!(feature = "play-preview"))
        && env!("PV_LINK") == "0"
        && option_env!("FC_ROOM_LOAD") == Some("reuse");
    let reuse = ordinary || (tracing && option_env!("FC_ROOM_REUSE") == Some("1"));
    let rows = ordinary || (reuse && option_env!("FC_ROOM_ROWS") == Some("1"));
    let mut far_load = farcraft::lod::HorizonLoad::default();
    let transfer = option_env!("FC_ROOM_TRANSFER").unwrap_or("classic");
    let team = !g.bag.creative;
    let (beacon, query) = if team {
        (rooms::TEAM_BEACON, rooms::TEAM_QUERY)
    } else {
        (BEACON, QUERY)
    };
    let auto = !team && tracing && transfer == "auto";
    let packed = !team && tracing && matches!(transfer, "packed" | "paced");
    let mut host = if team {
        Host::team()
    } else if packed || auto {
        Host::packed(transfer == "paced")
    } else {
        Host::default()
    };
    let mut client = if team {
        Client::team()
    } else if packed {
        Client::packed()
    } else {
        Client::default()
    };
    let mut deltas = 0u32;
    let mut addresses = [None; SEATS];
    let mut lobby = if team {
        rooms::Lobby::team()
    } else {
        rooms::Lobby::default()
    };
    let number = 1000 + ((clock() / 1000 + g.terrain.seed % 9000) % 9000) as u16;
    let mut found = None;
    let mut joined = false;
    let mut preferred = None;
    let mut recheck = rooms::Recheck::default();
    let mut guest = if hosting {
        None
    } else {
        Some(Box::new(Game::new(g.terrain)))
    };
    let mut packet = [0; 1024];
    let mut previous = clock();
    let mut last_send = previous.wrapping_sub(500000);
    let mut last_seen = previous;
    let mut old = game::read().keys;
    let mut acc = 0;
    let mut refreshed = false;
    let mut loading = false;
    let mut retained = 0;
    let mut initial_tick = 0;
    let mut picked_at = 0;
    let mut received_at = None;
    let mut updates = 0;
    let mut lost = false;
    let mut count = 0;
    let mut seen = 0;
    let mut meter = 0;
    let mut last_pack = None;
    let (mut requests, mut wire, mut packed_pages) = (0u32, 0u64, 0u32);
    let mut traced = None;
    let mut guest_chunk = None;
    g.paused = false;
    loop {
        let now = clock();
        let us = now.wrapping_sub(previous);
        previous = now;
        let mut input = game::read();
        if stride {
            // PPSSPPHeadless --press supplies buttons only. Inject the
            // stick axis before packing the normal guest input packet.
            use farcraft::input::{CIRCLE, L, R, SQUARE};
            if input.keys == CIRCLE | R {
                input.y = -36;
            } else if input.keys == SQUARE | L {
                input.y = 36;
            }
        }
        let pressed = input.keys & !old;
        old = input.keys;
        let crafting = team && !lost && !loading && guest.as_deref().unwrap_or(g).panel;
        if pressed & START != 0 && !crafting {
            break;
        }
        let expired = !hosting && !joined && lobby.expire(now);
        for _ in 0..12 {
            let Some((addr, b)) = link.receive(&mut packet) else {
                break;
            };
            if hosting {
                if b == query {
                    let players = 1 + host.poses().count();
                    if auto {
                        link.send(addr, &rooms::packed_details(number, players));
                    }
                    let info = if team {
                        rooms::team_details(number, players)
                    } else {
                        rooms::details(number, players)
                    };
                    if !tracing {
                        if team {
                            link.send(addr, &rooms::mining_details(number, players));
                        }
                        link.send(addr, &rooms::body_details(info));
                    }
                    link.send(addr, &info);
                    continue;
                }
                if b.len() != 18 || !host.accepts(b) {
                    continue;
                }
                let Some(id) = addresses
                    .iter()
                    .position(|&v| v == Some(addr))
                    .or_else(|| (0..SEATS).find(|&i| !host.active(i)))
                else {
                    continue;
                };
                if tracing {
                    requests += 1;
                    wire += b.len() as u64;
                }
                if let Some(reply) = host.reply(g, id, b) {
                    if tracing {
                        packed_pages += reply.starts_with(b"FCN2") as u32;
                        wire += reply.len() as u64;
                    }
                    if addresses[id] != Some(addr) {
                        emit("FC ROOM ARRIVAL\n");
                    }
                    addresses[id] = Some(addr);
                    link.send(addr, &reply);
                    count += 1;
                }
            } else if !joined {
                let n = lobby.entries().len();
                if lobby.observe(now, addr, b) && lobby.entries().len() > n {
                    emit("FC ROOM FOUND\n");
                }
            } else if b.starts_with(beacon) {
                // Never let a beacon from another island change the destination,
                // or make a host that stopped answering appear responsive.
                if found.is_none() && preferred == Some(addr) {
                    if tracing {
                        if b != beacon {
                            continue;
                        }
                    } else {
                        match recheck.observe(now, preferred, addr, b, team) {
                            rooms::Notice::Ignore => continue,
                            rooms::Notice::Query => {
                                link.send(addr, query);
                                continue;
                            }
                            rooms::Notice::Bounds => client = client.with_bounds(),
                            rooms::Notice::Mining => client = client.with_mining(),
                        }
                    }
                    found = Some(addr);
                    last_seen = now;
                }
            } else if found == Some(addr) {
                if let Some(view) = guest.as_mut() {
                    // No guest mesh exists on first join. Reconnects still
                    // need a diff against the island currently on screen.
                    let installed = if refreshed {
                        client.accept(view, b)
                    } else {
                        client.accept_before_preload(view, b)
                    };
                    match installed {
                        Ok(true) => {
                            if tracing && b.starts_with(b"FCN2") {
                                deltas += 1;
                            }
                            let mining = b.starts_with(b"FCT3");
                            let bounds = mining || b.starts_with(b"FCN3") || b.starts_with(b"FCT2");
                            if !refreshed {
                                received_at = Some(clock());
                                emit("FC ROOM JOINED\n");
                                if team {
                                    if let Some(&[hx, hy, hz]) = view.visitors.first() {
                                        let [x, y, z] = view.player.xyz();
                                        line.clear();
                                        writeln!(
                                            line,
                                            "FC ROOM LANDING {} {} {}",
                                            x - hx,
                                            y - hy,
                                            z - hz
                                        )
                                        .unwrap();
                                        emit(line);
                                    }
                                }
                                if bounds {
                                    emit("FC ROOM BOUNDS\n");
                                }
                            } else if lost {
                                // REJOIN can still draw the last snapshot.
                                // Never connect that pose to the resumed room.
                                scene.fleet = Default::default();
                                emit("FC ROOM RESUMED\n");
                                if bounds {
                                    emit("FC ROOM RENEWED\n");
                                }
                            }
                            if mining && (!refreshed || lost) {
                                emit("FC ROOM MINING\n");
                            }
                            lost = false;
                            // The returning host may have loaded a different
                            // island. Never combine its edits with the old seed.
                            if !refreshed
                                || scene
                                    .stream
                                    .as_ref()
                                    .is_none_or(|s| s.terrain != view.terrain)
                            {
                                // This snapshot is the baseline for all 169
                                // chunks. Retain only edits received after it.
                                view.pending.clear();
                                far_load = Default::default();
                                let kept = if reuse && !refreshed && g.pending.is_empty() {
                                    scene.retain_island(
                                        view.terrain,
                                        view.player.base,
                                        ROOM_RADIUS,
                                        &g.edits,
                                        &view.edits,
                                        false, // Poll the link while rebuilding the horizon.
                                    )
                                } else {
                                    None
                                };
                                if kept.is_none() {
                                    scene.begin_preload(
                                        view.terrain,
                                        view.player.base,
                                        ROOM_RADIUS,
                                    );
                                }
                                retained = kept.unwrap_or(0);
                                if reuse {
                                    line.clear();
                                    writeln!(line, "FC RETAIN {retained}").unwrap();
                                    emit(line);
                                }
                                refreshed = true;
                                loading = true;
                                initial_tick = view.ticks;
                                updates = 0;
                            } else if loading {
                                updates += 1;
                            }
                            count += 1;
                            last_seen = now;
                        }
                        Ok(false) => {
                            last_seen = now;
                        }
                        Err(_) => {
                            scene.fleet = Default::default();
                            client.reconnect();
                        }
                    }
                }
            }
        }
        if hosting {
            if now.wrapping_sub(last_send) >= 300000 {
                link.send([255; 6], beacon);
                last_send = now;
            }
            acc += us.min(250000) * 60;
            while acc >= 1000000 {
                // A frame can advance several ticks. Record a timeout on
                // the exact world update, before the next FC TEAM sample.
                let visitors = if team { host.poses().count() } else { 0 };
                if tracing {
                    let before = host.building_counts(g);
                    let presses = host.building_presses(g, input);
                    let stock = host.stock_presses(g);
                    let [loaded, drained] = host.pipe_holds(g);
                    let yaw = (presses != 0).then(|| host.building_yaws(g));
                    let poses = stride.then(|| host.building_poses(g));
                    host.tick(g, input);
                    if let Some(prev) = poses {
                        let next = host.building_poses(g);
                        let mut moving = 0u8;
                        for i in 0..=SEATS {
                            if let (Some(a), Some(b)) = (prev[i], next[i]) {
                                if a[2] != b[2] && (a[0] != b[0] || a[1] != b[1]) {
                                    moving |= 1 << i;
                                }
                            }
                        }
                        if moving != 0 {
                            line.clear();
                            writeln!(line, "FC STRIDE {} {}", g.ticks, moving).unwrap();
                            emit(line);
                        }
                    }
                    let after = host.building_counts(g);
                    let mut applied = 0u8;
                    for i in 0..=SEATS {
                        if after[i].wrapping_sub(before[i]) == 1 {
                            applied |= 1 << i;
                        }
                    }
                    if loaded | drained != 0 {
                        line.clear();
                        writeln!(line, "FC PIPE {} {loaded} {drained}", g.ticks).unwrap();
                        emit(line);
                    }
                    if stock != 0 {
                        line.clear();
                        writeln!(line, "FC STOCK {} {}", g.ticks, stock).unwrap();
                        emit(line);
                    }
                    if let Some(before) = yaw {
                        let mut moving = 0u8;
                        for (i, angle) in host.building_yaws(g).into_iter().enumerate() {
                            if angle != before[i] {
                                moving |= presses & (1 << i);
                            }
                        }
                        if moving != 0 {
                            line.clear();
                            writeln!(line, "FC TURN {} {}", g.ticks, moving).unwrap();
                            emit(line);
                        }
                        line.clear();
                        writeln!(line, "FC PRESS {} {}", g.ticks, presses).unwrap();
                        emit(line);
                    }
                    if applied != 0 {
                        line.clear();
                        writeln!(line, "FC STROKE {} {}", g.ticks, applied).unwrap();
                        emit(line);
                    }
                } else {
                    host.tick(g, input);
                }
                if g.visitors.len() < visitors {
                    line.clear();
                    writeln!(
                        line,
                        "FC ROOM EXPIRED {} {}",
                        g.ticks,
                        visitors - g.visitors.len()
                    )
                    .unwrap();
                    emit(line);
                }
                acc -= 1000000;
            }
            for (i, v) in addresses.iter_mut().enumerate() {
                if !host.active(i) {
                    *v = None;
                }
            }
        } else {
            if !joined {
                if now.wrapping_sub(last_send) >= 300000 {
                    link.send([255; 6], query);
                    last_send = now;
                }
                if pressed & (DOWN | UP) != 0 {
                    lobby.cycle(pressed & DOWN != 0);
                } else if !expired && pressed & CROSS != 0 {
                    if let Some(room) = lobby.current().filter(|r| !r.full()) {
                        found = Some(room.address);
                        preferred = found;
                        joined = true;
                        picked_at = now;
                        // Select the format before sending any requests. An
                        // unanswered query keeps the original room format.
                        if auto && room.packed {
                            client = Client::packed();
                        } else if !tracing && room.mining {
                            client = client.with_mining();
                        } else if !tracing && room.bounds {
                            client = client.with_bounds();
                        }
                        client.reconnect();
                        last_seen = now;
                        last_send = now.wrapping_sub(30000);
                        line.clear();
                        writeln!(
                            line,
                            "FC ROOM PICK {} OF {}",
                            lobby.index() + 1,
                            lobby.entries().len()
                        )
                        .unwrap();
                        emit(line);
                    }
                }
                if !joined {
                    crate::ui::islands(&lobby, line);
                    continue;
                }
            }
            if let Some(addr) = recheck.fallback(now) {
                found = Some(addr);
                last_seen = now;
            }
            if let Some(addr) = found {
                if now.wrapping_sub(last_seen) > TIMEOUT_US {
                    found = None;
                    lost = true;
                    scene.fleet = Default::default();
                    if auto || !tracing {
                        client.reconnect_classic();
                    } else {
                        client.reconnect();
                    }
                    emit("FC ROOM LOST\n");
                } else if now.wrapping_sub(last_send) >= 30000 {
                    // Keep the guest alive without acting on an unseen world.
                    let pad = if count == 0 || loading || lost {
                        Default::default()
                    } else {
                        input
                    };
                    link.send(addr, &client.request(pad));
                    last_send = now;
                }
            }
        }
        let view = guest.as_deref_mut().unwrap_or(g);
        if loading {
            // Keep processing incoming pages, START and the timeout while
            // meshing. Redraw the loading screen at each quarter.
            let left = scene.load_chunks(&view.edits, LOAD_BATCH);
            if left != 0 {
                let quarter = ROOM_CHUNKS / 4;
                if left / quarter != (left + LOAD_BATCH) / quarter {
                    line.clear();
                    write!(
                        line,
                        "LOADING ISLE  {}/{ROOM_CHUNKS}   START CANCEL\0",
                        ROOM_CHUNKS - left
                    )
                    .unwrap();
                    crate::ui::loading(line);
                }
                continue;
            }
            // As in solo restores, a retained allocation must never
            // displace an edited chunk. A fresh preload can retry once.
            if retained != 0 && scene.stream.as_ref().unwrap().stats.rejected != 0 {
                retained = 0;
                view.pending.clear();
                scene.begin_preload(view.terrain, view.player.base, ROOM_RADIUS);
                emit("FC RETAIN RETRY\n");
                continue;
            }
            if rows {
                let Some(h) =
                    far_load.next_row(scene.stream.as_ref().unwrap(), |v| ge::writeback(v))
                else {
                    continue;
                };
                ge::writeback(&h.strip);
                scene.cull = true;
                scene.horizon = Some(h);
                emit("FC ROWS READY\n");
            } else {
                scene.extend(512, true);
            }
            loading = false;
            line.clear();
            writeln!(line, "FC READY {} {} {}", initial_tick, view.ticks, updates).unwrap();
            emit(line);
        }
        let status;
        if hosting || count > 0 {
            scene.guest_us = us;
            let (faces, _) = game::frame(view, scene);
            // Submit the backing before finishing the list. The CPU text
            // below uses the exact same position after the GE has finished.
            status = if !team || !view.panel || lost {
                let long = !hosting && (lost || found.is_none());
                let x = if long { 224 } else { 232 };
                let y = status_row(view, scene);
                sceGuDisable(GuState::DepthTest);
                sceGuDepthMask(1);
                crate::sky::rect(x - 8, y - 5, 476 - x, 18, 0xff322318);
                sceGuDepthMask(0);
                sceGuEnable(GuState::DepthTest);
                Some((x, y))
            } else {
                None
            };
            sceGuFinish();
            scene.prepare_next(view);
            ge::wait();
            game::draw_hud(view, us, faces, line, game::Hud::Team);
            game::building_labels(scene, line);
            if tracing {
                if let Some([cell, rider, car]) = scene.peer_cart.take() {
                    line.clear();
                    if guest_chunk != Some(view.player.base) {
                        guest_chunk = Some(view.player.base);
                        let [x, y, z] = view.player.xyz();
                        let flying = (view.player.mode == farcraft::simulation::Mode::Fly) as u8;
                        writeln!(line, "FC FOLLOW {} {cell} {x} {y} {z} {flying}", view.ticks)
                            .unwrap();
                    }
                    writeln!(line, "FC ROLL {} {cell} {rider} {car}", view.ticks).unwrap();
                    emit(line);
                }
            }
        } else {
            crate::ui::loading(if found.is_none() {
                "SEARCHING ISLE   START CANCEL\0"
            } else {
                "JOINING ISLE...\0"
            });
            continue;
        }
        let players = 1 + view.visitors.len();
        if team {
            let stock: u32 = view.bag.counts.iter().map(|&n| n as u32).sum();
            let lost_stock: u32 = view.life.lost.iter().map(|&n| n as u32).sum();
            let state = (players, stock, lost_stock, view.life.food, view.life.deaths);
            if last_pack != Some(state) {
                line.clear();
                writeln!(
                    line,
                    "FC TEAM {} {players} {stock} {lost_stock} {} {}",
                    view.ticks, view.life.food, view.life.deaths
                )
                .unwrap();
                emit(line);
                last_pack = Some(state);
            }
        }
        if players > 1 && seen != view.edits.0.len() {
            seen = view.edits.0.len();
            line.clear();
            writeln!(line, "FC ROOM EDITS {seen} BODIES {}", view.sim.bodies).unwrap();
            emit(line);
            if tracing && view.sim.nodes == 0 {
                line.clear();
                writeln!(line, "FC STAGE {} {}", view.ticks, seen).unwrap();
                emit(line);
                trace_world(view, line);
                traced = Some(view.ticks);
            }
        }
        if players > 1 && view.ticks / 60 != meter {
            meter = view.ticks / 60;
            if view.sim.nodes > 0 {
                line.clear();
                writeln!(
                    line,
                    "FC ROOM LIVE {} {} {} {}",
                    view.ticks,
                    view.sim.nodes,
                    view.sim.bodies,
                    view.total(farcraft::life::PLUME)
                )
                .unwrap();
                emit(line);
                if tracing {
                    trace_world(view, line);
                    traced = Some(view.ticks);
                }
            }
        }
        line.clear();
        let name = if hosting {
            "HOST"
        } else if !lost && found.is_some() {
            "GUEST"
        } else {
            "REJOIN"
        };
        let kind = if team { "TEAM" } else { "ISLE" };
        if hosting {
            write!(line, "{kind} {number}  {players}/4   START LEAVE\0").unwrap();
        } else {
            write!(line, "{kind} {name}  {players}/4   START LEAVE\0").unwrap();
        }
        if let Some((x, y)) = status {
            game::label(x, y, line);
        }
        sceGuDebugFlush();
        sceDisplayWaitVblankStart();
        sceGuSwapBuffers();
        if let Some(first) = received_at.take() {
            let shown = clock();
            line.clear();
            writeln!(
                line,
                "FC PRESENT {} {} {}",
                first.wrapping_sub(picked_at),
                shown.wrapping_sub(first),
                shown.wrapping_sub(picked_at)
            )
            .unwrap();
            emit(line);
        }
    }
    drop(far_load);
    drop(link);
    if tracing {
        if hosting {
            line.clear();
            writeln!(
                line,
                "FC WIRE {transfer} {requests} {count} {packed_pages} {wire}"
            )
            .unwrap();
            emit(line);
        } else if auto {
            line.clear();
            writeln!(line, "FC DELTAS {deltas}").unwrap();
            emit(line);
        }
        let world = guest.as_deref().unwrap_or(g);
        if traced != Some(world.ticks) {
            trace_world(world, line);
        }
        line.clear();
        writeln!(line, "FC FINAL {} {}", world.ticks, world.edits.0.len()).unwrap();
        emit(line);
    }
    line.clear();
    writeln!(line, "FC ROOM END {count} EDITS {seen}").unwrap();
    emit(line);
    g.clear_peers();
    g.paused = true;
    g.panel = false;
    g.selected = 0;
    if refreshed {
        crate::ui::loading("RETURNING HOME...\0");
        scene.preload_with(g.terrain, g.player.base, ROOM_RADIUS, &g.edits);
        scene.extend(512, true);
    }
}
