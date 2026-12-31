//! Seven ordinary builds sharing a running world, including a two-floor Keel trap.
use farcraft::{
    depot::*, dynamics::*, input::Input, life::*, motion::*, play::Game, pulse::*, rail::*, save,
    simulation::Mode, terrain::Terrain, wild::KEEL,
};
use std::time::Instant;

// A process-wide counter can only measure an isolated run. The test
// harness also allocates and frees memory on unrelated threads.
#[cfg(not(test))]
mod heap {
    use std::{
        alloc::{GlobalAlloc, Layout, System},
        sync::atomic::{AtomicUsize, Ordering::Relaxed},
    };

    struct Meter;
    static LIVE: AtomicUsize = AtomicUsize::new(0);
    static PEAK: AtomicUsize = AtomicUsize::new(0);
    #[global_allocator]
    static METER: Meter = Meter;
    unsafe impl GlobalAlloc for Meter {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            let p = System.alloc(l);
            if !p.is_null() {
                PEAK.fetch_max(LIVE.fetch_add(l.size(), Relaxed) + l.size(), Relaxed);
            }
            p
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            LIVE.fetch_sub(l.size(), Relaxed);
            System.dealloc(p, l);
        }
    }

    pub struct Sample(usize);
    impl Sample {
        pub fn begin() -> Self {
            Self(LIVE.load(Relaxed))
        }
        pub fn reset_peak(&self) {
            PEAK.store(LIVE.load(Relaxed), Relaxed);
        }
        pub fn live(&self) -> usize {
            LIVE.load(Relaxed) - self.0
        }
        pub fn peak(&self) -> usize {
            PEAK.load(Relaxed) - self.0
        }
    }
}

#[cfg(test)]
mod heap {
    pub struct Sample;
    impl Sample {
        pub fn begin() -> Self {
            Self
        }
        pub fn reset_peak(&self) {}
        pub fn live(&self) -> &'static str {
            "unmeasured"
        }
        pub fn peak(&self) -> &'static str {
            "unmeasured"
        }
    }
}

const FLOORS: [(i32, i32, i32); 2] = [(89, 0, 55), (75, 5, 53)];
const PLATE_POS: [i32; 3] = [8, 82, 14];
const DOOR: [i32; 3] = [9, 82, 14];
const TIMER: [i32; 3] = [11, 82, 14];
fn build(lines: &[(i32, i32)]) -> Game {
    let mut g = Game::new(Terrain::islands(7));
    g.player.switch(Mode::Fly);
    g.player.pos = [8.5, 83., 14.5];
    g.bag.facing = 1;
    for (y, z, landing) in FLOORS {
        for x in 1..=8 {
            if x != 7 {
                assert!(g.modify([x, y, z], if x == 4 { DEN } else { 3 }));
            }
            for d in [-1, 1] {
                assert!(g.modify([x, y + 1, z + d], 3));
            }
            assert!(g.modify([x, y + 2, z], 3));
        }
        for x in [1, 8] {
            assert!(g.modify([x, y + 1, z], 3));
        }
        for h in landing + 1..=y {
            for [x, d] in [[6, 0], [8, 0], [7, -1], [7, 1]] {
                if h == y && d == 0 {
                    continue;
                }
                assert!(g.modify([x, h, z + d], 3));
            }
        }
        assert!(g.modify([4, y - 1, z], LEVER));
        assert!(g.modify([2, y + 1, z], 5));
        for (x, m) in [(7, INTAKE), (8, PIPE), (9, CHEST), (10, PIPE), (11, CHEST)] {
            assert!(g.modify([x, landing, z], m));
        }
    }
    assert!(g.modify(PLATE_POS, PLATE));
    assert!(g.modify(DOOR, GATE));
    assert!(g.modify(TIMER, CLOCK));
    assert!(g.modify([12, 82, 14], WIRE));
    for x in 1..24 {
        assert!(g.modify([x, 82, 17], RAIL));
    }
    for x in [0, 24] {
        assert!(g.modify([x, 82, 17], CHEST));
    }
    assert!(g.deposit([0, 82, 17], 7, 240));
    assert!(g.launch_cart([1, 82, 17], CARGO));
    for (x, m) in [(13, INTAKE), (14, PIPE), (15, FILTER), (16, CHEST)] {
        assert!(g.modify([x, 82, 10], m));
    }
    assert!(g.modify([15, 82, 11], CHEST));
    g.bag.bar[0] = 10;
    g.material = 0;
    assert!(g.interact([15, 82, 10]));
    for (id, q) in [(10, 40), (3, 22)] {
        assert!(g.drop_stack([13, 84, 10], id, q));
    }
    for (p, m) in [
        ([16, 84, 6], FIELD),
        ([16, 85, 6], SEED),
        ([15, 85, 6], REAPER),
        ([15, 85, 7], LEVER),
    ] {
        assert!(g.modify(p, m));
    }
    assert!(g.interact([15, 85, 7]));
    g.bag.facing = 3;
    assert!(g.modify([14, 85, 6], INTAKE));
    assert!(g.modify([13, 85, 6], CHEST));
    for d in NEIGHBORS {
        let p = plus([16, 84, 5], d);
        if g.block(p) == 0 {
            assert!(g.modify(p, 3));
        }
    }
    assert!(g.modify([16, 84, 5], 5));
    for &(offset, y) in lines {
        for x in 0..=6 {
            assert!(g.modify([x + offset, y - 1, 10], 3));
            for z in [9, 11] {
                assert!(g.modify([x + offset, y, z], 3));
            }
        }
        // Two adjacent one-cell drains prevent either flow from reaching the opposite source.
        for x in [3, 4] {
            assert!(g.modify([x + offset, y - 1, 10], 0));
            for p in [
                [x + offset, y - 2, 10],
                [x + offset, y - 1, 9],
                [x + offset, y - 1, 11],
            ] {
                assert!(g.modify(p, 3));
            }
        }
        for (x, m) in [(0, 3), (1, 5), (5, 17), (6, 3)] {
            assert!(g.modify([x + offset, y, 10], m));
        }
    }
    // Let the streams meet. Aim each cutter at the resulting rock.
    advance(&mut g, 72);
    for &(offset, y) in lines {
        let rx = (offset + 2..=offset + 4)
            .find(|&x| g.block([x, y, 10]) == 12)
            .unwrap();
        g.bag.facing = 0;
        assert!(g.modify([rx, y, 11], CUTTER));
        assert!(g.modify([rx + 1, y, 11], LEVER));
        assert!(g.interact([rx + 1, y, 11]));
        g.bag.facing = 1;
        assert!(g.modify([rx, y, 12], INTAKE));
        assert!(g.modify([rx + 1, y, 12], CHEST));
    }
    g
}
fn advance(g: &mut Game, n: u32) {
    for _ in 0..n {
        g.tick(Input::default());
    }
}
fn chests(g: &Game) -> [usize; 2] {
    FLOORS.map(|(_, z, y)| {
        [9, 11]
            .iter()
            .map(|&x| {
                let n = g.sim.node([x, y, z]).unwrap();
                assert!(n.count == 0 || n.item == PLUME);
                n.count as usize
            })
            .sum()
    })
}
fn start() -> Game {
    start_lines(&[0])
}
fn start_lines(lines: &[i32]) -> Game {
    let columns: Vec<_> = lines.iter().map(|&x| (x, 82)).collect();
    start_layout(&columns)
}
fn start_layout(lines: &[(i32, i32)]) -> Game {
    let mut g = build(lines);
    assert_eq!(g.block(DOOR), OPEN);
    g.player.pos = [8.5, 100., 14.5];
    advance(&mut g, 900);
    assert_eq!(g.block(DOOR), GATE);
    println!(
        "first {:?} grain {} basalt {} plume {} bodies {}",
        chests(&g),
        g.total(GRAIN),
        g.total(12),
        g.total(PLUME),
        g.sim.bodies
    );
    assert!(chests(&g).iter().all(|&v| v > 0));
    for (y, z, _) in FLOORS {
        assert!(g.interact([4, y - 1, z]));
    }
    advance(&mut g, 420);
    let drained = chests(&g);
    advance(&mut g, 600);
    assert_eq!(chests(&g), drained);
    assert_eq!(drained.iter().sum::<usize>(), g.total(PLUME));
    for (y, z, _) in FLOORS {
        assert!(g.interact([4, y - 1, z]));
    }
    advance(&mut g, 60);
    assert!(g.sim.active([0, 0]).any(|b| b.kind == KEEL && b.fall > 0));
    g.player.base = [11, 11];
    let frozen = g.sim.clone();
    advance(&mut g, 900);
    assert!(frozen == g.sim);
    g.player.base = [0, 0];
    g
}
fn hour_world(boundary: bool) -> Game {
    let mut g = start();
    if boundary {
        // Overlap four horizontal cells at a height spanning three layers.
        g.player.pos = [8.1, 100.65, 14.95];
    }
    g
}
fn run(restore: bool, boundary: bool) -> Vec<u8> {
    let heap = heap::Sample::begin();
    let mut g = hour_world(boundary);
    let initial = chests(&g);
    let before = [g.total(GRAIN), g.total(12)];
    let mut times = Vec::with_capacity(36000);
    let mut high = 0;
    let mut edges = 0;
    let mut signal = 0;
    let start = Instant::now();
    heap.reset_peak();
    for i in 0..36000 {
        let now = Instant::now();
        advance(&mut g, 6);
        times.push(now.elapsed().as_nanos() as u64);
        high = high.max(g.sim.bodies);
        let next = g.sim.node([12, 82, 14]).unwrap().signal;
        if next != signal {
            signal = next;
            edges += 1;
        }
        if restore && i == 18000 {
            assert!(g.sim.active([0, 0]).any(|b| b.kind == KEEL && b.fall > 0));
            let raw = save::encode(&g, 10);
            save::decode(&raw).unwrap().restore(&mut g);
            assert!(raw == save::encode(&g, 10));
            g.paused = false;
        }
        if i % 3600 == 3599 {
            println!(
                "min={} live_B={} total={:?} bodies={}",
                (i + 1) / 600,
                heap.live(),
                chests(&g),
                g.sim.bodies
            );
        }
    }
    let elapsed = start.elapsed();
    let peak = heap.peak();
    times.sort_unstable();
    let out = save::encode(&g, 11);
    let end = chests(&g);
    let delta = [end[0] - initial[0], end[1] - initial[1]];
    let all: usize = (1..farcraft::inventory::ITEMS as u8)
        .map(|i| g.total(i))
        .sum();
    println!("restore={restore} ticks=216000 wall_ms={} p50_ns={} p99_ns={} max_ns={} peak_B={peak} save_B={} plume={delta:?} total_plume={} grain={} basalt={} all_items={all} entities={} peak_entities={high} edges={edges} blocked={} deferred={}",elapsed.as_millis(),times[17999],times[35639],times[35999],out.len(),g.total(PLUME),g.total(GRAIN)-before[0],g.total(12)-before[1],g.sim.bodies,g.sim.blocked,g.sim.deferred);
    assert!(delta.iter().all(|&n| n > 1100));
    assert!(edges > 11000 && !g.sim.blocked);
    assert!(g.total(GRAIN) > before[0] && g.total(12) > before[1]);
    assert_eq!(g.total(7), 240);
    for (p, n) in [([24, 82, 17], 240), ([16, 82, 10], 40), ([15, 82, 11], 22)] {
        assert_eq!(g.sim.node(p).unwrap().count, n);
    }
    out
}
#[path = "trace/rack.rs"]
mod rack;
#[path = "trace/room_hour.rs"]
mod room_hour;
mod trace;
#[path = "trace/unload.rs"]
mod unload;
// Generate the exact same island as the normal PPSSPP test. The benchmark
// PRX embeds only this first generation, never the expected results.
fn tower_view(g: &mut Game) {
    // The standard close-up crops the shafts. Back up in free flight,
    // keeping every active machine in simulation range.
    g.player.base = [1, 1];
    g.player.pos = [9.5, 84., 13.5];
    g.player.yaw = -0.60;
    g.player.pitch = -0.37;
}

#[path = "trace/tower.rs"]
mod tower;

fn tower_reference(path: &str, game: Game, view: &str) {
    tower::reference(path, game, view, chests);
}

// Close-up on the existing powered harvester. Resume before the last
// growth stage, while the two tower floors still have drops in flight.
fn farm_view() -> Game {
    use farcraft::inventory::{BUCKET, LAVA_BUCKET, WATER_BUCKET};
    let mut g = start();
    g.player.base = [1, 0];
    g.player.pos = [0.5, 85.4, 10.5];
    g.player.yaw = 0.;
    g.player.pitch = -0.36;
    g.building = true;
    g.bag.bar = [
        FIELD,
        SEED,
        GRAIN,
        RATION,
        REAPER,
        CHEST,
        BUCKET,
        WATER_BUCKET,
        LAVA_BUCKET,
    ];
    g.material = 1;
    advance(&mut g, 90);
    assert_eq!(g.player.xyz(), [16, 85, 10]);
    assert_eq!(g.hit.unwrap().cell, [16, 85, 6]);
    assert_eq!(chests(&g), [6, 6]);
    g
}

#[test]
fn tower_keeps_collecting_during_the_farm_close_up() {
    let mut g = farm_view();
    let mut last = None;
    let mut phases = Vec::new();
    let mut falls = [false; 2];
    for dt in 0..=240 {
        let node = g.sim.node([16, 85, 6]).unwrap();
        let stored = g.sim.node([13, 85, 6]).unwrap();
        let status = (node.kind, node.level, stored.count);
        if last != Some(status) {
            println!(
                "farm {dt} t{} {status:?} boxes {:?} grain {}",
                g.ticks,
                chests(&g),
                g.total(GRAIN)
            );
            phases.push((dt, status, g.total(GRAIN)));
            last = Some(status);
        }
        for b in g.sim.active(g.player.base) {
            if b.kind == KEEL && b.fall > 0 && b.cell[0] == 7 {
                if b.cell[2] == 0 {
                    falls[0] = true;
                }
                if b.cell[2] == 5 {
                    falls[1] = true;
                }
            }
        }
        if dt % 6 == 0 {
            assert_eq!(g.hit.unwrap().cell, [16, 85, 6]);
            assert_eq!(g.sim.node([16, 84, 6]).unwrap().level, 7);
            assert!(!g.sim.blocked && g.sim.deferred == 0);
        }
        if dt == 240 {
            break;
        }
        advance(&mut g, 1);
    }
    assert_eq!(falls, [true, true]);
    assert!(chests(&g).iter().all(|&n| n > 6));
    // The reaper replants on the maturity tick. On the next world
    // step the new seed grows once and the intake delivers the grain.
    assert_eq!(
        phases,
        [
            (0, (SEED, 3, 4), 4),
            (54, (SEED, 4, 4), 4),
            (174, (SEED, 0, 4), 5),
            (180, (SEED, 1, 5), 5)
        ]
    );
}

fn cutters() -> Game {
    let mut g = start_lines(&[0, 16, 32]);
    tower_view(&mut g);
    // Look across the three machines while staying within simulation range.
    g.player.pos = [4.5, 95., 15.5];
    g.player.yaw = 0.;
    g.player.pitch = -0.55;
    g
}

const UPPER_DEN: [i32; 3] = [4, 89, 0];

fn inspect_den(case: &str) -> Game {
    use farcraft::wild::DenState;
    let mut g = start();
    g.player.pos = [4.5, 88., 3.5];
    g.player.yaw = 0.;
    g.player.pitch = -0.03;
    g.building = true;
    let want = match case {
        "live" => DenState::Ready,
        "stop" => {
            assert!(g.interact(below(UPPER_DEN)));
            DenState::Powered
        }
        "lamp" => {
            assert!(g.modify([4, 91, 0], farcraft::light::PEARL));
            DenState::Bright
        }
        "wall" => {
            assert!(g.modify(above(UPPER_DEN), 3));
            DenState::Blocked
        }
        _ => panic!("unknown den case"),
    };
    advance(&mut g, 18);
    assert_eq!(g.hit.map(|h| h.cell), Some(UPPER_DEN));
    let info = g.den_info(UPPER_DEN).unwrap();
    println!("{case} {info:?} boxes={:?}", chests(&g));
    assert_eq!(info.state, want);
    g
}

#[test]
fn inspect_both_levels_when_the_upper_spawn_is_blocked() {
    for case in ["live", "stop", "lamp", "wall"] {
        let mut g = inspect_den(case);
        let first = chests(&g);
        let data = save::encode(&g, 1);
        save::decode(&data).unwrap().restore(&mut g);
        g.paused = false;
        advance(&mut g, 720);
        let end = chests(&g);
        println!("{case} at 12s {end:?}");
        assert!(end[1] > first[1]);
        if case == "live" {
            assert!(end[0] > first[0] + 1);
        } else {
            // A creature already in the shaft can still reach the intake.
            assert!(end[0] <= first[0] + 1);
        }
    }
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    if let Some(path) = args.get(1).filter(|p| *p != "--save-hour") {
        if matches!(
            path.as_str(),
            "--room-hour" | "--packed-hour" | "--paced-hour" | "--bounds-hour"
        ) {
            room_hour::hour(
                matches!(path.as_str(), "--packed-hour" | "--paced-hour"),
                path == "--paced-hour",
                path == "--bounds-hour",
            );
            return;
        }
        if path == "--team-rack" {
            rack::shared_replay(&args[2..]);
            return;
        }
        if path == "--rack" {
            rack::replay(&args[2..]);
            return;
        }
        if path == "--machine" {
            unload::panel(&args[2..]);
            return;
        }
        if path == "--quarry" {
            unload::quarry_save(&args[2..]);
            return;
        }
        if path == "--unload" {
            unload::replay(&args[2..]);
            return;
        }
        if path == "--inspect-den" {
            let mut g = inspect_den(&args[2]);
            let initial = save::encode(&g, 1);
            if let Some(file) = args.get(4) {
                assert_eq!(std::fs::read(&args[3]).unwrap(), initial);
                let saved = std::fs::read(file).unwrap();
                let mut copy = Game::new(g.terrain);
                save::decode(&saved).unwrap().restore(&mut copy);
                let dt = copy.ticks - g.ticks;
                assert!((690..=750).contains(&dt));
                advance(&mut g, dt);
                assert!(saved == save::encode(&g, 2));
                let [upper, lower] = chests(&g);
                assert!(lower >= 9);
                if args[2] == "live" {
                    assert!(upper >= 9);
                } else {
                    assert_eq!(upper, 7);
                }
                assert_eq!(g.hit.map(|h| h.cell), Some(UPPER_DEN));
                println!("den replay {dt} ticks exact, boxes={:?}", chests(&g));
            } else {
                std::fs::write(&args[3], initial).unwrap();
            }
            return;
        }
        if matches!(path.as_str(), "--tower-lines" | "--tower-unload") {
            let game = if path == "--tower-lines" {
                cutters()
            } else {
                unload::full(1)
            };
            tower_reference(&args[2], game, path);
            return;
        }
        if path == "--tower-farm" {
            tower_reference(&args[2], farm_view(), path);
            return;
        }
        if path == "--cutters" {
            let mut g = cutters();
            let input = save::encode(&g, 1);
            if let Some(out) = args.get(3) {
                let stock = |g: &Game| {
                    [5, 21, 37].map(|x| {
                        let bin = g.sim.node([x, 82, 12]).unwrap();
                        assert_eq!((bin.kind, bin.item), (CHEST, 12));
                        bin.count
                    })
                };
                assert_eq!(std::fs::read(&args[2]).unwrap(), input);
                let bytes = std::fs::read(out).unwrap();
                let mut loaded = Game::new(g.terrain);
                save::decode(&bytes).unwrap().restore(&mut loaded);
                let dt = loaded.ticks - g.ticks;
                assert!((240..=300).contains(&dt));
                let before = stock(&g);
                advance(&mut g, dt);
                let after = stock(&g);
                assert!(bytes == save::encode(&g, 2));
                assert!(before.iter().zip(after).all(|(&a, b)| b > a));
                assert_eq!(chests(&g), [7, 7]);
                assert!(!g.sim.blocked && g.sim.deferred == 0);
                println!(
                    "cutters {dt} ticks exact, bins {before:?} -> {after:?}, plume {:?}, {} bytes",
                    chests(&g),
                    bytes.len()
                );
            } else {
                std::fs::write(&args[2], input).unwrap();
            }
            return;
        }
        let mut g = start();
        g.player.pos = [8.5, 83., 14.5];
        g.player.pitch = -0.24;
        if path == "--tower-water" {
            // Look into the running cutter's supply channel. Keep both
            // falls, the rail line, and the rest of the island active.
            g.player.base = [0, 0];
            g.player.pos = [3.5, 83., 12.5];
            g.player.yaw = 0.;
            g.player.pitch = -0.72;
            assert_eq!(g.block([1, 82, 10]), farcraft::fluid::WATER);
            assert_eq!(g.block([2, 82, 10]), farcraft::fluid::STREAM);
            assert_eq!(g.block([5, 82, 10]), farcraft::fluid::LAVA);
            tower_reference(&args[2], g, path);
            return;
        }
        if matches!(path.as_str(), "--tower" | "--tower-pass") {
            tower_view(&mut g);
            tower_reference(&args[2], g, path);
            return;
        }
        if matches!(path.as_str(), "--trace" | "--world-trace") {
            // Guests observe this fixture without modifying the equipment.
            // Recreate the host simulation at each reported tick, including
            // the ticks falling between the normal one-second log samples.
            for arg in &args[2..] {
                let tick: u32 = arg.parse().unwrap();
                // The four-player minute starts after the initial warm-up.
                assert!((g.ticks..=9000).contains(&tick));
                let elapsed = tick - g.ticks;
                advance(&mut g, elapsed);
                if path == "--world-trace" {
                    trace::print_world(&g);
                }
                println!(
                    "LIVE {} {} {} {}",
                    g.ticks,
                    g.sim.nodes,
                    g.sim.bodies,
                    g.total(PLUME)
                );
            }
            return;
        }
        if let Some(out) = args.get(2) {
            let data = std::fs::read(out).unwrap();
            let mut copy = Game::new(g.terrain);
            save::decode(&data).unwrap().restore(&mut copy);
            let dt = copy.ticks - g.ticks;
            assert!(dt > 120 && dt < 600);
            let initial = chests(&g);
            advance(&mut g, dt);
            assert_ne!(chests(&g), initial);
            assert!(save::encode(&g, 2) == data);
            println!("PC/PPSSPP {dt} ticks exact {initial:?} -> {:?}", chests(&g));
        } else {
            std::fs::write(path, save::encode(&g, 1)).unwrap();
        }
        return;
    }
    let a = run(false, false);
    let b = run(true, false);
    assert!(a == b);
    if args.get(1).is_some_and(|mode| mode == "--save-hour") {
        tower::write_hour(&args[2], &a);
    }
    println!("byte-identical after 60 minutes");
}

// The recorded schedules below use the original PEARL-only room. Select
// its lighting before preloading anything, even in an all-features test.
#[cfg(all(test, feature = "lamp-prefix"))]
fn original_lighting(_g: &mut Game) {
    #[cfg(feature = "lava-light")]
    {
        _g.terrain.lava_light = false;
    }
}

// Step the same island at the measured four-VBlank cadence. No GPU
// instructions or wall-clock assumptions enter the reference geometry.
#[cfg(feature = "lamp-prefix")]
#[test]
fn tower_replacements_reach_the_renderer_during_production() {
    use farcraft::stream::{Stream, DETAIL_LIMIT};
    let mut g = start();
    tower_view(&mut g);
    let data = save::encode(&g, 1);
    save::decode(&data).unwrap().restore(&mut g);
    g.paused = false;
    original_lighting(&mut g);
    let fresh = |game: &Game| {
        let mut s = Stream::new(game.terrain, 1, DETAIL_LIMIT);
        #[cfg(feature = "spans")]
        {
            s.allocation = farcraft::stream::Allocation::Spans;
        }
        s.focus(game.player.base, [-0.56, -0.82], [0.; 2]);
        s.preload_batch(&game.edits, usize::MAX, |_, _| {});
        s
    };
    let mut s = fresh(&g);
    let mut updates = 0;
    let mut published = 0;
    for frame in 0..61 {
        g.advance(
            match frame {
                0 => 0,
                1 => 50050,
                _ => 66733,
            },
            |_| Input::default(),
        );
        if !g.pending.is_empty() {
            updates += 1;
            for (k, mask) in g.pending.drain(..) {
                assert_eq!(mask, 0b110000);
                s.dirty_sections(k, mask);
            }
        }
        s.focus(g.player.base, [-0.56, -0.82], [0.; 2]);
        for _ in 0..3 {
            if let Some(i) = s.step_with(&g.edits) {
                published += 1;
                let reference = fresh(&g);
                let (a, b) = (&s.slots[i], &reference.slots[i]);
                assert_eq!(a.key, b.key);
                assert!(
                    a.mesh.vertices == b.mesh.vertices,
                    "stale vertices at tick {}",
                    g.ticks
                );
                assert_eq!(a.rim, b.rim);
                break;
            }
        }
    }
    assert_eq!(chests(&g), [7, 7]);
    assert_eq!(updates, 39);
    assert_eq!(published, updates);
    #[cfg(feature = "mesh-recall")]
    assert_eq!(s.stats.recalled, updates - 2);
}

#[cfg(feature = "lamp-prefix")]
#[test]
fn several_cutters_make_progress_while_both_shafts_collect() {
    use farcraft::stream::{Stream, DETAIL_LIMIT};
    // Model two, three or four VBlanks per frame for about four seconds.
    // Start with a three-VBlank interval in the slowest trace.
    for (frames, interval) in [(61, 66_733), (81, 50_050), (121, 33_367)] {
        for n in [2, 3] {
            let mut g = start_lines(&[0, 16, 32][..n]);
            tower_view(&mut g);
            let data = save::encode(&g, 1);
            save::decode(&data).unwrap().restore(&mut g);
            g.paused = false;
            original_lighting(&mut g);
            let fresh = |game: &Game| {
                let mut s = Stream::new(game.terrain, 1, DETAIL_LIMIT);
                s.focus(game.player.base, [-0.56, -0.82], [0.; 2]);
                s.preload_batch(&game.edits, usize::MAX, |_, _| {});
                s
            };
            let mut s = fresh(&g);
            let mut counts = [[0; 2]; 3];
            let mut changes = [0; 3];
            let mut last = [None; 3];
            let mut switches = [0; 3];
            let mut intervals = [0; 3];
            let mut longest = [0; 3];
            let mut published = 0;
            for frame in 0..frames {
                g.advance(
                    match frame {
                        0 => 0,
                        1 if frames == 61 => 50_050,
                        _ => interval,
                    },
                    |_| Input::default(),
                );
                for (k, mask) in g.pending.drain(..) {
                    assert_eq!(k[1], 0);
                    changes[k[0] as usize] += 1;
                    s.dirty_sections(k, mask);
                }
                for i in 0..n {
                    intervals[i] += 1;
                    longest[i] = longest[i].max(intervals[i]);
                }
                s.focus(g.player.base, [-0.56, -0.82], [0.; 2]);
                for _ in 0..3 {
                    if let Some(i) = s.step_with(&g.edits) {
                        let reference = fresh(&g);
                        let (a, b) = (&s.slots[i], &reference.slots[i]);
                        assert_eq!(a.key, b.key);
                        assert!(a.mesh.vertices == b.mesh.vertices);
                        assert_eq!(a.rim, b.rim);
                        let x = a.key.unwrap()[0];
                        let material = g.block([4 + x * 16, 82, 10]);
                        assert!(matches!(material, 0 | 12));
                        let x = x as usize;
                        counts[x][usize::from(material == 12)] += 1;
                        if last[x].replace(material).is_some_and(|old| old != material) {
                            switches[x] += 1;
                        }
                        intervals[x] = 0;
                        published += 1;
                        break;
                    }
                }
            }
            println!(
                "frames={frames} lines={n} changes={changes:?} published={published} \
                 states={counts:?} switches={switches:?} longest={longest:?}"
            );
            assert_eq!(chests(&g), [7, 7]);
            #[cfg(feature = "mesh-recall")]
            println!("recalled={} peak_B={}", s.stats.recalled, s.stats.peak);
            #[cfg(all(feature = "mesh-bank", feature = "fair-edits"))]
            {
                assert!(s.stats.peak <= DETAIL_LIMIT);
                if frames == 61 {
                    assert!(s.stats.recalled >= 18);
                } else {
                    // After two distinct states per producer, every change
                    // at these cadences can use its matching retired geometry.
                    assert_eq!(s.stats.recalled, published - 2 * n as u32);
                }
            }
            assert_eq!(g.total(12), 185 * n);
            assert!(changes[..n]
                .iter()
                .all(|&v| v == if frames == 61 { 39 } else { 40 }));
            if cfg!(feature = "fair-edits") {
                for i in 0..n {
                    assert!(longest[i] <= 6);
                    assert!(counts[i].iter().all(|&v| v >= 6));
                    assert!(switches[i] >= 10);
                }
            }
            // Stop the machines. Any coalesced change must still reach the screen.
            for _ in 0..3 * n {
                s.step_with(&g.edits);
            }
            assert_eq!(s.pending(), 0);
            assert!(!s.pending_edits());
            let expected = fresh(&g);
            for (a, b) in s.slots.iter().zip(&expected.slots) {
                assert!(a.mesh.vertices == b.mesh.vertices);
                assert_eq!(a.rim, b.rim);
            }
        }
    }
}

// Keep the two outside lines full. Only the middle line is unloaded, using
// the player's ordinary chest interaction. A save may occur with uncollected
// output in all three intakes or while only the middle cutter is turning.
#[test]
fn full_stone_bins_resume_independently_while_the_tower_keeps_collecting() {
    use farcraft::inventory::MAX_STACK;
    let capacity = usize::from(MAX_STACK);
    let boxes = [5, 21, 37].map(|x| [x, 82, 12]);
    let check = |g: &Game, i: usize| {
        let [x, y, z] = boxes[i];
        for (p, k, q) in [(boxes[i], CHEST, MAX_STACK), ([x - 1, y, z], INTAKE, 1)] {
            let slot = g.sim.node(p).unwrap();
            assert_eq!((slot.kind, slot.item, slot.count), (k, 12, q));
        }
    };
    let run = |restore: bool| {
        let mut g = start_lines(&[0, 16, 32]);
        let first = chests(&g);
        let mut before = 0;
        for interval in 1..=60 {
            advance(&mut g, 3600);
            if restore && matches!(interval, 4 | 7 | 30) {
                let snapshot = save::encode(&g, interval);
                save::decode(&snapshot).unwrap().restore(&mut g);
                assert_eq!(snapshot, save::encode(&g, interval));
                g.paused = false;
            }
            if interval >= 4 {
                check(&g, 0);
                check(&g, 2);
            }
            if interval == 4 {
                check(&g, 1);
                before = g.total(12);
                assert_eq!(before, 3 * (capacity + 1));
                assert!(g.interact(boxes[1]));
                assert_eq!(g.bag.count(12), MAX_STACK);
                assert_eq!(g.total(12), before);
                assert!(!g.interact(boxes[0]));
            } else if (5..=7).contains(&interval) {
                let count = g.sim.node(boxes[1]).unwrap().count;
                assert!((1..MAX_STACK).contains(&count));
                assert!(g.total(12) > before);
                before = g.total(12);
            } else if interval >= 8 {
                check(&g, 1);
                assert_eq!(g.total(12), 3 * (capacity + 1) + capacity);
            }
            assert!(!g.sim.blocked);
        }
        assert_eq!(g.sim.deferred, 0);
        assert_eq!(g.total(7), 240);
        let last = chests(&g);
        assert!(last.iter().zip(first).all(|(&a, b)| a - b > 1100));
        let data = save::encode(&g, 11);
        println!(
            "loaded={restore} boxes={last:?} basalt={} plume={} grain={} bytes={}",
            g.total(12),
            g.total(PLUME),
            g.total(GRAIN),
            data.len()
        );
        data
    };
    assert!(run(false) == run(true));
}

// The first changed chunk pays for a normal job. For additional chunks,
// accept only exact matches that need a single preparation step.
#[cfg(all(feature = "mesh-bank", feature = "fair-edits"))]
#[test]
fn group_completed_meshes_only_and_keep_every_cutter_visible() {
    for yield_after_build in [false, true] {
        grouped_edits(yield_after_build);
    }
}

// The step cap is deterministic. Model a frame with enough time left
// after a new mesh and one that exhausts its allowance on that build.
#[cfg(all(test, feature = "mesh-bank", feature = "fair-edits"))]
fn grouped_edits(yield_after_build: bool) {
    use farcraft::stream::{Stream, DETAIL_LIMIT};
    let mut g = start_lines(&[0, 16, 32]);
    tower_view(&mut g);
    let data = save::encode(&g, 1);
    save::decode(&data).unwrap().restore(&mut g);
    g.paused = false;
    original_lighting(&mut g);
    let fresh = |g: &Game| {
        let mut s = Stream::new(g.terrain, 1, DETAIL_LIMIT);
        s.focus(g.player.base, [0., -1.], [0.; 2]);
        s.preload_batch(&g.edits, usize::MAX, |_, _| {});
        s
    };
    let mut s = fresh(&g);
    let mut seen = [[0; 2]; 3];
    let mut grouped = 0;
    let mut pending = 0;
    let mut max_updates = 0;
    for _ in 0..60 {
        g.advance(66_667, |_| Input::default());
        for (k, mask) in g.pending.drain(..) {
            s.dirty_sections(k, mask);
        }
        s.focus(g.player.base, [0., -1.], [0.; 2]);
        let reference = fresh(&g);
        let mut updates = 0;
        for _ in 0..6 {
            if s.pending() == 0 || updates > 0 && !s.next_is_retired(&g.edits) {
                break;
            }
            let before = s.stats.recalled;
            let output = s.step_with(&g.edits);
            if updates > 0 {
                assert!(output.is_some());
                assert_eq!(s.stats.recalled, before + 1);
                grouped += 1;
            }
            if let Some(i) = output {
                updates += 1;
                let (a, b) = (&s.slots[i], &reference.slots[i]);
                assert_eq!(a.key, b.key);
                assert!(a.mesh.vertices == b.mesh.vertices);
                assert_eq!(a.rim, b.rim);
                let [x, z] = a.key.unwrap();
                assert_eq!(z, 0);
                let m = g.block([4 + 16 * x, 82, 10]);
                assert!(matches!(m, 0 | 12));
                seen[x as usize][usize::from(m == 12)] += 1;
                if yield_after_build && s.stats.recalled == before {
                    break;
                }
            }
        }
        max_updates = max_updates.max(updates);
        pending += usize::from(s.pending() > 0);
    }
    println!("grouped={grouped} pending={pending} published={} reused={} maximum={max_updates} states={seen:?}",s.stats.generated-9,s.stats.recalled);
    assert_eq!(chests(&g), [7, 7]);
    assert_eq!(g.total(12), 555);
    if yield_after_build {
        assert_eq!((grouped, max_updates, pending), (1, 2, 58));
        assert_eq!((s.stats.generated - 9, s.stats.recalled), (60, 18));
        assert!(seen.iter().flatten().all(|&n| n >= 6));
    } else {
        assert_eq!((grouped, max_updates, pending), (73, 3, 5));
        assert_eq!((s.stats.generated - 9, s.stats.recalled), (115, 108));
        assert!(seen.iter().flatten().all(|&n| n >= 18));
    }
    assert_eq!(s.stats.rejected, 0);
}

// Restored slots begin with the first state of each machine already visible.
#[cfg(all(test, feature = "mesh-start", feature = "spans"))]
#[test]
fn use_the_original_cutter_meshes_on_the_first_return() {
    for retain in [false, true] {
        first_return(retain);
    }
}

#[cfg(all(test, feature = "mesh-start", feature = "spans"))]
fn first_return(retain: bool) {
    use farcraft::stream::{Allocation, Stream, DETAIL_LIMIT};
    let mut g = cutters();
    let data = save::encode(&g, 1);
    save::decode(&data).unwrap().restore(&mut g);
    g.paused = false;
    original_lighting(&mut g);
    let center = g.player.base;
    let mut s = Stream::new(g.terrain, 6, DETAIL_LIMIT);
    s.allocation = Allocation::Spans;
    let focus = |s: &mut Stream| s.focus(center, [0., -1.], [0.; 2]);
    focus(&mut s);
    if retain {
        let empty = farcraft::edit::Edits::default();
        s.preload_balanced(&empty, |_, _| {});
        let kept = s
            .retain_natural(g.terrain, center, &empty, &g.edits)
            .unwrap();
        assert!(kept > 0 && kept < 169);
        s.preload_batch(&g.edits, usize::MAX, |_, _| {});
    } else {
        s.preload_balanced(&g.edits, |_, _| {});
    }
    let original = g.edits.clone();
    for step in 1..=6 {
        advance(&mut g, 6);
        assert_eq!(g.edits == original, step % 2 == 0);
        for (k, mask) in g.pending.drain(..) {
            s.dirty_sections(k, mask);
        }
        focus(&mut s);
        assert_eq!(s.pending(), 3);
        let mut reference = Stream::new(g.terrain, 1, DETAIL_LIMIT);
        focus(&mut reference);
        reference.preload_batch(&g.edits, usize::MAX, |_, _| {});
        let before = s.stats.recalled;
        for _ in 0..3 {
            assert_eq!(s.next_is_retired(&g.edits), step > 1);
            let mut published = None;
            for _ in 0..8 {
                published = s.step_with(&g.edits);
                if published.is_some() {
                    break;
                }
            }
            let slot = &s.slots[published.unwrap()];
            let expected = reference
                .slots
                .iter()
                .find(|other| other.key == slot.key)
                .unwrap();
            assert!(slot.mesh.vertices == expected.mesh.vertices);
            assert_eq!(slot.rim, expected.rim);
        }
        assert_eq!(s.stats.recalled - before, if step == 1 { 0 } else { 3 });
    }
    assert_eq!(s.stats.rejected, 0);
    println!(
        "first return {} of 18, peak {}",
        s.stats.recalled, s.stats.peak
    );
}

#[cfg(feature = "lava-light")]
#[test]
fn glowing_cutters_relight_and_clear_their_neighbors_after_reload() {
    use farcraft::stream::{Stream, DETAIL_LIMIT};
    let mut g = cutters();
    let bytes = save::encode(&g, 1);
    save::decode(&bytes).unwrap().restore(&mut g);
    assert!(g.terrain.lava_light);
    g.paused = false;
    let fresh = |g: &Game| {
        let mut s = Stream::new(g.terrain, 2, DETAIL_LIMIT);
        s.focus([0, 0], [0., -1.], [0.; 2]);
        s.preload_batch(&g.edits, usize::MAX, |_, _| {});
        s
    };
    let mut s = fresh(&g);
    for _ in 0..4 {
        advance(&mut g, 6);
        assert!(!g.pending.is_empty());
        for (k, mask) in g.pending.drain(..) {
            s.dirty_sections(k, mask);
        }
        s.focus([0, 0], [0., -1.], [0.; 2]);
        for _ in 0..80 {
            if s.pending() == 0 {
                break;
            }
            s.step_with(&g.edits);
        }
        assert_eq!(s.pending(), 0);
        let reference = fresh(&g);
        for (a, b) in s.slots.iter().zip(reference.slots) {
            assert_eq!(a.key, b.key);
            assert!(
                a.mesh.vertices == b.mesh.vertices,
                "stale light in {:?}",
                a.key
            );
            assert_eq!(a.rim, b.rim);
        }
    }
    assert_eq!(s.stats.rejected, 0);
}

// The offline timing analysis needs the actual set of dirty keys at
// every tick, including the first tick after a PPSSPP slot is restored.
#[test]
fn cutter_trace_changes_only_the_expected_keys_every_six_ticks() {
    let mut g = cutters();
    save::decode(&save::encode(&g, 1)).unwrap().restore(&mut g);
    g.paused = false;
    let mut cycles = 0;
    assert_eq!(g.ticks, 2952);
    assert!(g.pending.is_empty());
    let base = g.player.base;
    for dt in 1..=300 {
        advance(&mut g, 1);
        assert_eq!(g.player.base, base);
        if dt % 6 == 0 {
            cycles += 1;
            g.pending.sort_unstable();
            // A changing obstacle next to each lava feed also changes
            // light in the surrounding chunks when emission is enabled.
            let expected: &[[i32; 2]] = if cfg!(feature = "lava-bounds") {
                &[[-1, 0], [0, 0], [0, 1], [1, 0], [1, 1], [2, 0], [2, 1]]
            } else if cfg!(feature = "lava-light") {
                &[
                    [-1, 0],
                    [-1, 1],
                    [0, 0],
                    [0, 1],
                    [1, 0],
                    [1, 1],
                    [2, 0],
                    [2, 1],
                ]
            } else {
                &[[0, 0], [1, 0], [2, 0]]
            };
            assert_eq!(
                g.pending.len(),
                expected.len(),
                "tick {dt}: {:?}",
                g.pending
            );
            for (&(key, mask), &target) in g.pending.iter().zip(expected) {
                assert_eq!(key, target, "tick {dt}");
                assert_ne!(mask, 0);
            }
            g.pending.clear();
        } else {
            assert!(g.pending.is_empty(), "tick {dt}");
        }
    }
    assert_eq!(cycles, 50);
}
