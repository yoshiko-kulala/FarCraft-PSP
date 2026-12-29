//! PPSSPP ONLY. CPU work on an isolated snapshot. Never commits game state or uses I/O.
use psp::sys::sceKernelDelayThread;
pub struct Load {
    cells: [u32; 256],
    pub count: u32,
    pub sum: u32,
}
impl Load {
    pub fn new() -> Self {
        Self {
            cells: core::array::from_fn(|i| (i as u32 + 1).wrapping_mul(0x9e3779b9)),
            count: 0,
            sum: 0,
        }
    }
    #[inline(never)]
    fn batch(&mut self, kind: u8) {
        let y = self.count as usize & 255;
        for j in 0..32 {
            let i = (j + y) & 255;
            let v = self.cells[i];
            let b = self.cells[(i + 1) & 255];
            let c = self.cells[(i + 16) & 255];
            let value = match kind {
                // Position / velocity with gravity and a damped ground impulse.
                2 => {
                    let mut d = (v as i16 as i32 - 11).clamp(-1200, 1200);
                    let h = (v >> 16) as i32 + d;
                    let floor = (b & 255) as i32;
                    if h < floor {
                        d = -d / 2
                    }
                    ((h.max(floor) as u32) << 16) | (d as u16 as u32)
                }
                // Neighbor scores for entity steering.
                3 => {
                    let score = |q: u32| {
                        (q & 255).abs_diff(v & 255) + ((q >> 8) & 255).abs_diff((v >> 8) & 255)
                    };
                    if score(b) < score(c) {
                        b.rotate_right(3)
                    } else {
                        c.rotate_left(5)
                    }
                }
                // Flow into lower neighbors.
                4 => {
                    let h = v & 65535;
                    h - (h.saturating_sub(b & 65535) + h.saturating_sub(c & 65535)) / 4 + 1
                }
                // Pulse propagation with attenuation.
                5 => (b & 15).max(c & 15).saturating_sub(1) | ((v ^ c).rotate_left(1) & !15),
                // Local packet delta, byte order and running checksum. No socket.
                _ => (v ^ b).swap_bytes().wrapping_add(c.rotate_left(3)),
            };
            self.cells[i] = value;
            self.sum = self.sum.rotate_left(3) ^ value;
        }
        self.count += 1;
    }
    pub unsafe fn run(&mut self, us: u32, kind: u8) -> u32 {
        if us == 0 {
            return 0;
        }
        let start = crate::clock();
        if kind == 1 {
            sceKernelDelayThread(us);
        } else {
            loop {
                self.batch(if kind == 0 {
                    2 + (self.count % 5) as u8
                } else {
                    kind
                });
                core::hint::black_box(self.sum);
                if crate::clock().wrapping_sub(start) >= us {
                    break;
                }
            }
        }
        crate::clock().wrapping_sub(start)
    }
}
