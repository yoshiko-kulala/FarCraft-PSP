//! Dark water traps underground and above the terrain. Only Game::tick may create creatures.
//! Check the whole world under different render cadences and a mid-fall reload.
use farcraft::{
    depot::{CHEST, INTAKE},
    dynamics::Body,
    edit::Cell,
    fluid::WATER,
    life::{DEN, PLUME},
    play::Game,
    save,
    terrain::Terrain,
    wild::KEEL,
};

const UNDERGROUND: Trap = Trap {
    floor: 17,
    landing: 2,
};
const RAISED: Trap = Trap {
    floor: 89,
    landing: 74,
};
#[derive(Clone, Copy)]
struct Trap {
    floor: i32,
    landing: i32,
}
const SHAFT: i32 = 1;

const LANES: [i32; 4] = [13, 15, 17, 19];
const HOUR: u32 = 216_000;

fn put(g: &mut Game, p: Cell, id: u8) {
    if g.block(p) != id {
        assert!(g.modify(p, id), "cannot place {id} at {p:?}");
    }
}

impl Trap {
    fn chamber(self) -> Game {
        let mut g = Game::new(Terrain::islands(7));
        // Each chute has a dedicated outlet.
        g.bag.facing = 1;
        for z in LANES {
            for x in -6..=2 {
                for dz in [-1, 1] {
                    put(&mut g, [x, self.floor + 1, z + dz], 3);
                }
                put(&mut g, [x, self.floor + 2, z], 3);
                if x != SHAFT {
                    put(&mut g, [x, self.floor, z], 3);
                }
                put(
                    &mut g,
                    [x, self.floor + 1, z],
                    if x == -6 || x == 2 { 3 } else { 0 },
                );
            }
            for y in (self.landing + 1..=self.floor).rev() {
                for [dx, dz] in [[1, 0], [-1, 0], [0, -1], [0, 1]] {
                    put(&mut g, [SHAFT + dx, y, z + dz], 3);
                }
                put(&mut g, [SHAFT, y, z], 0);
            }
            put(&mut g, [SHAFT, self.landing, z], INTAKE);
            put(&mut g, [SHAFT + 1, self.landing, z], CHEST);
            put(&mut g, [-5, self.floor + 1, z], WATER);
        }
        for y in self.floor..=self.floor + 3 {
            for x in 7..=9 {
                for z in 7..=9 {
                    let empty = x == 8 && z == 8 && (self.floor + 1..=self.floor + 2).contains(&y);
                    put(&mut g, [x, y, z], if empty { 0 } else { 3 });
                }
            }
        }
        g.player.pos = [8.5, (self.floor + 1) as f32, 8.5];
        g.player.grounded = true;
        assert!(g.edits.0.iter().all(|e| e.material != DEN));
        assert_eq!(g.sim.bodies, 0);
        g
    }

    fn collected(self, g: &Game) -> [u16; LANES.len()] {
        LANES.map(|z| {
            let chest = g.sim.node([SHAFT + 1, self.landing, z]).unwrap();
            assert!(chest.count == 0 || chest.item == PLUME);
            chest.count
        })
    }

    fn inside(self, b: &Body) -> bool {
        let [x, y, z] = b.cell;
        b.kind == KEEL
            && LANES.contains(&z)
            && ((y == self.floor + 1 && (-4..=SHAFT).contains(&x))
                || (x == SHAFT && (self.landing + 1..=self.floor).contains(&y)))
    }
}

fn reload(g: &mut Game) {
    let bytes = save::encode(g, 1);
    save::decode(&bytes).unwrap().restore(g);
    assert!(save::encode(g, 1) == bytes);
    g.paused = false;
}

fn population(g: &Game) -> usize {
    g.sim
        .active(g.player.base)
        .filter(|b| farcraft::wild::creature(b))
        .count()
}

impl Trap {
    fn run(self, frames: &[u32], resume: bool) -> Game {
        let mut g = self.chamber();
        let mut spawned = [0u16; LANES.len()];
        let mut landed = [0u16; LANES.len()];
        let mut frame = 0;
        while g.ticks < HOUR {
            g.advance(frames[frame % frames.len()], |_| Default::default());
            frame += 1;
            g.pending.clear();
            if g.ticks % 6 != 0 {
                continue;
            }
            assert!(!g.sim.blocked);
            for b in g.sim.active(g.player.base).filter(|b| self.inside(b)) {
                let [x, y, z] = b.cell;
                let i = LANES.iter().position(|&v| v == z).unwrap();
                if b.age == 1 {
                    assert_eq!(g.ticks % 600, 0);
                    assert_eq!(y, self.floor + 1);
                    assert_eq!(g.block(b.cell), farcraft::fluid::STREAM);
                    spawned[i] += 1;
                }
                if y == self.landing + 1 {
                    assert_eq!(x, SHAFT);
                    assert_eq!(b.fall, (self.floor - self.landing) as u8);
                    landed[i] += 1;
                }
            }
            if g.ticks == 648 {
                assert!(g
                    .sim
                    .active(g.player.base)
                    .any(|b| self.inside(b) && b.fall == 7));
            }
            if resume && (g.ticks == 648 || g.ticks == HOUR / 2) {
                reload(&mut g);
            }
        }
        assert_eq!(g.ticks, HOUR);
        assert_eq!(spawned, landed);
        assert_eq!(self.collected(&g), spawned);
        assert!(spawned.iter().all(|&n| n > 0));
        println!(
            "frames={frame} reloaded={resume} arrived={landed:?} active={} saved={}",
            population(&g),
            save::encode(&g, 1).len()
        );
        g
    }
}

// A prepared observer save, not a walk from the starting position. Generate
// the first animal through normal time, then look at the outlet as it falls.
fn outlet() -> Game {
    let mut g = UNDERGROUND.chamber();
    for _ in 0..648 {
        g.tick(Default::default());
    }
    assert!(g
        .sim
        .active(g.player.base)
        .any(|b| UNDERGROUND.inside(b) && b.fall == 7));
    assert_eq!(UNDERGROUND.collected(&g), [0; 4]);
    for z in 9..=12 {
        for x in 0..=4 {
            for y in 1..=6 {
                let id = if y == 1 || y == 6 || (x == SHAFT && y == 3 && z == 12) {
                    3
                } else {
                    0
                };
                put(&mut g, [x, y, z], id);
            }
        }
    }
    put(&mut g, [3, 4, 13], farcraft::light::PEARL);
    g.player.pos = [2.5, 2., 10.5];
    g.player.yaw = std::f32::consts::PI;
    g.player.pitch = -0.36;
    g.building = true;
    g.bag.creative = false;
    g
}

fn observe(mut g: Game, ticks: u32) -> Vec<u8> {
    use farcraft::input::{Input, UP};
    for elapsed in 0..ticks {
        if elapsed == 180 {
            assert_eq!(UNDERGROUND.collected(&g), [1, 0, 0, 0]);
            assert_eq!(g.hit.unwrap().cell, [2, 2, 13]);
        }
        g.tick(Input {
            keys: if elapsed == 180 { UP } else { 0 },
            ..Input::default()
        });
    }
    assert_eq!(g.bag.count(PLUME), 1);
    assert_eq!(UNDERGROUND.collected(&g), [0; 4]);
    assert_eq!(g.total(PLUME), 1);
    save::encode(&g, 2)
}

// Start before the first draw. Remove the first lane's roof and open the
// observation platform for an unobstructed view of the waterline.
fn platform(night: bool) -> Game {
    open_lane(RAISED, night)
}

fn open_lane(trap: Trap, night: bool) -> Game {
    let mut g = trap.chamber();
    for x in -6..=2 {
        put(&mut g, [x, trap.floor + 2, LANES[0]], 0);
    }
    for y in trap.floor + 1..=trap.floor + 3 {
        for x in 7..=9 {
            for z in 7..=9 {
                put(&mut g, [x, y, z], 0);
            }
        }
    }
    g.player.yaw = -2.11;
    g.player.pitch = -0.12;
    g.sun_offset = if night { farcraft::light::DAY / 2 } else { 0 };
    for _ in 0..540 {
        g.tick(Default::default());
    }
    assert_eq!(g.sim.bodies, 0);
    assert_eq!(trap.collected(&g), [0; 4]);
    assert_eq!(
        g.block([-1, trap.floor + 1, LANES[0]]),
        farcraft::fluid::STREAM
    );
    g
}

fn watch(mut g: Game, span: u32, night: bool) -> Vec<u8> {
    for _ in 0..span {
        g.tick(Default::default());
        if matches!(g.ticks, 600 | 648 | 696) {
            let count = g
                .sim
                .active(g.player.base)
                .filter(|b| RAISED.inside(b))
                .count();
            assert_eq!(count, usize::from(night));
            if night {
                let b = g
                    .sim
                    .active(g.player.base)
                    .find(|b| RAISED.inside(b))
                    .unwrap();
                match g.ticks {
                    600 => assert_eq!(b.age, 1),
                    648 => assert_eq!(b.fall, 7),
                    696 => assert_eq!(b.fall, 15),
                    _ => unreachable!(),
                }
            }
        }
    }
    assert_eq!(RAISED.collected(&g), [u16::from(night), 0, 0, 0]);
    assert_eq!(g.sim.bodies, 0);
    assert!(!g.sim.blocked);
    save::encode(&g, 2)
}

#[test]
fn open_platform_needs_night_and_survives_a_reload_before_the_draw() {
    for night in [false, true] {
        let mut g = platform(night);
        let plain = watch(platform(night), 275, night);
        reload(&mut g);
        assert!(plain == watch(g, 275, night));
    }
}

enum Replay {
    Outlet,
    Deck { night: bool },
    Edge { awake: bool },
}

fn compare(path: std::ffi::OsString, scene: Replay) {
    let mut g = match scene {
        Replay::Outlet => outlet(),
        Replay::Deck { night } => platform(night),
        Replay::Edge { awake } => {
            let mut g = leave();
            if awake {
                return_to_range(&mut g);
            }
            g
        }
    };
    let first = save::encode(&g, 1);
    let Some(result) = std::env::args_os().nth(if matches!(scene, Replay::Outlet) {
        2
    } else {
        3
    }) else {
        use std::io::Write;
        std::fs::File::create_new(path)
            .unwrap()
            .write_all(&first)
            .unwrap();
        return;
    };
    assert_eq!(std::fs::read(path).unwrap(), first);
    let bytes = std::fs::read(result).unwrap();
    let snap = save::decode(&bytes).unwrap();
    let span = snap.ticks.checked_sub(g.ticks).unwrap();
    assert!((260..=290).contains(&span));
    assert_eq!(snap.sequence, 2);
    if let Replay::Edge { awake } = scene {
        let before = g.sim.regions[&[0, 0]].clone();
        for _ in 0..span {
            g.tick(Default::default());
            if !awake {
                assert_eq!(g.sim.regions[&[0, 0]], before);
            }
        }
        assert!(!g.sim.blocked);
        assert_eq!(DEEP.collected(&g), [u16::from(awake), 0, 0, 0]);
        assert!(save::encode(&g, 2) == bytes);
        println!(
            "range: awake={awake} plumes={} {span} ticks, all {} bytes matched",
            u8::from(awake),
            bytes.len()
        );
        return;
    }
    if let Replay::Deck { night } = scene {
        assert!(watch(g, span, night) == bytes);
        println!(
            "raised trap: night={night} plumes={} {span} ticks, all {} bytes matched",
            u8::from(night),
            bytes.len()
        );
        return;
    }
    assert!(observe(g, span) == bytes);
    println!(
        "natural trap: one plume taken, {span} ticks, all {} bytes matched",
        bytes.len()
    );
}

#[test]
fn continue_a_natural_fall_and_empty_the_outlet() {
    let mut g = outlet();
    reload(&mut g);
    observe(g, 275);
}

// Real host/controller messages, transported locally. Do not pause the
// host clock when a guest misses a packet or reconnects.
fn room(trap: Trap, ticks: u32) -> Game {
    use farcraft::crew::{shared_state, Client, Host, SEATS, TIMEOUT};
    let mut g = trap.chamber();
    let mut host = Host::default();
    let mut guests: [_; SEATS] = std::array::from_fn(|_| {
        (
            Client::default().with_bounds(),
            Game::new(Terrain::classic(0)),
        )
    });
    let mut received = [0; SEATS];
    let mut losses = [0; SEATS];
    let mut rejoined = false;
    let gone = 540;
    let back = gone + TIMEOUT + 60;
    for tick in 0..ticks + 64 {
        let draining = tick >= ticks;
        if tick == ticks {
            host.drain();
        }
        if draining || tick % 2 == 0 {
            for (seat, (client, view)) in guests.iter_mut().enumerate() {
                if seat == SEATS - 1 {
                    if (gone..back).contains(&tick) {
                        continue;
                    }
                    if tick == back {
                        assert!(!host.active(seat));
                        client.reconnect();
                    }
                }
                if draining && view.ticks == ticks {
                    continue;
                }
                let request = client.request(Default::default());
                let reply = host.reply(&mut g, seat, &request).unwrap();
                if !draining && (tick / 2 + 7 * seat as u32) % 23 == 9 {
                    losses[seat] += 1;
                    continue;
                }
                if client.accept(view, &reply).unwrap() {
                    assert!(save::encode(view, client.revision) == host.state(seat).unwrap());
                    if seat == SEATS - 1 && tick >= back && !draining {
                        rejoined = true;
                    }
                    received[seat] += 1;
                    view.pending.clear();
                }
            }
        }
        if !draining {
            host.tick(&mut g, Default::default());
            g.pending.clear();
            if g.ticks == 648 {
                assert!(g
                    .sim
                    .active(g.player.base)
                    .any(|b| trap.inside(b) && b.fall == 7));
                reload(&mut g);
            }
        }
    }
    assert!(rejoined && !g.sim.blocked);
    assert_eq!(g.ticks, ticks);
    let shared = shared_state(&g);
    for (i, (_, view)) in guests.iter().enumerate() {
        assert!(losses[i] > 0 && received[i] > 0);
        assert_eq!(view.visitors.len(), SEATS);
        assert!(shared_state(view) == shared);
        assert_eq!(trap.collected(view), trap.collected(&g));
    }
    println!(
        "room ticks={ticks} checked={received:?} dropped={losses:?} boxes={:?}",
        trap.collected(&g)
    );
    g
}

// A real team join, immediately before the first draw at (+2, +4).
// The host is six cells from the only usable floor. Seat zero arrives
// four cells away and seat one arrives eight cells away.
#[test]
fn approaching_a_dark_floor_suppresses_spawn_until_the_guest_leaves() {
    use farcraft::crew::{Client, Host};
    for (near, far, leave, expected) in [
        (false, false, false, true),
        (false, true, false, true),
        (true, false, false, false),
        (true, true, false, false),
        (true, true, true, true),
    ] {
        let mut g = Game::new(Terrain::islands(7));
        g.bag.creative = false;
        g.player.base = [0; 2];
        g.player.pos = [8.5, 81., 8.5];
        g.player.grounded = true;
        g.ticks = 38_999;
        g.sun_offset = 15_000;
        for p in [[8, 80, 8], [10, 80, 8], [6, 80, 8], [10, 80, 12]] {
            put(&mut g, p, 3);
        }
        let mut h = Host::team();
        for (seat, present) in [(0, near), (1, far)] {
            if present {
                let request = Client::team().request(Default::default());
                h.reply(&mut g, seat, &request).unwrap();
            }
        }
        assert_eq!(h.poses().any(|p| p.xyz() == [10, 81, 8]), near);
        assert_eq!(h.poses().any(|p| p.xyz() == [6, 81, 8]), far);
        if leave {
            h.leave(0);
        }
        h.tick(&mut g, Default::default());
        assert_eq!(g.ticks, 39_000);
        let appeared = g
            .sim
            .active(g.player.base)
            .any(|b| b.kind == KEEL && b.cell == [10, 81, 12]);
        assert_eq!(appeared, expected, "near={near} far={far} leave={leave}");
    }
}

#[test]
fn room_recovers_a_departure_during_the_first_spawn() {
    let g = room(UNDERGROUND, 1200);
    assert_eq!(UNDERGROUND.collected(&g), [1, 0, 0, 0]);
    let mut solo = UNDERGROUND.chamber();
    for _ in 0..1200 {
        solo.tick(Default::default());
    }
    assert!(save::encode(&g, 1) == save::encode(&solo, 1));
}

#[test]
fn raised_room_keeps_one_spawn_across_disconnect_and_reload() {
    let g = room(RAISED, 1200);
    assert_eq!(RAISED.collected(&g), [1, 0, 0, 0]);
    let mut solo = RAISED.chamber();
    for _ in 0..1200 {
        solo.tick(Default::default());
    }
    assert!(save::encode(&g, 1) == save::encode(&solo, 1));
}

// One exposed stream at night. In this seed the first draw is (+2,-4).
// Only the visitor's landing is different between the two islands.
const DRAW: u32 = 192_600;
const OUTLET: Cell = [15, 65, 4];

fn shared_stream(near: bool) -> Game {
    let mut g = Game::new(Terrain::islands(7));
    g.bag.creative = false;
    g.player.switch(farcraft::simulation::Mode::Walk);
    g.player.base = [0; 2];
    g.player.pos = [8.5, 81., 8.5];
    g.player.grounded = true;
    g.player.yaw = 0.56;
    g.player.pitch = -0.18;
    g.ticks = DRAW - 420;
    g.sun_offset = 5400;
    g.bag.facing = 1;
    put(&mut g, [8, 80, 8], 3);
    put(&mut g, [if near { 10 } else { 6 }, 80, 8], 3);
    for x in 8..=15 {
        for z in [3, 5] {
            put(&mut g, [x, 81, z], 3);
        }
        if x != 14 {
            put(&mut g, [x, 80, 4], 3);
        }
    }
    for x in [8, 15] {
        put(&mut g, [x, 81, 4], 3);
    }
    for y in 66..=80 {
        for [dx, _, dz] in farcraft::inventory::DIRECTIONS {
            put(&mut g, [14 + dx, y, 4 + dz], 3);
        }
    }
    put(&mut g, [14, 65, 4], INTAKE);
    put(&mut g, OUTLET, CHEST);
    put(&mut g, [9, 81, 4], WATER);
    assert!(g.edits.0.iter().all(|e| e.material != DEN));
    assert_eq!(g.sim.bodies, 0);
    g
}

fn shared_observation(mut g: Game, near: bool, end: u32, expiry: Option<u32>) -> Vec<u8> {
    use farcraft::crew::{Client, Host, TIMEOUT};
    let last_request = expiry.map(|tick| {
        assert!(near && (DRAW - 120..=DRAW + 150).contains(&tick));
        tick - TIMEOUT - 1
    });
    let spawn = !near || expiry.is_some_and(|tick| tick <= DRAW);
    let mut h = Host::team();
    let mut client = Client::team();
    let mut view = Game::new(Terrain::classic(0));
    let mut born = false;
    let mut falling = false;
    let mut received = false;
    let mut join = false;
    // For a timeout, replay the last acknowledged request and silence.
    // A connected visitor otherwise stays for the entire fall.
    while g.ticks < end {
        if g.ticks >= DRAW - 360 && g.ticks < DRAW + 180 {
            let last = last_request.unwrap_or(DRAW + 180);
            if g.ticks == last || (g.ticks < last && g.ticks % 2 == 0) {
                let data = h
                    .reply(&mut g, 0, &client.request(Default::default()))
                    .unwrap();
                assert_eq!(
                    h.poses().next().unwrap().xyz(),
                    [if near { 10 } else { 6 }, 81, 8]
                );
                if client.accept(&mut view, &data).unwrap() {
                    join = true;
                    received |= view.ticks > DRAW + 120
                        && view.sim.node(OUTLET).unwrap().count == u16::from(!near);
                    view.pending.clear();
                }
            }
        } else if expiry.is_none() && h.active(0) {
            h.leave(0);
        }
        h.tick(&mut g, Default::default());
        g.pending.clear();
        if let Some(tick) = expiry {
            if g.ticks >= DRAW - 350 {
                assert_eq!(h.active(0), g.ticks < tick);
            }
        }
        if g.ticks == DRAW {
            assert_eq!(g.block([10, 81, 4]), farcraft::fluid::STREAM);
            assert_eq!(
                g.visitors.len(),
                usize::from(expiry.is_none_or(|tick| tick > DRAW))
            );
        }
        for b in g.sim.active(g.player.base).filter(|b| b.kind == KEEL) {
            if b.age == 1 && g.ticks % 6 == 0 {
                assert_eq!(g.ticks, DRAW);
                // The first 10 Hz update already carries a newborn
                // from the drawn floor at x=10 to the next water cell.
                assert_eq!(b.cell, [11, 81, 4]);
                born = true;
            }
            falling |= b.cell[0] == 14 && b.fall > 0;
        }
    }
    let chest = g.sim.node(OUTLET).unwrap();
    assert!(join && (received || expiry.is_some()) && !h.active(0));
    assert_eq!(born, spawn);
    assert_eq!(falling, spawn);
    assert_eq!(chest.count, u16::from(spawn));
    if spawn {
        assert_eq!(chest.item, PLUME);
    }
    assert_eq!(g.sim.bodies, 0);
    assert!(!g.sim.blocked);
    save::encode(&g, 2)
}

#[test]
fn a_guest_close_to_the_stream_stops_the_drop_at_the_source() {
    for near in [false, true] {
        let mut g = shared_stream(near);
        reload(&mut g);
        let after = shared_observation(g, near, DRAW + 275, None);
        let mut copy = Game::new(Terrain::islands(7));
        save::decode(&after).unwrap().restore(&mut copy);
        assert_eq!(save::encode(&copy, 2), after);
    }
}

#[test]
fn a_silent_visitor_expires_before_on_or_after_the_draw() {
    let run = |expiry| shared_observation(shared_stream(true), true, DRAW + 275, Some(expiry));
    let before = run(DRAW - 120);
    let after = run(DRAW + 150);
    assert!(before != after);
    assert!(before == run(DRAW));
    assert!(after == run(DRAW + 1));
}

#[test]
fn a_timed_out_visitor_stops_blocking_the_same_draw_as_an_explicit_departure() {
    use farcraft::crew::{shared_state, Client, Host, TIMEOUT};
    for age in [TIMEOUT - 1, TIMEOUT, TIMEOUT + 1, TIMEOUT + 2] {
        let run = |leave: bool| {
            let mut g = shared_stream(true);
            while g.ticks < DRAW - age {
                g.tick(Default::default());
            }
            let mut h = Host::team();
            let mut c = Client::team();
            // Deliver one request, then drop all traffic through the draw.
            h.reply(&mut g, 0, &c.request(Default::default())).unwrap();
            while g.ticks < DRAW + 6 {
                if leave && g.ticks == DRAW - age + TIMEOUT {
                    h.leave(0);
                }
                h.tick(&mut g, Default::default());
                if g.ticks == DRAW {
                    assert_eq!(h.active(0), age <= TIMEOUT);
                    assert_eq!(g.visitors.is_empty(), age > TIMEOUT);
                    let born = g.sim.active(g.player.base).any(|b| b.kind == KEEL);
                    assert_eq!(born, age > TIMEOUT, "silent for {age} ticks");
                }
            }
            assert!(!h.active(0));
            c.reconnect();
            let mut view = Game::new(Terrain::classic(0));
            let mut received = false;
            let mut history = Vec::new();
            let start = g.ticks;
            while g.ticks < DRAW + 180 {
                history.push(shared_state(&g));
                let reply = h.reply(&mut g, 0, &c.request(Default::default())).unwrap();
                if c.accept(&mut view, &reply).unwrap() {
                    // A revision can span several replies. Compare the
                    // host at the tick the visitor received, including jobs.
                    assert!(history[(view.ticks - start) as usize] == shared_state(&view));
                    assert!(save::encode(&view, c.revision) == h.state(0).unwrap());
                    received |= view.ticks > DRAW + 120;
                }
                h.tick(&mut g, Default::default());
                if g.ticks == DRAW + 54 {
                    if age > TIMEOUT {
                        assert!(g
                            .sim
                            .active(g.player.base)
                            .any(|b| b.kind == KEEL && b.fall > 0));
                    }
                    reload(&mut g);
                }
            }
            assert!(received);
            assert_eq!(g.sim.node(OUTLET).unwrap().count, u16::from(age > TIMEOUT));
            save::encode(&g, 8)
        };
        assert!(run(false) == run(true));
    }
}

#[test]
fn guest_movement_crossing_the_six_cell_edge_affects_the_next_world_update() {
    use farcraft::{
        crew::{Client, Host},
        input::Input,
    };
    // At 4.8 m/s the 19th step back takes the visitor from z=9.94 to
    // z=10.02. From z=10.5 the seventh step forward crosses the same edge.
    for (approaching, lead, before, after, spawn) in [
        (false, 18, 9, 10, false),
        (false, 19, 10, 10, true),
        (true, 6, 10, 9, true),
        (true, 7, 9, 9, false),
    ] {
        let mut g = shared_stream(true);
        for z in 9..=12 {
            put(&mut g, [10, 80, z], 3);
        }
        while g.ticks < DRAW - 60 {
            g.tick(Default::default());
        }
        let mut h = Host::team();
        let mut c = Client::team();
        let mut view = Game::new(Terrain::classic(0));
        while g.ticks < DRAW {
            let y = if approaching && g.ticks < DRAW - 35 {
                127
            } else if g.ticks < DRAW - 1 - lead {
                0
            } else if approaching {
                -127
            } else {
                127
            };
            let request = c.request(Input {
                y,
                ..Input::default()
            });
            let reply = h.reply(&mut g, 0, &request).unwrap();
            c.accept(&mut view, &reply).unwrap();
            if g.ticks == DRAW - 1 {
                assert_eq!(h.poses().next().unwrap().xyz(), [10, 81, before]);
            }
            h.tick(&mut g, Default::default());
        }
        assert_eq!(g.visitors, [[10, 81, after]]);
        assert_eq!(g.sim.active(g.player.base).any(|b| b.kind == KEEL), spawn);
        h.leave(0);
        while g.ticks < DRAW + 180 {
            h.tick(&mut g, Default::default());
        }
        assert_eq!(g.sim.node(OUTLET).unwrap().count, u16::from(spawn));
    }
}

fn verify_shared(near: bool) {
    use std::{env, fs, io::Write};
    let source = env::args_os().nth(3).unwrap();
    let mut g = shared_stream(near);
    let bytes = save::encode(&g, 1);
    if let Some(saved) = env::args_os().nth(4) {
        assert_eq!(fs::read(source).unwrap(), bytes);
        let actual = fs::read(saved).unwrap();
        let end = save::decode(&actual).unwrap().ticks;
        assert!((DRAW + 181..DRAW + 600).contains(&end));
        reload(&mut g);
        let expiry = env::args().nth(5).map(|flag| {
            assert_eq!(flag, "--expiry");
            env::args().nth(6).unwrap().parse::<u32>().unwrap()
        });
        let expected = shared_observation(g, near, end, expiry);
        assert!(
            actual == expected,
            "team tower differs from reference at {end}"
        );
        println!(
            "team tower near={near} tick={end} plumes={} matched {} B",
            u16::from(!near || expiry.is_some_and(|tick| tick <= DRAW)),
            actual.len()
        );
    } else {
        fs::File::create_new(source)
            .unwrap()
            .write_all(&bytes)
            .unwrap();
    }
}

#[path = "trace/tower.rs"]
mod tower;

fn main() {
    if let Some(path) = std::env::args_os().nth(1) {
        if path == "--team-tower" {
            return verify_shared(match std::env::args().nth(2).as_deref() {
                Some("near") => true,
                Some("far") => false,
                _ => panic!("choose near or far"),
            });
        }
        if path == "--tower-deck" {
            let dest = std::env::args().nth(2).unwrap();
            let g = platform(true);
            watch(platform(true), 240, true);
            tower::reference(&dest, g, "--tower-deck", |g| {
                let [first, a, b, c] = RAISED.collected(g).map(usize::from);
                [first, a + b + c]
            });
            return;
        }
        if path == "--raised-hour" || path == "--underground-hour" {
            let trap = if path == "--raised-hour" {
                RAISED
            } else {
                UNDERGROUND
            };
            let solo = trap.run(&[16667, 16667, 16666], false);
            let saved = trap.run(&[33334, 33333, 33333], true);
            let bytes = save::encode(&solo, 1);
            assert!(bytes == save::encode(&saved, 1));
            if let Some(out) = std::env::args_os().nth(2) {
                tower::write_hour(out, &bytes);
            }
            println!("Natural trap saves match after one hour.");
            return;
        }
        if path == "--room-hour" || path == "--raised-room-hour" {
            let trap = if path == "--raised-room-hour" {
                RAISED
            } else {
                UNDERGROUND
            };
            let solo = trap.run(&[16667, 16667, 16666], false);
            let four = room(trap, HOUR);
            let bytes = save::encode(&four, 1);
            assert!(save::encode(&solo, 1) == bytes);
            if let Some(out) = std::env::args_os().nth(2) {
                tower::write_hour(out, &bytes);
            }
            println!("solo and four-player saves match after one hour");
            return;
        }
        if path == "--deck-day" || path == "--deck-night" {
            return compare(
                std::env::args_os().nth(2).unwrap(),
                Replay::Deck {
                    night: path == "--deck-night",
                },
            );
        }
        if path == "--edge-sleep" || path == "--edge-awake" {
            return compare(
                std::env::args_os().nth(2).unwrap(),
                Replay::Edge {
                    awake: path == "--edge-awake",
                },
            );
        }
        return compare(path, Replay::Outlet);
    }
    let mut a = UNDERGROUND.run(&[16667, 16667, 16666], false);
    let b = UNDERGROUND.run(&[33334, 33333, 33333], true);
    assert!(save::encode(&a, 1) == save::encode(&b, 1));
    println!("All save bytes match after one hour.");
    for _ in 0..HOUR {
        a.tick(Default::default());
        a.pending.clear();
        if population(&a) == farcraft::wild::MAX_WILD {
            println!(
                "at cap tick={} counts={:?}",
                a.ticks,
                UNDERGROUND.collected(&a)
            );
            break;
        }
    }
    let at_cap = UNDERGROUND.collected(&a);
    for _ in 0..36_000 {
        a.tick(Default::default());
        a.pending.clear();
    }
    println!(
        "ten minutes later: active={} counts={:?} change={}",
        population(&a),
        UNDERGROUND.collected(&a),
        UNDERGROUND.collected(&a) != at_cap
    );
}

// Fill the real receivers, then remove their original contents at half time.
// Nothing creates an animal or a drop here. Account for the whole queue in
// each lane after every world step, including when a falling body shares a
// cell with accumulated loot.
#[test]
fn one_hour_of_natural_spawns_with_blocked_receivers() {
    use farcraft::{depot::DROP, inventory::MAX_STACK};
    fn run(frames: &[u32], resume: bool) -> Vec<u8> {
        let mut g = RAISED.chamber();
        let ports = LANES.map(|z| [SHAFT, RAISED.landing, z]);
        let boxes = LANES.map(|z| [SHAFT + 1, RAISED.landing, z]);
        for p in ports.into_iter().chain(boxes) {
            assert!(g.deposit(p, PLUME, MAX_STACK));
        }
        let mut spawned = [0u16; 4];
        let mut peak = [0u16; 4];
        let mut withdrawn = [0u16; 4];
        for dt in frames.iter().cycle() {
            g.advance(*dt, |_| Default::default());
            g.pending.clear();
            if g.ticks % 6 != 0 {
                continue;
            }
            assert!(!g.sim.blocked && g.ticks <= HOUR);
            let mut living = [0u16; 4];
            let mut queued = [0u16; 4];
            for b in g.sim.active(g.player.base) {
                let [x, y, z] = b.cell;
                let Some(i) = LANES.iter().position(|&lane| lane == z) else {
                    continue;
                };
                if RAISED.inside(b) {
                    assert_eq!(i32::from(b.fall), RAISED.floor + 1 - y);
                    living[i] += 1;
                    if b.age == 1 {
                        assert_eq!(g.ticks % 600, 0);
                        spawned[i] += 1;
                    }
                } else if b.kind == DROP
                    && x == SHAFT
                    && (RAISED.landing + 1..=RAISED.floor + 1).contains(&y)
                {
                    assert_eq!((b.item, y), (PLUME, RAISED.landing + 1));
                    queued[i] += b.count;
                }
            }
            let collected = RAISED.collected(&g);
            for i in 0..4 {
                peak[i] = peak[i].max(queued[i]);
                let port = g.sim.node(ports[i]).unwrap();
                assert!(port.count == 0 || port.item == PLUME);
                assert_eq!(
                    port.count + collected[i] + queued[i] + living[i] + withdrawn[i],
                    2 * MAX_STACK + spawned[i],
                    "lane {i} tick {}",
                    g.ticks
                );
            }
            if resume && matches!(g.ticks, 648 | 108_000 | 108_006) {
                reload(&mut g);
            }
            if g.ticks == HOUR / 2 {
                assert_eq!(collected, [MAX_STACK; 4]);
                assert!(queued.iter().all(|&n| n > 0));
                for (i, p) in boxes.into_iter().enumerate() {
                    g.consume(p, MAX_STACK);
                    withdrawn[i] = MAX_STACK;
                }
            }
            if g.ticks == HOUR {
                assert_eq!(living, [0; 4]);
                assert_eq!(queued, [0; 4]);
                assert_eq!(collected, [MAX_STACK; 4]);
                assert_eq!(ports.map(|p| g.sim.node(p).unwrap().count), spawned);
                assert_eq!(spawned.iter().sum::<u16>(), 30);
                let bytes = save::encode(&g, 1);
                println!(
                    "resume={resume} spawned={spawned:?} peak={peak:?} saved={}",
                    bytes.len()
                );
                return bytes;
            }
        }
        unreachable!();
    }
    let expected = run(&[16_667, 16_667, 16_666], false);
    let restored = run(&[33_333, 33_333, 33_334], true);
    assert!(expected == restored);
}

#[test]
fn underground_lane_needs_darkness_a_floor_and_space() {
    check_lane(UNDERGROUND);
}
#[test]
fn raised_lane_needs_darkness_a_floor_and_space() {
    check_lane(RAISED);
}

#[cfg(test)]
fn check_lane(trap: Trap) {
    for condition in ["open", "lamp", "wall", "floor"] {
        let mut g = trap.chamber();
        // With seed 7, the third candidate of the first 600-tick cycle
        // falls on this lane. No den or scripted creature is involved.
        let p = [-1, trap.floor + 1, 13];
        if trap.floor == RAISED.floor {
            assert!(g.terrain.column(p[0], p[2]).crest() < trap.landing);
        }
        match condition {
            "open" => {}
            "lamp" => put(&mut g, [-1, trap.floor + 2, 13], farcraft::light::PEARL),
            "wall" => put(&mut g, p, 3),
            "floor" => put(&mut g, [-1, trap.floor, 13], 6),
            _ => unreachable!(),
        }
        for _ in 0..599 {
            g.tick(Default::default());
        }
        assert_eq!(population(&g), 0);
        assert_eq!(trap.collected(&g), [0; 4]);
        g.tick(Default::default());
        assert_eq!(
            g.sim.active(g.player.base).any(|b| trap.inside(b)),
            condition == "open",
            "{condition}"
        );
        for _ in 0..120 {
            g.tick(Default::default());
        }
        assert_eq!(
            trap.collected(&g),
            [u16::from(condition == "open"), 0, 0, 0],
            "{condition}"
        );
    }
}

#[test]
fn open_lane_switches_at_dusk_and_dawn_with_one_tick_precision() {
    use farcraft::light::{sky, DAY};
    for (time, light) in [(12115, 5), (12116, 4), (23884, 4), (23885, 5)] {
        let mut g = platform(false);
        g.sun_offset = (time + DAY - 600) % DAY;
        assert_eq!(sky(time), light);
        reload(&mut g);
        let bytes = watch(g, 275, light == 4);
        println!("draw at {time} light {light} save {}", bytes.len());
    }
}

const DEEP: Trap = Trap {
    floor: 89,
    landing: 49,
};

fn fly(g: &mut Game, y: i8, n: u32) {
    for _ in 0..n {
        g.tick(farcraft::input::Input {
            y,
            ..Default::default()
        });
    }
}

fn leave() -> Game {
    use farcraft::{
        input::{Input, CROSS, DOWN, START},
        simulation::Mode,
    };
    // A longer shaft gives time to reach the boundary by controller
    // input before the animal lands. No relocation after the draw.
    let mut g = open_lane(DEEP, true);
    g.player.yaw = std::f32::consts::PI;
    g.player.pitch = -0.32;
    for _ in 0..60 {
        g.tick(Input::default());
    }
    assert_eq!(g.ticks, 600);
    assert_eq!(population(&g), 1);
    for keys in [START, DOWN, CROSS] {
        g.tick(Input {
            keys,
            ..Input::default()
        });
    }
    assert_eq!(g.player.mode, Mode::Fly);
    fly(&mut g, 127, 180);
    assert_eq!(g.player.base, [0, -3]);
    assert_eq!(population(&g), 0);
    assert_eq!(DEEP.collected(&g), [0; 4]);
    let body = g.sim.regions[&[0, 0]]
        .bodies
        .values()
        .find(|b| DEEP.inside(b))
        .unwrap();
    assert_eq!(body.fall, 27);
    g
}

fn return_to_range(g: &mut Game) {
    let b = *g.sim.regions[&[0, 0]]
        .bodies
        .values()
        .find(|b| DEEP.inside(b))
        .unwrap();
    fly(g, -127, 15);
    assert_eq!(g.player.base, [0, -2]);
    assert!(g
        .sim
        .active(g.player.base)
        .any(|v| v.id == b.id && v.fall > b.fall));
}

#[test]
fn fly_out_of_range_during_a_natural_fall_then_return() {
    fn flight(resume: bool) -> Vec<u8> {
        let mut g = leave();
        let asleep = g.sim.regions[&[0, 0]].clone();
        for n in 0..600 {
            if resume && n == 300 {
                reload(&mut g);
            }
            g.tick(Default::default());
            assert_eq!(g.sim.regions[&[0, 0]], asleep);
        }
        assert_eq!(DEEP.collected(&g), [0; 4]);
        return_to_range(&mut g);
        fly(&mut g, -127, 165);
        assert_eq!(g.player.base, [0, 0]);
        assert_eq!(DEEP.collected(&g), [1, 0, 0, 0]);
        assert!(!g.sim.blocked);
        let bytes = save::encode(&g, 2);
        println!("resumed {resume} tick {} bytes {}", g.ticks, bytes.len());
        bytes
    }
    let plain = flight(false);
    let restored = flight(true);
    assert!(plain == restored);
}
