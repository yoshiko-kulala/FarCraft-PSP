use super::*;
use alloc::{vec, vec::Vec};
use farcraft_me::{trace::route, worker::Stage, Error};

struct Maps {
    near: Vec<(i8, u16)>,
    far: Vec<u16>,
}
impl Maps {
    fn new() -> Self {
        Self {
            near: vec![(-1, 0); 208 * 208],
            far: vec![0; 152 * 152],
        }
    }
    // SC-only top view, based solely on completed ME vertex buffers.
    fn publish(&mut self, t: &Task) {
        let c = t.cmd;
        if c.stage == Stage::Chunk {
            for quad in t.data.vertices_ref().chunks_exact(4) {
                let [x, h, z] = quad[0].xyz;
                let [u, _, v] = quad[3].xyz;
                if x >= u || z >= v {
                    continue;
                }
                for j in z..v {
                    for i in x..u {
                        let idx = ((c.z + 96 + j as i32) * 208 + c.x + 96 + i as i32) as usize;
                        if h > self.near[idx].0 {
                            self.near[idx] = (h, quad[0].color)
                        }
                    }
                }
            }
        } else {
            for quad in t.data.far_ref().chunks_exact(4) {
                let [x, _, z] = quad[0].xyz;
                let i = (c.x / 8 + 72 + x as i32 / 128) as usize;
                let j = (c.z / 8 + 72 + z as i32 / 128) as usize;
                self.far[j * 152 + i] = quad[0].color;
            }
        }
    }
    fn show(&self) {
        psp::dprint!("   FARCRAFT   /   MEDIA ENGINE                              PPSSPP   CORE 1\n\n   NEAR    13 x 13   /   1 m           FAR    512 m + guard   /   8 m\n");
        let ptr = unsafe { (sceGeEdramGetAddr() as u32 | 0x40000000) as *mut u32 };
        for y in 0..272 {
            for x in 0..480 {
                let at = unsafe { ptr.add(y * 512 + x) };
                let map = (32..240).contains(&y);
                let color = if map && (16..224).contains(&x) {
                    Some(self.near[(y - 32) * 208 + x - 16].1)
                } else if map && (256..464).contains(&x) {
                    Some(self.far[((y - 32) * 152 / 208) * 152 + (x - 256) * 152 / 208])
                } else {
                    None
                };
                let px = if let Some(v) = color {
                    let v = v as u32;
                    0xff000000 | ((v & 31) << 3) | ((v & 0x7e0) << 5) | ((v & 0xf800) << 8)
                } else if unsafe { at.read_volatile() } != 0 {
                    if y < 13 {
                        0xffc4ff65
                    } else {
                        0xffe8e8e8
                    }
                } else if (248..252).contains(&y) && (16..464).contains(&x) {
                    0xffc4ff65
                } else {
                    0xff231812
                };
                unsafe {
                    at.write_volatile(px);
                }
            }
        }
        emit("MAP ready\n");
        unsafe {
            sceDisplayWaitVblankStart();
            sceDisplayWaitVblankStart();
            sceIoDevctl(
                c"emulator:".as_ptr().cast(),
                0x20,
                core::ptr::null_mut(),
                0,
                core::ptr::null_mut(),
                0,
            );
        }
    }
}
fn clock() -> u64 {
    unsafe { sceKernelGetSystemTimeWide() as u64 }
}
pub fn check(q: &mut Queue<Box<Task>, ppsspp::Me, 4>, cpu: &mut Task) -> Option<()> {
    let mut pool: Vec<_> = (0..4).map(|_| Box::new(Task::new(cpu.cmd))).collect();
    let mut maps = Maps::new();
    for side in [9, 13, 17] {
        for far in [256, 512, 1024] {
            let mut count = 0;
            let mut retired = 0;
            for batch in route(side, far) {
                let mut seen = 0;
                let start = clock();
                let mut pending = batch.jobs.iter();
                if batch.name == "jump" {
                    q.change_world();
                }
                if batch.name == "stop" {
                    for group in batch.jobs.chunks(4) {
                        let mut ids = Vec::new();
                        for cmd in group {
                            let mut t = pool.pop()?;
                            t.cmd = *cmd;
                            ids.push(q.submit(t, clock() + 3_000_000).ok()?);
                        }
                        if retired == 0 {
                            q.poll(clock());
                        }
                        for id in ids {
                            if !q.cancel(id) {
                                return None;
                            }
                        }
                        while q.active() > 0 {
                            if let Some(r) = q.poll(clock()) {
                                if r.status != Err(Error::Cancelled) {
                                    return None;
                                }
                                retired += 1;
                                pool.push(r.buffer);
                            } else {
                                unsafe {
                                    sceKernelDelayThread(100);
                                }
                            }
                            if clock() > start + 3_000_000 {
                                return None;
                            }
                        }
                    }
                    continue;
                }
                while seen < batch.jobs.len() {
                    while !pool.is_empty() {
                        let Some(c) = pending.next() else { break };
                        let mut t = pool.pop()?;
                        t.cmd = *c;
                        q.submit(t, clock() + 3_000_000).ok()?;
                    }
                    if let Some(reply) = q.poll(clock()) {
                        reply.status.ok()?;
                        cpu.cmd = batch.jobs[seen];
                        cpu.execute().ok()?;
                        if !reply.buffer.same(cpu) {
                            return None;
                        }
                        if side == 13 && far == 512 && batch.name == "cold" {
                            maps.publish(&reply.buffer);
                        }
                        pool.push(reply.buffer);
                        seen += 1;
                        count += 1;
                    } else {
                        unsafe {
                            sceKernelDelayThread(100);
                        }
                    }
                    if clock() > start + 120_000_000 {
                        return None;
                    }
                }
                emit(&format!("STREAM {} jobs={seen}\n", batch.name));
            }
            emit(&format!(
                "STREAM OK side={side} far={far} matched={count} cancelled={retired}\n"
            ));
        }
    }
    maps.show();
    Some(())
}
