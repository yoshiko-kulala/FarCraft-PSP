//! Original rolling stock. Coordinates are signed 1/128 m offsets from the
//! vehicle centre. The GE can draw a complete car with one indexed call.
use crate::{camera::Mat, inventory::DIRECTIONS};

const BOXES: usize = 20;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point {
    color: u32,
    pos: [i8; 3],
    pad: u8,
}
#[repr(C, align(16))]
pub struct Model {
    points: [Point; BOXES * 8],
    count: usize,
}
impl Model {
    const fn new() -> Self {
        Self {
            points: [Point {
                color: 0,
                pos: [0; 3],
                pad: 0,
            }; BOXES * 8],
            count: 0,
        }
    }
    const fn part(&mut self, lo: [i8; 3], hi: [i8; 3], rgb: u32) {
        let mut k = 0;
        while k < 8 {
            let v = if k & 2 == 0 { 150 } else { 244 };
            let brightness = v + if k & 1 != 0 { 11 } else { 0 };
            let r = ((rgb >> 16) & 255) * brightness / 255;
            let g = ((rgb >> 8) & 255) * brightness / 255;
            let b = (rgb & 255) * brightness / 255;
            self.points[self.count * 8 + k] = Point {
                color: 0xff000000 | (b << 16) | (g << 8) | r,
                pos: [
                    if k & 1 == 0 { lo[0] } else { hi[0] },
                    if k & 2 == 0 { lo[1] } else { hi[1] },
                    if k & 4 == 0 { lo[2] } else { hi[2] },
                ],
                pad: 0,
            };
            k += 1;
        }
        self.count += 1;
    }
    pub fn vertices(&self) -> &[Point] {
        &self.points[..8 * self.count]
    }
    pub fn indices(&self) -> &[u8] {
        &ELEMENTS.0[..36 * self.count]
    }
}

const fn wagon(cargo: bool, loaded: bool) -> Model {
    let mut m = Model::new();
    let dark = 0x26354c;
    let trim = if cargo { 0xffb442 } else { 0x69e6d2 };
    let paint = if cargo { 0xc66032 } else { 0x167885 };
    let mut a = 0;
    while a < 4 {
        let (x, ax) = if a & 1 == 0 { (-60, -62) } else { (42, 58) };
        let z = if a & 2 == 0 { -37 } else { 37 };
        m.part([x, -64, z - 15], [x + 18, -34, z + 15], dark);
        m.part([ax, -56, z - 7], [ax + 4, -42, z + 7], trim);
        a += 1;
    }
    m.part([-53, -38, -56], [53, -25, 56], 0x394458);
    m.part([-55, -25, -58], [55, -14, 58], paint);
    let h = if cargo { 10 } else { 2 };
    m.part([-55, -14, -58], [55, h, -49], paint);
    m.part([-55, -14, 49], [55, h, 58], paint);
    m.part([-55, -14, -49], [-45, h, 49], paint);
    m.part([45, -14, -49], [55, h, 49], paint);
    m.part([-56, h, -58], [-44, h + 6, 58], trim);
    m.part([44, h, -58], [56, h + 6, 58], trim);
    if !cargo {
        m.part([-39, -14, -26], [39, -4, 40], 0x364967);
        m.part([-39, -4, 28], [39, 29, 40], 0x364967);
        m.part([-39, 29, 27], [39, 36, 41], 0xfce2aa);
        m.part([-24, -14, -48], [24, 4, -40], dark);
    } else if loaded {
        m.part([-41, -14, -44], [41, 43, 44], 0xeaaa54);
        m.part([-42, 35, -45], [42, 43, 45], 0x995432);
        m.part([-29, -12, -46], [-20, 45, 46], dark);
        m.part([20, -12, -46], [29, 45, 46], dark);
    }
    m
}
pub static CART: Model = wagon(false, false);
pub static EMPTY: Model = wagon(true, false);
pub static LOADED: Model = wagon(true, true);

#[repr(align(16))]
struct Elements([u8; BOXES * 36]);
static ELEMENTS: Elements = {
    let cube = [
        0, 4, 2, 2, 4, 6, 1, 3, 5, 5, 3, 7, 0, 1, 4, 4, 1, 5, 2, 6, 3, 3, 6, 7, 0, 2, 1, 1, 2, 3,
        4, 5, 6, 6, 5, 7,
    ];
    let mut indices = [0; BOXES * 36];
    let mut i = 0;
    while i < indices.len() {
        indices[i] = cube[i % 36] + (i / 36) as u8 * 8;
        i += 1;
    }
    Elements(indices)
};

pub fn transform(face: u8, [x, y, z]: [f32; 3]) -> Mat {
    let [u, _, w] = DIRECTIONS[face as usize].map(|v| v as f32);
    [
        [-w, 0., u, 0.],
        [0., 1., 0., 0.],
        [-u, 0., -w, 0.],
        [x, y, z, 1.],
    ]
}

// CPU-only positions for cars seen from outside. Keep the simulation at
// the confirmed cell. List commands contain the final matrix by value.
#[derive(Default)]
pub struct Fleet(alloc::vec::Vec<Track>);

struct Track {
    id: u32,
    last: u32,
    seen: bool,
    to: crate::edit::Cell,
    delta: [i8; 3],
    start: u32,
    duration: u8,
    // Sixteenths of a tick, up to one confirmed 12-tick step.
    progress: u8,
    seated: bool,
}

impl Fleet {
    pub fn finish(&mut self) {
        self.0.retain_mut(|entry| core::mem::take(&mut entry.seen));
    }

    pub fn offset(&mut self, g: &crate::play::Game, b: &crate::dynamics::Body) -> [f32; 3] {
        self.offset_at(g, b, 0)
    }

    /// Visitors[0] is the host. Use the same offset for both the avatar and
    /// the occupied car. Do not touch the local player's camera or simulator.
    pub fn passenger(&mut self, g: &crate::play::Game, us: u32) -> [f32; 3] {
        use crate::dynamics::{awake, chunk};
        if g.visitor && !g.building && g.sim.bodies != 0 {
            if let Some(&cell) = g.visitors.first() {
                if awake(chunk(cell), g.player.base) {
                    if let Some(b) = g.vehicle(cell) {
                        if b.kind == super::RIDE && b.flags & 1 != 0 {
                            return self.offset_at(g, &b, us);
                        }
                    }
                }
            }
        }
        [0.; 3]
    }

    pub fn offset_at(
        &mut self,
        g: &crate::play::Game,
        b: &crate::dynamics::Body,
        us: u32,
    ) -> [f32; 3] {
        use crate::dynamics::{above, MAX_BODIES};
        let seated = b.kind == super::RIDE && b.flags & 1 != 0;
        let now = g.ticks;
        let phase = now % 6;
        let car = match self.0.binary_search_by_key(&b.id, |e| e.id) {
            Ok(index) => &mut self.0[index],
            Err(i) => {
                // If every previous vehicle left the scene at once, discard
                // stale entries at finish() and start observing next frame.
                if self.0.len() < MAX_BODIES {
                    if self.0.capacity() == 0 {
                        self.0.reserve_exact(MAX_BODIES);
                    }
                    self.0.insert(
                        i,
                        Track {
                            id: b.id,
                            last: now,
                            seen: true,
                            to: b.cell,
                            delta: [0; 3],
                            start: now,
                            duration: 0,
                            progress: 0,
                            seated,
                        },
                    );
                }
                return [0.; 3];
            }
        };
        let dt = now.wrapping_sub(car.last);
        car.last = now;
        car.seen = true;
        if car.seated != seated {
            car.to = b.cell;
            car.seated = seated;
            car.duration = 0;
            return [0.; 3];
        }
        let moved = car.to != b.cell;
        if moved {
            car.progress = 0;
            let d: [i32; 3] = core::array::from_fn(|i| car.to[i] - b.cell[i]);
            car.to = b.cell;
            car.duration = 0;
            // A single adjacent step must have occurred at the last physics
            // tick. Never guess a path for a new, skipped or teleported car.
            if dt > phase && dt <= 6 && d[0].abs() + d[2].abs() == 1 && d[1].abs() <= 1 {
                car.delta = d.map(|x| x as i8);
                car.start = now - phase;
                // A chest can load or unload the car at the very next
                // physics tick, even while the wheels are waiting.
                let station = b.kind == super::HAUL
                    && DIRECTIONS.iter().any(|&d| {
                        let p = crate::dynamics::plus(crate::dynamics::below(b.cell), d);
                        g.sim.node(p).is_some_and(|n| n.kind == crate::depot::CHEST)
                    });
                car.duration = if b.wait == 0 || station { 6 } else { 12 };
            }
        }
        let age = now.wrapping_sub(car.start);
        if age >= car.duration as u32 || dt > 6 {
            car.duration = 0;
            return [0.; 3];
        }
        let from = core::array::from_fn(|i| car.to[i] + car.delta[i] as i32);
        let dy = car.delta[1];
        // If the old cell fills in, cancel the transition permanently.
        if g.block(from) != 0
            || g.player.overlaps(from)
            || g.other_at(from)
            || (seated
                && (g.block(above(from)) != 0
                    || g.player.overlaps(above(from))
                    || g.other_at(above(from))
                    || (dy < 0 && g.block(above(above(from))) != 0)
                    || (dy > 0 && g.block(above(above(car.to))) != 0)))
            || (dy < 0 && g.block(above(from)) != 0)
            || (dy > 0 && g.block(above(car.to)) != 0)
        {
            car.duration = 0;
            return [0.; 3];
        }
        // The guest often draws the same snapshot twice. Finish only the
        // last observed step, even if more pages fail to arrive. Never
        // rewind it when an update arrives behind the presentation clock.
        if g.visitor && !moved {
            let elapsed = (us.min(200_000) * 960 + 500_000) / 1_000_000;
            car.progress = car.progress.saturating_add(elapsed as u8);
        }
        car.progress = car.progress.max((age * 16) as u8);
        if car.progress >= car.duration * 16 {
            car.duration = 0;
            return [0.; 3];
        }
        let t = car.progress as f32 / (car.duration * 16) as f32;
        // Clear the vertical face before crossing a step, and move over the
        // lower track before descending. The wheels span most of a block.
        let (along, height) = match dy {
            -1 => ((t * 4. - 1.).max(0.) / 3., (t * 4.).min(1.)),
            1 => ((t * 4.).min(3.) / 3., (t * 4. - 3.).max(0.)),
            _ => (t, t),
        };
        let [x, y, z] = car.delta.map(f32::from);
        [x * (1. - along), y * (1. - height), z * (1. - along)]
    }
}

#[test]
fn indexed_cars_fit_one_cell_and_face_the_next_rail() {
    assert_eq!(core::mem::size_of::<Point>(), 8);
    for m in [&CART, &EMPTY, &LOADED] {
        let p = m.vertices();
        assert_eq!(p.as_ptr() as usize % 16, 0);
        assert_eq!(m.indices().as_ptr() as usize % 16, 0);
        assert!(p
            .iter()
            .all(|v| v.pos.iter().all(|c| (-64..=64).contains(c))));
        assert_eq!(m.indices().len() / 36, p.len() / 8);
        for (i, part) in m.indices().chunks_exact(36).enumerate() {
            assert!(part.iter().all(|n| *n as usize / 8 == i));
            for axis in 0..3 {
                assert!(p[i * 8].pos[axis] < p[i * 8 + 7].pos[axis]);
            }
        }
    }
    assert_ne!(CART.vertices(), LOADED.vertices());
    assert!(EMPTY.vertices().len() < LOADED.vertices().len());
    for face in 0..4 {
        let m = transform(face, [1., 2., 3.]);
        assert_eq!(
            [-m[2][0], 0., -m[2][2]],
            DIRECTIONS[face as usize].map(|v| v as f32)
        );
        assert_eq!(m[0][0] * m[2][2] - m[0][2] * m[2][0], 1.);
    }
}

#[cfg(test)]
mod exterior {
    use super::*;
    use crate::{
        dynamics::{Body, MAX_BODIES},
        play::Game,
        save,
        terrain::Terrain,
    };
    fn frame(f: &mut Fleet, g: &mut Game, b: &Body, tick: u32) -> [f32; 3] {
        g.ticks = tick;
        let xyz = f.offset(g, b);
        f.finish();
        xyz
    }

    #[test]
    fn one_confirmed_step_across_a_chunk_with_both_wait_times() {
        let mut g = Game::new(Terrain::classic(7));
        for (wait, frames) in [(0, 6), (1, 12), (4, 12)] {
            let mut f = Fleet::default();
            let mut b = Body {
                id: 1,
                kind: crate::rail::HAUL,
                cell: [-1, 82, 0],
                wait,
                ..Default::default()
            };
            assert_eq!(frame(&mut f, &mut g, &b, 4), [0.; 3]);
            b.cell = [0, 82, 0];
            for k in 0..=frames {
                let [x, y, z] = frame(&mut f, &mut g, &b, k + 6);
                assert!((x + 1. - k as f32 / frames as f32).abs() < 0.00001);
                assert_eq!([y, z], [0., 0.]);
            }
        }
    }

    fn observed(g: &mut Game, f: &mut Fleet, tick: u32, x: i32, us: u32) -> [f32; 3] {
        // Each installed snapshot replaces the whole simulator.
        g.ticks = tick;
        g.visitors[0] = [x, 82, 1];
        g.sim = Default::default();
        assert!(g.sim.spawn(Body {
            cell: g.visitors[0],
            kind: crate::rail::RIDE,
            flags: 1,
            wait: 1,
            ..Default::default()
        }));
        let saved = save::encode(g, 1);
        let result = f.passenger(g, us);
        f.finish();
        assert_eq!(saved, save::encode(g, 1));
        result
    }

    #[test]
    fn delayed_passenger_stays_on_the_confirmed_step() {
        let mut g = Game::new(Terrain::islands(7));
        let mut f = Fleet::default();
        g.visitor = true;
        g.visitors.push([0; 3]);
        assert_eq!(observed(&mut g, &mut f, 4, -1, 0), [0.; 3]);
        assert_eq!(observed(&mut g, &mut f, 6, 0, 33333), [-1., 0., 0.]);
        for (i, tick) in [6, 6, 7, 7, 9, 9, 10, 10].into_iter().enumerate() {
            let [x, y, z] = observed(&mut g, &mut f, tick, 0, 33333);
            assert!((x + 1. - ((i + 1) as f32 / 6.).min(1.)).abs() < 0.00001);
            assert_eq!([y, z], [0.; 2]);
        }
        // No extrapolation, no invented path across a missing packet or reconnect.
        assert_eq!(observed(&mut g, &mut f, 10, 0, u32::MAX), [0.; 3]);
        assert_eq!(observed(&mut g, &mut f, 18, 1, 0), [0.; 3]);
        assert_eq!(observed(&mut g, &mut f, 24, 3, 0), [0.; 3]);
        assert_eq!(observed(&mut g, &mut f, 6, 2, 0), [0.; 3]);
        assert_eq!(observed(&mut g, &mut f, 12, 1, 0), [1., 0., 0.]);
        assert_eq!(observed(&mut g, &mut f, 12, 1, u32::MAX), [0.; 3]);
    }

    #[test]
    fn visiting_builder_and_blocked_passenger_use_the_exact_cell() {
        let mut g = Game::new(Terrain::islands(7));
        let mut f = Fleet::default();
        g.visitor = true;
        g.visitors.push([0; 3]);
        observed(&mut g, &mut f, 4, 15, 0);
        assert_eq!(observed(&mut g, &mut f, 6, 16, 0), [-1., 0., 0.]);
        assert!(g.modify([15, 83, 1], 3));
        assert_eq!(observed(&mut g, &mut f, 7, 16, 0), [0.; 3]);
        assert!(g.modify([15, 83, 1], 0));
        assert_eq!(observed(&mut g, &mut f, 8, 16, 0), [0.; 3]);
        g.visitors.push([16, 82, 1]);
        assert_eq!(observed(&mut g, &mut f, 12, 17, 0), [0.; 3]);
        g.building = true;
        assert_eq!(observed(&mut g, &mut f, 18, 18, 0), [0.; 3]);
        g.building = false;
        assert_eq!(observed(&mut g, &mut f, 24, 19, 0), [0.; 3]);
        assert_eq!(observed(&mut g, &mut f, 30, 20, 0), [-1., 0., 0.]);
        g.visitor = false;
        assert_eq!(observed(&mut g, &mut f, 31, 20, 0), [0.; 3]);
        g.visitor = true;
        g.visitors[0] = [20, 82, 0];
        assert_eq!(f.passenger(&g, 0), [0.; 3]);
        assert!(f.0.is_empty());
    }

    #[test]
    fn station_arrival_precedes_the_next_cargo_transfer() {
        let mut g = Game::new(Terrain::classic(7));
        assert!(g.modify([2, 81, -1], crate::depot::CHEST));
        let mut f = Fleet::default();
        let mut b = Body {
            kind: crate::rail::HAUL,
            id: 1,
            cell: [1, 82, 0],
            wait: 1,
            ..Default::default()
        };
        frame(&mut f, &mut g, &b, 4);
        b.cell[2] = -1;
        assert_eq!(frame(&mut f, &mut g, &b, 6), [0., 0., 1.]);
        assert_eq!(frame(&mut f, &mut g, &b, 9), [0., 0., 0.5]);
        assert_eq!(frame(&mut f, &mut g, &b, 12), [0.; 3]);
    }

    #[test]
    fn steps_clear_the_vertical_face_and_never_rewind_into_new_blocks() {
        let mut g = Game::new(Terrain::classic(7));
        let mut f = Fleet::default();
        let mut b = Body {
            id: 19,
            cell: [1, 82, 16],
            wait: 1,
            ..Default::default()
        };
        frame(&mut f, &mut g, &b, 4);
        b.cell = [1, 83, 15];
        for t in 6..18 {
            let [_, h, z] = frame(&mut f, &mut g, &b, t);
            assert!(h == 0. || z == 1.);
        }
        b.cell = [1, 82, 14];
        for t in 18..30 {
            let [_, h, z] = frame(&mut f, &mut g, &b, t);
            assert!(h == 1. || z == 0.);
        }
        b.cell = [1, 82, 13];
        assert_eq!(frame(&mut f, &mut g, &b, 30), [0., 0., 1.]);
        assert!(g.modify([1, 82, 14], 3));
        assert_eq!(frame(&mut f, &mut g, &b, 31), [0.; 3]);
        assert!(g.modify([1, 82, 14], 0));
        assert_eq!(frame(&mut f, &mut g, &b, 32), [0.; 3]);
        b.cell[2] = 12;
        assert_eq!(frame(&mut f, &mut g, &b, 58), [0.; 3]);
        b.cell[2] = 8;
        assert_eq!(frame(&mut f, &mut g, &b, 60), [0.; 3]);
    }

    #[test]
    fn ids_keep_separate_paths_and_no_render_data_enters_saves() {
        let mut f = Fleet::default();
        let mut g = Game::new(Terrain::islands(7));
        let body = |i: usize, z: i32| Body {
            id: i as u32 + 1,
            cell: [i as i32, 82, z],
            wait: 1,
            ..Default::default()
        };
        g.ticks = 4;
        for i in (0..MAX_BODIES).rev() {
            assert_eq!(f.offset(&g, &body(i, 0)), [0.; 3]);
        }
        f.finish();
        g.ticks = 6;
        let before = save::encode(&g, 1);
        for i in 0..MAX_BODIES {
            let side = if i % 2 == 0 { 1 } else { -1 };
            assert_eq!(f.offset(&g, &body(i, side)), [0., 0., -side as f32]);
        }
        assert_eq!(f.offset(&g, &body(MAX_BODIES, 0)), [0.; 3]);
        assert_eq!(f.0.len(), MAX_BODIES);
        assert_eq!(core::mem::size_of::<Track>(), 32);
        assert_eq!(before, save::encode(&g, 1));
        f.finish();
        f.finish();
        assert!(f.0.is_empty());
        assert_eq!(frame(&mut f, &mut g, &body(7, 1), 7), [0.; 3]);
    }
}
