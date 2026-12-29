//! PC only. World traversal and stationary convergence. No simulated GE times.
use farcraft::{
    lod::Horizon,
    play::Game,
    save,
    stream::Stream,
    terrain::{Biome, Terrain},
};
use farcraft_me::{game::*, host::Fifo};
use std::{
    sync::OnceLock,
    thread,
    time::{Duration, Instant},
};
fn clock() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_micros() as u64
}
fn locate(t: Terrain, b: Biome) -> [i32; 2] {
    let mut closest = None;
    for x in -48..=48 {
        for z in -48..=48 {
            if t.biome(x * 16 + 8, z * 16 + 8) == b {
                let candidate = (x * x + z * z, [x, z]);
                if closest.is_none_or(|old| candidate < old) {
                    closest = Some(candidate)
                }
            }
        }
    }
    closest.unwrap().1
}
fn route(seed: u32, biome: Biome, d: i32) {
    let t = Terrain::islands(seed);
    let start = locate(t, biome);
    let mut g = Game::new(t);
    let mut s = Stream::new(t, 6, 8 << 20);
    s.occlude = true;
    let mut h = Horizon::new(d);
    let mut p = Pipeline::new(
        Some(Fifo::new(Duration::ZERO)),
        Mode::Full,
        4,
        Timer {
            now: clock,
            idle: thread::yield_now,
        },
    );
    p.parallel(2, false);
    p.budget.offload = true;
    s.focus(start, [0., -1.], [0.; 2]);
    while s.pending() > 0 {
        s.step_with(&g.edits);
    }
    h.sync(&s, |_| {});
    let mut loc = start.map(|v| v as f64 * 16. + 8.);
    let mut path = Vec::new();
    for phase in [
        "high", "dive", "climb", "orbit", "reverse", "edit", "out", "back", "save", "settle",
    ] {
        let (n, speed) = match phase {
            "high" => (90, 30.),
            "dive" | "climb" => (45, 60.),
            "orbit" => (120, 60.),
            "reverse" => (90, 60.),
            "edit" => (90, 100.),
            "out" => (450, 100.),
            "back" => (path.len(), 100.),
            "save" => (1, 0.),
            _ => (1600, 0.),
        };
        let before = p.stats;
        let mut holes = 0;
        let mut backlog = 0;
        let mut edits = 0;
        let mut steps = 0;
        let begin = clock();
        for i in 0..n {
            let yaw = match phase {
                "orbit" => i as f64 * std::f64::consts::TAU / 60.,
                "reverse" if i >= 45 => std::f64::consts::PI,
                "out" => 0.6,
                "back" => std::f64::consts::PI + 0.6,
                _ => 0.,
            };
            let dir = [yaw.sin(), -yaw.cos()];
            if phase == "back" {
                loc = path.pop().unwrap();
            } else if speed > 0. {
                path.push(loc);
                for j in 0..2 {
                    loc[j] += dir[j] * speed / 30.;
                }
            }
            let k = loc.map(|v| (v / 16.).floor() as i32);
            let height = match phase {
                "dive" => 210. - i as f32 * 3.,
                "climb" => 75. + i as f32 * 3.,
                _ => 210.,
            };
            let v = View {
                height,
                speed: speed as f32,
                forward: dir.map(|u| u as f32),
                motion: if speed == 0. {
                    [0.; 2]
                } else {
                    dir.map(|u| u as f32)
                },
            };
            p.local = loc.map(|x| x.rem_euclid(16.) as f32);
            if phase == "edit" && i % 3 == 0 {
                let cell = [k[0] * 16 + 15, 88, k[1] * 16 + ((i % 12) as i32)];
                edits += g.modify(cell, if i % 9 == 0 { 15 } else { 10 }) as usize;
                for (u, m) in g.pending.drain(..) {
                    s.dirty_sections(u, m);
                }
            }
            if phase == "save" {
                assert_eq!(k, start);
                let bytes = save::encode(&g, 13);
                save::decode(&bytes).unwrap().restore(&mut g);
                assert_eq!(bytes, save::encode(&g, 13));
            }
            s.focus(k, v.forward, v.motion);
            p.meter = Default::default();
            p.frame(&mut s, &mut h, &g.edits, v, |_| {}, |_| {});
            p.ahead(&s, &h, &g.edits, v);
            thread::sleep(Duration::from_micros(150));
            p.presented();
            steps += 1;
            backlog = backlog.max(s.pending());
            holes += (!s.has(k)) as usize;
            assert!(p.pending() <= 8 && p.meter.rejected == 0 && s.pending() <= 169);
            if phase == "settle" && s.pending() == 0 && p.pending() == 0 && h.deferred == 0 {
                break;
            }
        }
        let a = p.stats;
        println!("{seed},{biome:?},{},{},{d},{phase},{steps},{},{},{},{},{},{},{holes},{backlog},{edits},{}",start[0],start[1],clock()-begin,a.cpu-before.cpu,a.chunks-before.chunks,a.patches-before.patches,a.cancelled-before.cancelled,a.stale-before.stale,a.peak_bytes);
    }
    assert_eq!((s.pending(), h.deferred, p.stats.errors), (0, 0, 0));
    assert!(p.stop());
    let mut cpu = Stream::new(t, 6, 8 << 20);
    cpu.focus(start, [0., -1.], [0.; 2]);
    while cpu.pending() > 0 {
        cpu.step_with(&g.edits);
    }
    for (a, b) in s.slots.iter().zip(cpu.slots.iter()) {
        assert!(a.key == b.key && a.rim == b.rim && a.mesh.vertices == b.mesh.vertices);
    }
    let mut far = Horizon::new(d);
    far.sync(&cpu, |_| {});
    assert!(h.geometry == far.geometry && h.skirts == far.skirts);
}
fn main() {
    println!("seed,biome,x,z,distance,phase,n,wall_us,cpu,near,far,cancel,stale_rejected,holes,queue,edits,memory");
    for seed in [7, 73, 91] {
        for b in [Biome::Highland, Biome::Beach, Biome::Meadow, Biome::Forest] {
            route(seed, b, 512);
        }
    }
    for d in [1024, 2048] {
        route(73, Biome::Forest, d);
    }
}
