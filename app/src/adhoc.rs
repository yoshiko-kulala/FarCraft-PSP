//! Optional creative sessions in the PBP only. Never entered by PSPLink builds.
use crate::{clock, emit, game, graphics as ge, scene::Scene};
use alloc::{boxed::Box, string::String};
use core::fmt::Write;
use farcraft::{
    crew::*,
    input::{CROSS, START},
    play::Game,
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
const BEACON: &[u8] = b"FCN1 ISLE";
type Address = [u8; 6];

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
    let mut host = Host::default();
    let mut client = Client::default();
    let mut addresses = [None; SEATS];
    let mut found = None;
    let mut joined = false;
    let mut preferred = None;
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
    let mut count = 0;
    let mut seen = 0;
    let mut meter = 0;
    g.paused = false;
    loop {
        let now = clock();
        let us = now.wrapping_sub(previous);
        previous = now;
        let input = game::read();
        let pressed = input.keys & !old;
        old = input.keys;
        if pressed & START != 0 {
            break;
        }
        for _ in 0..12 {
            let Some((addr, b)) = link.receive(&mut packet) else {
                break;
            };
            if hosting {
                if b.len() != 18 || !b.starts_with(b"FCN1") {
                    continue;
                }
                let Some(id) = addresses
                    .iter()
                    .position(|&v| v == Some(addr))
                    .or_else(|| (0..SEATS).find(|&i| !host.active(i)))
                else {
                    continue;
                };
                if let Some(reply) = host.reply(g, id, b) {
                    if addresses[id] != Some(addr) {
                        emit("FC ROOM ARRIVAL\n");
                    }
                    addresses[id] = Some(addr);
                    link.send(addr, &reply);
                    count += 1;
                }
            } else if b == BEACON && preferred.is_none_or(|a| a == addr) {
                if found.is_none() {
                    emit("FC ROOM FOUND\n");
                }
                if found.is_none() || found == Some(addr) {
                    if found.is_none() || !joined {
                        last_seen = now;
                    }
                    found = Some(addr);
                }
            } else if joined && found == Some(addr) {
                if let Some(view) = guest.as_mut() {
                    match client.accept(view, b) {
                        Ok(true) => {
                            if !refreshed {
                                emit("FC ROOM JOINED\n");
                                scene.preload_with(view.terrain, view.player.base, 6, &view.edits);
                                scene.extend(512, true);
                                refreshed = true;
                            }
                            count += 1;
                            last_seen = now;
                        }
                        Ok(false) => {
                            last_seen = now;
                        }
                        Err(_) => client.reconnect(),
                    }
                }
            }
        }
        if hosting {
            if now.wrapping_sub(last_send) >= 300000 {
                link.send([255; 6], BEACON);
                last_send = now;
            }
            acc += us.min(250000) * 60;
            while acc >= 1000000 {
                host.tick(g, input);
                acc -= 1000000;
            }
            for (i, v) in addresses.iter_mut().enumerate() {
                if !host.active(i) {
                    *v = None;
                }
            }
        } else if let Some(addr) = found {
            if pressed & CROSS != 0 && !joined {
                preferred = Some(addr);
                joined = true;
                client.reconnect();
            }
            if now.wrapping_sub(last_seen) > 3_000_000 {
                found = None;
                client.reconnect();
                emit("FC ROOM LOST\n");
            } else if joined && now.wrapping_sub(last_send) >= 30000 {
                link.send(addr, &client.request(input));
                last_send = now;
            }
        }
        let view = guest.as_deref_mut().unwrap_or(g);
        if hosting || count > 0 {
            let (faces, _) = game::frame(view, scene);
            sceGuFinish();
            scene.prepare_next(view);
            ge::wait();
            game::hud(view, us, faces, line);
        } else {
            crate::ui::loading(if found.is_none() {
                "SEARCHING ISLE   START CANCEL\0"
            } else if !joined {
                "ISLE FOUND    X JOIN    START CANCEL\0"
            } else {
                "JOINING ISLE...\0"
            });
            continue;
        }
        let players = 1 + view.visitors.len();
        if players > 1 && seen != view.edits.0.len() {
            seen = view.edits.0.len();
            line.clear();
            writeln!(line, "FC ROOM EDITS {seen} BODIES {}", view.sim.bodies).unwrap();
            emit(line);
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
            }
        }
        line.clear();
        let name = if hosting {
            "HOST"
        } else if found.is_some() {
            "GUEST"
        } else {
            "RECONNECT"
        };
        write!(line, "ISLE {name}  {players}/4   START LEAVE\0").unwrap();
        game::label(232, 17, line);
        sceGuDebugFlush();
        sceDisplayWaitVblankStart();
        sceGuSwapBuffers();
    }
    drop(link);
    line.clear();
    writeln!(line, "FC ROOM END {count} EDITS {seen}").unwrap();
    emit(line);
    g.visitors.clear();
    g.paused = true;
    g.panel = false;
    g.selected = 0;
    if refreshed {
        crate::ui::loading("RETURNING HOME...\0");
        scene.preload_with(g.terrain, g.player.base, 6, &g.edits);
        scene.extend(512, true);
    }
}
