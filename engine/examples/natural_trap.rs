//! A dark, underground water trap. Only Game::tick may create creatures.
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

const FLOOR: i32 = 17;
const LANDING: i32 = 2;
const SHAFT: i32 = 1;
const LANES: [i32; 4] = [13, 15, 17, 19];
const HOUR: u32 = 216_000;

fn put(g: &mut Game, p: Cell, id: u8) {
    if g.block(p) != id {
        assert!(g.modify(p, id), "cannot place {id} at {p:?}");
    }
}

fn chamber() -> Game {
    let mut g = Game::new(Terrain::islands(7));
    // Each chute has a dedicated outlet.
    g.bag.facing = 1;
    for z in LANES {
        for x in -6..=2 {
            for dz in [-1, 1] {
                put(&mut g, [x, FLOOR + 1, z + dz], 3);
            }
            put(&mut g, [x, FLOOR + 2, z], 3);
            if x != SHAFT {
                put(&mut g, [x, FLOOR, z], 3);
            }
            put(
                &mut g,
                [x, FLOOR + 1, z],
                if x == -6 || x == 2 { 3 } else { 0 },
            );
        }
        for y in (LANDING + 1..=FLOOR).rev() {
            for [dx, dz] in [[1, 0], [-1, 0], [0, -1], [0, 1]] {
                put(&mut g, [SHAFT + dx, y, z + dz], 3);
            }
            put(&mut g, [SHAFT, y, z], 0);
        }
        put(&mut g, [SHAFT, LANDING, z], INTAKE);
        put(&mut g, [SHAFT + 1, LANDING, z], CHEST);
        put(&mut g, [-5, FLOOR + 1, z], WATER);
    }
    for y in FLOOR..=FLOOR + 3 {
        for x in 7..=9 {
            for z in 7..=9 {
                let empty = x == 8 && z == 8 && (FLOOR + 1..=FLOOR + 2).contains(&y);
                put(&mut g, [x, y, z], if empty { 0 } else { 3 });
            }
        }
    }
    g.player.pos = [8.5, (FLOOR + 1) as f32, 8.5];
    g.player.grounded = true;
    assert!(g.edits.0.iter().all(|e| e.material != DEN));
    assert_eq!(g.sim.bodies, 0);
    g
}

fn collected(g: &Game) -> [u16; LANES.len()] {
    LANES.map(|z| {
        let chest = g.sim.node([SHAFT + 1, LANDING, z]).unwrap();
        assert!(chest.count == 0 || chest.item == PLUME);
        chest.count
    })
}

fn inside(b: &Body) -> bool {
    let [x, y, z] = b.cell;
    b.kind == KEEL
        && LANES.contains(&z)
        && ((y == FLOOR + 1 && (-4..=SHAFT).contains(&x))
            || (x == SHAFT && (LANDING + 1..=FLOOR).contains(&y)))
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

fn run(frames: &[u32], resume: bool) -> Game {
    let mut g = chamber();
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
        for b in g.sim.active(g.player.base).filter(|b| inside(b)) {
            let [x, y, z] = b.cell;
            let i = LANES.iter().position(|&v| v == z).unwrap();
            if b.age == 1 {
                assert_eq!(g.ticks % 600, 0);
                assert_eq!(y, FLOOR + 1);
                assert_eq!(g.block(b.cell), farcraft::fluid::STREAM);
                spawned[i] += 1;
            }
            if y == LANDING + 1 {
                assert_eq!(x, SHAFT);
                assert_eq!(b.fall, (FLOOR - LANDING) as u8);
                landed[i] += 1;
            }
        }
        if g.ticks == 648 {
            assert!(g
                .sim
                .active(g.player.base)
                .any(|b| inside(b) && b.fall == 7));
        }
        if resume && (g.ticks == 648 || g.ticks == HOUR / 2) {
            reload(&mut g);
        }
    }
    assert_eq!(g.ticks, HOUR);
    assert_eq!(spawned, landed);
    assert_eq!(collected(&g), spawned);
    assert!(spawned.iter().all(|&n| n > 0));
    println!(
        "frames={frame} reloaded={resume} arrived={landed:?} active={} saved={}",
        population(&g),
        save::encode(&g, 1).len()
    );
    g
}

// A prepared observer save, not a walk from the starting position. Generate
// the first animal through normal time, then look at the outlet as it falls.
fn outlet() -> Game {
    let mut g = chamber();
    for _ in 0..648 {
        g.tick(Default::default());
    }
    assert!(g
        .sim
        .active(g.player.base)
        .any(|b| inside(b) && b.fall == 7));
    assert_eq!(collected(&g), [0; 4]);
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
            assert_eq!(collected(&g), [1, 0, 0, 0]);
            assert_eq!(g.hit.unwrap().cell, [2, 2, 13]);
        }
        g.tick(Input {
            keys: if elapsed == 180 { UP } else { 0 },
            ..Input::default()
        });
    }
    assert_eq!(g.bag.count(PLUME), 1);
    assert_eq!(collected(&g), [0; 4]);
    assert_eq!(g.total(PLUME), 1);
    save::encode(&g, 2)
}

fn compare(path: std::ffi::OsString) {
    let g = outlet();
    let first = save::encode(&g, 1);
    let Some(result) = std::env::args_os().nth(2) else {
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
fn room(ticks: u32) -> Game {
    use farcraft::crew::{shared_state, Client, Host, SEATS, TIMEOUT};
    let mut g = chamber();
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
                    .any(|b| inside(b) && b.fall == 7));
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
        assert_eq!(collected(view), collected(&g));
    }
    println!(
        "room ticks={ticks} checked={received:?} dropped={losses:?} boxes={:?}",
        collected(&g)
    );
    g
}

#[test]
fn room_recovers_a_departure_during_the_first_spawn() {
    let g = room(1200);
    assert_eq!(collected(&g), [1, 0, 0, 0]);
    let mut solo = chamber();
    for _ in 0..1200 {
        solo.tick(Default::default());
    }
    assert!(save::encode(&g, 1) == save::encode(&solo, 1));
}

fn main() {
    if let Some(path) = std::env::args_os().nth(1) {
        if path == "--room-hour" {
            let solo = run(&[16667, 16667, 16666], false);
            let four = room(HOUR);
            assert!(save::encode(&solo, 1) == save::encode(&four, 1));
            println!("solo and four-player saves match after one hour");
            return;
        }
        return compare(path);
    }
    let mut a = run(&[16667, 16667, 16666], false);
    let b = run(&[33334, 33333, 33333], true);
    assert!(save::encode(&a, 1) == save::encode(&b, 1));
    println!("All save bytes match after one hour.");
    for _ in 0..HOUR {
        a.tick(Default::default());
        a.pending.clear();
        if population(&a) == farcraft::wild::MAX_WILD {
            println!("at cap tick={} counts={:?}", a.ticks, collected(&a));
            break;
        }
    }
    let at_cap = collected(&a);
    for _ in 0..36_000 {
        a.tick(Default::default());
        a.pending.clear();
    }
    println!(
        "ten minutes later: active={} counts={:?} change={}",
        population(&a),
        collected(&a),
        collected(&a) != at_cap
    );
}

#[test]
fn dark_water_lane_collects_only_when_spawn_conditions_hold() {
    for condition in ["open", "lamp", "wall", "floor"] {
        let mut g = chamber();
        // With seed 7, the third candidate of the first 600-tick cycle
        // falls on this lane. No den or scripted creature is involved.
        let p = [-1, FLOOR + 1, 13];
        match condition {
            "open" => {}
            "lamp" => put(&mut g, [-1, FLOOR + 2, 13], farcraft::light::PEARL),
            "wall" => put(&mut g, p, 3),
            "floor" => put(&mut g, [-1, FLOOR, 13], 6),
            _ => unreachable!(),
        }
        for _ in 0..599 {
            g.tick(Default::default());
        }
        assert_eq!(population(&g), 0);
        assert_eq!(collected(&g), [0; 4]);
        g.tick(Default::default());
        assert_eq!(
            g.sim.active(g.player.base).any(inside),
            condition == "open",
            "{condition}"
        );
        for _ in 0..120 {
            g.tick(Default::default());
        }
        assert_eq!(
            collected(&g),
            [u16::from(condition == "open"), 0, 0, 0],
            "{condition}"
        );
    }
}
