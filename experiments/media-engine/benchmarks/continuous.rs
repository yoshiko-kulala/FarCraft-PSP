//! PC only. Logical input steps are 1/30 s. Wall clock includes a synthetic frame workload.
use farcraft::{edit::Edits, lod::Horizon, stream::Stream, terrain::Terrain};
use farcraft_me::{game::*, host::Threads};
use std::{
    io::{self, Write},
    sync::OnceLock,
    thread,
    time::{Duration, Instant},
};

fn now() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_micros() as u64
}
fn bench(mode: Mode) {
    let t = Terrain::islands(7);
    let mut stream = Stream::new(t, 6, 8 << 20);
    let mut h = Horizon::new(512);
    let mut edits = Edits::default();
    let backend = (mode != Mode::Cpu).then(|| Threads::new(1, Duration::ZERO));
    let mut p = Pipeline::new(
        backend,
        mode,
        4,
        Timer {
            now,
            idle: thread::yield_now,
        },
    );
    stream.focus([0, 0], [0., -1.], [0.; 2]);
    while stream.pending() > 0 {
        p.near(&mut stream, &edits, View::default(), true).unwrap();
    }
    p.horizon(&stream, &mut h, |_| {});
    h.sync(&stream, |_| {});
    p.presented();
    p.stats = Stats::default();
    let mut x = 8f64;
    let mut z = 8f64;
    let mut frame = 0;
    let mut csv = io::BufWriter::new(io::stdout().lock());
    for (phase, speed, steps) in [
        ("idle", 0., 90),
        ("walk", 5., 180),
        ("diagonal", 15., 240),
        ("turn", 30., 240),
        ("reverse", 60., 240),
        ("stop", 100., 240),
        ("edit", 30., 240),
        ("outbound", 60., 1500),
        ("return", 60., 1500),
        ("settle", 0., 420),
    ] {
        let mut started = now();
        let mut target = stream.center;
        let mut edited = 0;

        for i in 0..steps {
            let prev = now();
            p.lockstep = phase == "settle" && i >= 220;
            let a = match phase {
                "diagonal" => std::f64::consts::FRAC_PI_4,
                "turn" if i >= 120 => std::f64::consts::FRAC_PI_2,
                "reverse" if i % 120 >= 60 => std::f64::consts::PI,
                "return" => std::f64::consts::PI,
                _ => 0.,
            };
            let speed = if phase == "stop" && i >= 120 {
                0.
            } else {
                speed
            };
            let (dx, dz) = a.sin_cos();
            x += speed * dx / 30.;
            z -= speed * dz / 30.;
            let key = [(x / 16.).floor() as i32, (z / 16.).floor() as i32];
            let motion = if speed > 0. {
                [dx as f32, -dz as f32]
            } else {
                [0.; 2]
            };
            let v = View {
                forward: [dx as f32, -dz as f32],
                motion,
                speed: speed as f32,
                height: if speed > 5. {
                    125. + 60. * (frame as f32 * 0.025).sin()
                } else {
                    36.
                },
            };
            if phase == "edit"
                && (p.pending() > 0 || mode == Mode::Cpu)
                && i >= edited * 20
                && edited < 12
            {
                let k = p.inflight_chunk().unwrap_or(key);
                edits.set(t, [k[0] * 16 + 8, 80 + edited % 5, k[1] * 16 + 8], 15);
                stream.dirty(k);
                edited += 1;
            }
            stream.focus(key, v.forward, motion);
            if key != target {
                started = now();
                target = key;
            }
            p.frame(&mut stream, &mut h, &edits, v, |_| {}, |_| {});
            if stream.has(key) {
                started = now();
            }
            // Deterministic amount requested, actual sleep included in each row.
            thread::sleep(Duration::from_micros(250));
            p.presented();
            let s = p.stats;
            assert!(p.pending() <= 1 && stream.pending() <= 169);
            writeln!(csv,"{mode:?},{phase},{frame},{speed},{x:.3},{z:.3},{:.2},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                v.height,now()-prev,stream.pending(),p.pending(),s.sent,s.done,s.cpu,s.columns,s.chunks,s.patches,s.cpu_far,s.oldest_us,s.busy_us,s.wait_us,s.screen_us,s.screen_n,s.fallback,s.cancelled,s.waste,h.fallback,(!stream.has(key)) as u32,s.peak_bytes,s.peak_vertices,s.bytes,edited,stream.stats.discarded,if stream.has(key){0}else{now()-started}).unwrap();
            frame += 1;
        }
    }
    assert!(p.stop() && stream.pending() == 0);
}
fn lod() {
    let t = Terrain::islands(7);
    let h = |x, z| t.ground(x, z).surface() as f64;
    for d in [4, 8, 16, 32] {
        let mut error = 0.;
        let mut peak = 0f64;
        let mut n = 0;
        for z in (-512..512).step_by(3) {
            for x in (-512..512).step_by(3) {
                let u = i32::div_euclid(x, d) * d;
                let v = i32::div_euclid(z, d) * d;
                let a = (x - u) as f64 / d as f64;
                let b = (z - v) as f64 / d as f64;
                let y = (1. - b) * ((1. - a) * h(u, v) + a * h(u + d, v))
                    + b * ((1. - a) * h(u, v + d) + a * h(u + d, v + d));
                let diff = (y - h(x, z)).abs();
                error += diff;
                peak = peak.max(diff);
                n += 1;
            }
        }
        eprintln!(
            "LOD step={d} n={n} mae={:.3} max={peak:.3}",
            error / n as f64
        );
    }
}
fn main() {
    println!("mode,phase,frame,speed,x,z,height,wall_us,queue,inflight,sent,done,cpu,cols,chunks,far,scfar,oldest_us,busy_us,wait_us,screen_us,screen_n,fallback,cancelled,waste,fill,gap,bytes,peak_mesh,output,edits,discarded,missing_us");
    for mode in [Mode::Cpu, Mode::Split, Mode::Full] {
        bench(mode);
    }
    lod();
}
