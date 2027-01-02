//! Fixed 60 Hz simulation. World positions retain fractional precision near the map limits.
use crate::{
    input::*,
    stream::Key,
    terrain::{Terrain, HEIGHT, LIMIT},
};
pub const DT: f32 = 1. / 60.;
pub const BODY: f32 = 1.78;
pub const RADIUS: f32 = 0.285;

fn solid(id: u8) -> bool {
    id != 0 && id != crate::motion::OPEN && !crate::fluid::liquid(id)
}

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
// Emit a diamond of each radius, breaking ties by z, then x.
// A one-cell apron belongs to the neighbouring chunks.
fn spawn_columns(apron: bool) -> impl Iterator<Item = [i32; 2]> {
    let min = if apron { -1 } else { 0 };
    let max = 15 - min;
    (0i32..=2 * (8 - min)).flat_map(move |dist| {
        (min.max(8 - dist)..=max.min(8 + dist)).flat_map(move |z| {
            let dx = dist - (z - 8).abs();
            core::iter::once(8 - dx)
                .chain((dx > 0).then_some(8 + dx))
                .filter_map(move |x| {
                    ((min..=max).contains(&x)
                        && (!apron || x == min || x == max || z == min || z == max))
                        .then_some([x, z])
                })
        })
    })
}
impl Player {
    pub(crate) fn on_ground(base: Key, pos: [f32; 3]) -> Self {
        Self {
            base,
            pos,
            velocity: [0.; 3],
            yaw: 0.,
            pitch: -0.11,
            mode: Mode::Walk,
            grounded: true,
            sensitivity: 3,
            impacts: 0,
        }
    }
    pub fn spawn(w: &impl Blocks, near: Key) -> Self {
        Self::spawn_avoiding(w, near, |_| false)
    }

    pub(crate) fn spawn_avoiding(
        w: &impl Blocks,
        near: Key,
        occupied: impl Fn([i32; 3]) -> bool,
    ) -> Self {
        // Visit columns by increasing Manhattan distance, preserving the old
        // z/x tie break. Include the apron if only hot or occupied sites exist.
        let mut best = 5;
        let mut result = Self::on_ground(near, [8.5, 1., 8.5]);
        for apron in [false, true] {
            for [x, z] in spawn_columns(apron) {
                let wx = near[0] * 16 + x;
                let wz = near[1] * 16 + z;
                if wx.abs() > LIMIT || wz.abs() > LIMIT {
                    continue;
                }
                let Some((y, m)) = (0..HEIGHT).rev().find_map(|y| {
                    let m = w.block(wx, y, wz);
                    (m != 0).then_some((y, m))
                }) else {
                    continue;
                };
                let score = if crate::fluid::hot(m) {
                    4
                } else if crate::fluid::liquid(m) || matches!(m, 6 | 7 | 11 | crate::motion::OPEN) {
                    1
                } else {
                    0
                };
                // Empty floors (0/1), then shared floors (2/3). Lava (4)
                // never outranks the only safe landing, even if it is free.
                if score >= best {
                    continue;
                }
                let score = if score < 2 && occupied([wx, y + 1, wz]) {
                    score + 2
                } else {
                    score
                };
                if score < best {
                    result =
                        Self::on_ground(near, [x as f32 + 0.5, (y + 1) as f32, z as f32 + 0.5]);
                    if apron {
                        result.rebase();
                    }
                    if score == 0 {
                        return result;
                    }
                    best = score;
                }
            }
            if best < 2 {
                break;
            }
        }
        result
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
    pub(crate) fn bounds(&self, [x, y, z]: [f32; 3]) -> ([i32; 3], [i32; 3]) {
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
                    if solid(m) {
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
    pub(crate) fn look(&mut self, pad: Input) {
        let turn = self.sensitivity as f32 * 0.013;
        self.yaw += pad.axis(CIRCLE, SQUARE) * turn;
        if self.yaw.abs() > core::f32::consts::PI {
            self.yaw -= core::f32::consts::TAU * self.yaw.signum();
        }
        self.pitch = (self.pitch + pad.axis(TRIANGLE, CROSS) * turn * 0.77).clamp(-1.5, 1.5);
    }
    pub fn tick(&mut self, w: &impl Blocks, pad: Input, pressed: u16) {
        self.tick_with_flow(w, pad, pressed, |_| [0.; 3]);
    }
    pub(crate) fn tick_with_flow(
        &mut self,
        w: &impl Blocks,
        pad: Input,
        pressed: u16,
        flow: impl FnOnce([i32; 3]) -> [f32; 3],
    ) {
        self.look(pad);
        if self.mode == Mode::Glide {
            self.steer(w, pad);
            return;
        }
        let (s, c) = libm::sincosf(self.yaw);
        let [x, z] = pad.stick();
        let intent = [c * x - s * z, 0., s * x + c * z];
        let speed = if self.mode == Mode::Fly {
            self.velocity[1] = pad.axis(R, L) * 14.;
            14.
        } else {
            use crate::fluid::{STREAM, WATER};
            let [x, y, z] = self.xyz();
            let feet = w.block(x, y, z);
            if matches!(feet, WATER | STREAM) {
                let push = if feet == STREAM {
                    flow([x, y, z])
                } else {
                    [0.; 3]
                };
                self.swim(w, pad, intent, push);
                return;
            }
            if self.grounded && pressed & R != 0 {
                self.velocity[1] = 8.2;
                self.grounded = false;
            }
            self.velocity[1] = (self.velocity[1] - 22. * DT).max(-38.);
            if pad.keys & L != 0 {
                7.
            } else {
                4.8
            }
        };
        self.velocity[0] = intent[0] * speed;
        self.velocity[2] = intent[2] * speed;
        self.integrate(w, false, [true, false, true]);
    }
    fn swim(&mut self, w: &impl Blocks, pad: Input, intent: [f32; 3], push: [f32; 3]) {
        use crate::fluid::{STREAM, WATER};
        // Feet can cross a cell boundary while the trailing edge of
        // the body is still over the lip or beside the inside corner.
        // Push away from the obstruction until that edge is clear. No snaps
        // or auto-steps, and paddling can always oppose the flow.
        let mut push = push;
        if let Some(along) = push.iter().position(|&v| v != 0.) {
            let mut outlet = self.xyz();
            outlet[along] += push[along].signum() as i32;
            for side in [0, 2] {
                if side == along {
                    continue;
                }
                let offset = self.pos[side] - libm::floorf(self.pos[side]) - 0.5;
                if offset.abs() < 0.5 - RADIUS {
                    continue;
                }
                let mut corner = outlet;
                corner[side] += offset.signum() as i32;
                let [x, y, z] = corner;
                let id = w.block(x, y, z);
                if solid(id) {
                    push[side] = -offset.signum() * push[along].abs();
                }
            }
        }
        let mut step = [false; 3];
        let speed = if pad.keys & L != 0 { 3.5 } else { 2.7 };
        for axis in [0, 2] {
            let target = intent[axis] * speed + push[axis];
            // Decay relative to the current at 60 Hz. Retain saved momentum
            // but cap entry speed at a land sprint.
            let v = self.velocity[axis].clamp(-7., 7.);
            self.velocity[axis] = if (target - v).abs() < 0.001 {
                target
            } else {
                v + (target - v) * 0.25
            };
            // A current or coasting alone must not climb the bank.
            step[axis] = intent[axis] * self.velocity[axis].signum() > 0.001;
        }
        let mut at_surface = false;
        self.velocity[1] = if pad.keys & R != 0 {
            // Hold the feet one metre below the surface without launching.
            let [x, y, z] = self.xyz();
            let above = w.block(x, y + 1, z);
            let target = y + i32::from(matches!(above, WATER | STREAM));
            let rise = target as f32 - self.pos[1];
            at_surface = rise == 0. && matches!(above, 0 | crate::motion::OPEN);
            self.grounded = false;
            (rise / DT).clamp(-2. + push[1], 4. + push[1])
        } else {
            (self.velocity[1] - (6. - 4. * push[1]) * DT).max(-2. + push[1])
        };
        self.integrate(w, at_surface, step);
    }
    pub(crate) fn integrate(&mut self, w: &impl Blocks, mut shore_step: bool, step: [bool; 3]) {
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
                    if step[axis] && self.mode == Mode::Walk && (self.grounded || shore_step) {
                        let mut up = self.pos;
                        up[1] += 1.;
                        next[1] += 1.;
                        if !self.blocked(w, up) && !self.blocked(w, next) {
                            self.pos = next;
                            shore_step = false;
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
    fn spawn_search_is_bounded_and_stable() {
        for apron in [false, true] {
            let columns: alloc::vec::Vec<_> = spawn_columns(apron).collect();
            assert_eq!(columns.len(), if apron { 68 } else { 256 });
            let rank = |[x, z]: [i32; 2]| ((x - 8).abs() + (z - 8).abs(), z, x);
            assert!(columns.windows(2).all(|w| rank(w[0]) < rank(w[1])));
            for [x, z] in columns {
                assert_eq!(apron, !(0..16).contains(&x) || !(0..16).contains(&z));
            }
        }
    }
    #[test]
    fn visitor_surface_search_skips_occupied_columns_including_the_chunk_edge() {
        struct Floor;
        impl Blocks for Floor {
            fn block(&self, _: i32, y: i32, _: i32) -> u8 {
                if y == 80 {
                    3
                } else {
                    0
                }
            }
        }
        let center = [-8, 81, -8];
        let base = [-1, -1];
        assert_eq!(Player::spawn(&Floor, base).xyz(), center);
        let side = Player::spawn_avoiding(&Floor, base, |p| p == center);
        assert_eq!(side.xyz(), [-8, 81, -9]);
        // If the entire search area in this chunk is occupied, use
        // a free column one step beyond its edge and rebase the result.
        let outside = Player::spawn_avoiding(&Floor, base, |[x, _, z]| x < 0 && z < 0);
        assert_eq!(outside.xyz(), [0, 81, -8]);
        assert_eq!(outside.base, [0, -1]);
        assert_eq!(Player::spawn_avoiding(&Floor, base, |_| true).xyz(), center);
    }

    #[test]
    fn visitor_surface_search_prefers_a_shared_dry_floor_to_lava() {
        struct Platform;
        impl Blocks for Platform {
            fn block(&self, x: i32, y: i32, z: i32) -> u8 {
                if y != 80 {
                    0
                } else if [x, z] == [8, 8] {
                    3
                } else {
                    crate::fluid::MOLTEN
                }
            }
        }
        let p = Player::spawn_avoiding(&Platform, [0; 2], |feet| feet == [8, 81, 8]);
        assert_eq!(p.xyz(), [8, 81, 8]);
    }

    #[test]
    fn spawn_reads_the_center_first_and_searches_past_molten_terrain() {
        struct Island {
            calls: core::cell::Cell<u32>,
            flooded: bool,
        }
        impl Blocks for Island {
            fn block(&self, x: i32, y: i32, z: i32) -> u8 {
                self.calls.set(self.calls.get() + 1);
                if y != 80 {
                    return 0;
                }
                if self.flooded && (0..16).contains(&x) && (0..16).contains(&z) {
                    crate::fluid::MOLTEN
                } else {
                    3
                }
            }
        }
        let mut island = Island {
            calls: core::cell::Cell::new(0),
            flooded: false,
        };
        assert_eq!(Player::spawn(&island, [0; 2]).xyz(), [8, 81, 8]);
        assert_eq!(island.calls.get(), 16);
        island.flooded = true;
        let p = Player::spawn(&island, [0; 2]);
        let [x, y, z] = p.xyz();
        assert_eq!(island.block(x, y - 1, z), 3);
        assert_eq!(p.base, crate::stream::key(x, z));
        let p = Player::spawn(&island, [LIMIT / 16, LIMIT / 16]);
        assert_eq!(p.xyz(), [LIMIT, 81, LIMIT]);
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
    fn swim_across_chunk_edges_without_climbing_walls_or_low_overhangs() {
        use crate::fluid::{STREAM, WATER};
        struct Bank {
            water: u8,
            level: i32,
            overhang: bool,
        }
        impl Blocks for Bank {
            fn block(&self, _: i32, y: i32, z: i32) -> u8 {
                if y <= 10 || z < 0 && y <= self.level || self.overhang && y == 15 {
                    3
                } else if y < 14 {
                    self.water
                } else {
                    0
                }
            }
        }
        for water in [WATER, STREAM] {
            for (level, overhang) in [(13, false), (14, false), (13, true)] {
                let w = Bank {
                    water,
                    level,
                    overhang,
                };
                let mut p = Player::on_ground([0, 0], [2.5, 11., 3.5]);
                for t in 0..100 {
                    p.tick(
                        &w,
                        Input {
                            keys: R,
                            y: -127,
                            x: 0,
                        },
                        if t == 0 { R } else { 0 },
                    );
                    assert!(!p.blocked(&w, p.pos));
                    assert!(p.pos[1] <= 14.);
                    if (32..38).contains(&t) {
                        assert_eq!(p.pos[1], 13.);
                        assert!(!p.grounded);
                    }
                }
                if level == 13 && !overhang {
                    assert_eq!(p.base[1], -1);
                    assert_eq!(p.pos[1], 14.);
                    assert!(p.grounded);
                } else {
                    assert_eq!(p.base[1], 0);
                    assert_eq!(p.pos[1], 13.);
                    assert!(!p.grounded);
                }
            }
        }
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
