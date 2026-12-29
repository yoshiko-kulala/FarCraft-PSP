//! Fixed 60 Hz simulation. World positions retain fractional precision near the map limits.
use crate::{
    input::*,
    stream::Key,
    terrain::{Terrain, HEIGHT, LIMIT},
};
pub const DT: f32 = 1. / 60.;
pub const BODY: f32 = 1.78;
pub const RADIUS: f32 = 0.285;
pub trait Blocks {
    fn block(&self, x: i32, y: i32, z: i32) -> u8;
}
impl Blocks for Terrain {
    fn block(&self, x: i32, y: i32, z: i32) -> u8 {
        (*self).block(x, y, z)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Walk,
    Fly,
    Glide,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Player {
    pub base: Key,
    pub pos: [f32; 3],
    pub velocity: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub mode: Mode,
    pub grounded: bool,
    pub sensitivity: u8,
    pub impacts: u32,
}
impl Player {
    pub fn spawn(w: &impl Blocks, near: Key) -> Self {
        let mut p = Self {
            base: near,
            pos: [8.5, 1., 8.5],
            velocity: [0.; 3],
            yaw: 0.,
            pitch: -0.11,
            mode: Mode::Walk,
            grounded: true,
            sensitivity: 3,
            impacts: 0,
        };
        // Search outward from the centre for an exposed dry column, avoiding canopies.
        let mut best = 1000;
        for z in 0i32..16 {
            for x in 0i32..16 {
                let dist = (x - 8).abs() + (z - 8).abs();
                if dist >= best {
                    continue;
                }
                let wx = near[0] * 16 + x;
                let wz = near[1] * 16 + z;
                for y in (0..HEIGHT).rev() {
                    let m = w.block(wx, y, wz);
                    if m == 0 {
                        continue;
                    }
                    let score = dist + if matches!(m, 5 | 6 | 7 | 11) { 100 } else { 0 };
                    if score < best {
                        p.pos = [x as f32 + 0.5, (y + 1) as f32, z as f32 + 0.5];
                        best = score;
                    }
                    break;
                }
            }
        }
        p
    }
    pub fn eye(self) -> [f32; 3] {
        [self.pos[0], self.pos[1] + 1.59, self.pos[2]]
    }
    pub fn direction(self) -> [f32; 3] {
        let (s, c) = libm::sincosf(self.yaw);
        let (t, h) = libm::sincosf(self.pitch);
        [s * h, t, -c * h]
    }
    pub fn xyz(self) -> [i32; 3] {
        let [x, y, z] = self.pos.map(|f| libm::floorf(f) as i32);
        [self.base[0] * 16 + x, y, self.base[1] * 16 + z]
    }
    fn bounds(&self, [x, y, z]: [f32; 3]) -> ([i32; 3], [i32; 3]) {
        let to_world = |a: f32, b: f32, c: f32| {
            [
                self.base[0] * 16 + libm::floorf(a) as i32,
                libm::floorf(b) as i32,
                self.base[1] * 16 + libm::floorf(c) as i32,
            ]
        };
        (
            to_world(x - RADIUS, y + 0.0001, z - RADIUS),
            to_world(x + RADIUS, y + BODY - 0.0001, z + RADIUS),
        )
    }
    pub fn overlaps(self, cell: [i32; 3]) -> bool {
        let (lo, hi) = self.bounds(self.pos);
        (0..3).all(|i| (lo[i]..=hi[i]).contains(&cell[i]))
    }
    pub fn blocked(&self, w: &impl Blocks, pos: [f32; 3]) -> bool {
        if pos[1] < 0. || pos[1] > 384. {
            return true;
        }
        let (lo, hi) = self.bounds(pos);
        for x in lo[0]..=hi[0] {
            for z in lo[2]..=hi[2] {
                if x.abs() > LIMIT || z.abs() > LIMIT {
                    return true;
                }
                for y in lo[1]..=hi[1] {
                    let m = w.block(x, y, z);
                    if m != 0 && m != crate::motion::OPEN && !crate::fluid::liquid(m) {
                        return true;
                    }
                }
            }
        }
        false
    }
    fn rebase(&mut self) {
        for (i, d) in [(0, 0), (1, 2)] {
            let shift = libm::floorf(self.pos[d] / 16.) as i32;
            self.base[i] += shift;
            self.pos[d] -= (shift * 16) as f32;
        }
    }
    pub fn switch(&mut self, mode: Mode) {
        self.mode = mode;
        self.velocity = [0.; 3];
        self.grounded = false;
    }
    pub fn tick(&mut self, w: &impl Blocks, pad: Input, pressed: u16) {
        let turn = self.sensitivity as f32 * 0.013;
        self.yaw += pad.axis(CIRCLE, SQUARE) * turn;
        if self.yaw.abs() > core::f32::consts::PI {
            self.yaw -= core::f32::consts::TAU * self.yaw.signum();
        }
        self.pitch = (self.pitch + pad.axis(TRIANGLE, CROSS) * turn * 0.77).clamp(-1.5, 1.5);
        if self.mode == Mode::Glide {
            self.steer(w, pad);
            return;
        }
        let (s, c) = libm::sincosf(self.yaw);
        let [x, z] = pad.stick();
        let speed = if self.mode == Mode::Fly {
            14.
        } else if pad.keys & L != 0 {
            7.
        } else {
            4.8
        };
        self.velocity[0] = (c * x - s * z) * speed;
        self.velocity[2] = (s * x + c * z) * speed;
        if self.mode == Mode::Fly {
            self.velocity[1] = pad.axis(R, L) * speed;
        } else {
            if self.grounded && pressed & R != 0 {
                self.velocity[1] = 8.2;
                self.grounded = false;
            }
            let [x, y, z] = self.xyz();
            if matches!(w.block(x, y, z), 5 | 62) {
                self.velocity[1] = if pad.keys & R != 0 {
                    4.
                } else {
                    (self.velocity[1] - 6. * DT).max(-2.)
                };
            } else {
                self.velocity[1] = (self.velocity[1] - 22. * DT).max(-38.);
            }
        }
        self.integrate(w);
    }
    pub(crate) fn integrate(&mut self, w: &impl Blocks) {
        // Steps no longer than 0.25 m prevent high-speed tunnelling.
        let n = libm::ceilf(self.velocity.iter().map(|v| v.abs()).fold(0., f32::max) * DT * 4.)
            .max(1.) as usize;
        for _ in 0..n {
            for axis in [0, 2, 1] {
                let delta = self.velocity[axis] * DT / n as f32;
                if delta == 0. {
                    continue;
                }
                let mut next = self.pos;
                next[axis] += delta;
                if !self.blocked(w, next) {
                    self.pos = next;
                    if axis == 1 {
                        self.grounded = false;
                    }
                } else {
                    if axis != 1 && self.mode == Mode::Walk && self.grounded {
                        let mut up = self.pos;
                        up[1] += 1.;
                        next[1] += 1.;
                        if !self.blocked(w, up) && !self.blocked(w, next) {
                            self.pos = next;
                            continue;
                        }
                    }
                    if axis == 1 && delta < 0. {
                        self.grounded = true;
                        self.pos[1] = libm::floorf(self.pos[1] + 0.0001);
                    } else {
                        self.impacts += 1;
                    }
                    self.velocity[axis] = 0.;
                }
            }
            self.rebase();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    struct Stair;
    impl Blocks for Stair {
        fn block(&self, _x: i32, y: i32, z: i32) -> u8 {
            (y <= if z < 2 {
                4
            } else if z < 6 {
                1
            } else {
                0
            }) as u8
        }
    }
    #[test]
    fn steps_wall_jump_fall() {
        let mut p = Player::spawn(&Stair, [0, 0]);
        for _ in 0..130 {
            p.tick(
                &Stair,
                Input {
                    y: -127,
                    ..Input::default()
                },
                0,
            );
        }
        assert_eq!(p.pos[1], 2.);
        assert!(p.pos[2] >= 2. + RADIUS && p.pos[2] < 2.5);
        p.tick(&Stair, Input::default(), R);
        for _ in 0..18 {
            p.tick(&Stair, Input::default(), 0);
        }
        assert!(p.pos[1] > 3.);
        for _ in 0..100 {
            p.tick(&Stair, Input::default(), 0);
        }
        assert_eq!(p.pos[1], 2.);
        assert!(p.grounded);
    }
    #[test]
    fn large_coordinates_and_replay() {
        let t = Terrain::classic(7);
        let mut a = Player::spawn(&t, [-6_000_000, 6_000_000]);
        let mut b = a;
        assert!(!a.blocked(&t, a.pos));
        let mut old = 0;
        for i in 0..420 {
            let p = Input::demo(i);
            a.tick(&t, p, p.keys & !old);
            b.tick(&t, Input::unpack(p.pack()), p.keys & !old);
            assert_eq!(a, b);
            assert!(!a.blocked(&t, a.pos));
            old = p.keys;
        }
        a.switch(Mode::Fly);
        a.pos[1] = 100.;
        let z = a.pos[2];
        a.tick(
            &t,
            Input {
                y: -127,
                ..Input::default()
            },
            0,
        );
        assert!(a.pos[2] != z);
    }
}
