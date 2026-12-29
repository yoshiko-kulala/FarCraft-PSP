//! PC only. Same input and number of logical steps for all four paths.
use farcraft::{edit, lod::Horizon, play::Game, save, stream::Stream, terrain::Terrain};
use farcraft_me::{game::*, host::Fifo};
use std::{
    sync::OnceLock,
    thread,
    time::{Duration, Instant},
};
fn now() -> u64 {
    static CLOCK: OnceLock<Instant> = OnceLock::new();
    CLOCK.get_or_init(Instant::now).elapsed().as_micros() as u64
}
fn test(name: &str, r: i32, d: i32, slots: usize) {
    let cpu = name.ends_with("cpu");
    let mut p = Pipeline::new(
        (!cpu).then(|| Fifo::new(Duration::ZERO)),
        if cpu { Mode::Cpu } else { Mode::Full },
        4,
        Timer {
            now,
            idle: thread::yield_now,
        },
    );
    if !name.starts_with("old") {
        p.parallel(slots, false);
    }
    p.lockstep = cpu;
    let t = Terrain::islands(7);
    let mut s = Stream::new(t, r, 8 << 20);
    let mut h = Horizon::new(d);
    let mut game = Game::new(t);
    s.focus([0; 2], [0., -1.], [0.; 2]);
    while s.pending() > 0 {
        p.near(&mut s, &game.edits, View::default(), true).unwrap();
    }
    p.horizon(&s, &mut h, |_| {});
    h.sync(&s, |_| {});
    p.presented();
    p.stats = Stats::default();
    let mut x = 8f64;
    let mut z = 8f64;
    for (phase, steps, speed) in [
        ("idle", 30, 0.),
        ("walk", 120, 5.),
        ("build", 45, 0.),
        ("glide", 120, 30.),
        ("dive", 45, 60.),
        ("turn", 60, 60.),
        ("reverse", 60, 60.),
        ("edit", 60, 15.),
        ("out", 450, 100.),
        ("return", 450, 100.),
        ("save", 1, 0.),
        ("settle", 1200, 0.),
    ] {
        let before = p.stats;
        p.meter = Default::default();
        let mut peak = 0;
        let mut holes = 0;
        let mut fill = 0;
        let mut samples = 0;
        let start = now();
        for i in 0..steps {
            let a = match phase {
                "turn" if i > 24 => 1.57,
                "glide" => 0.9 * (i as f64 / 31.).sin(),
                "reverse" if i >= 30 => std::f64::consts::PI,
                "return" => std::f64::consts::PI,
                "walk" => 0.785,
                _ => 0.,
            };
            let (dx, dz) = a.sin_cos();
            x += speed * dx / 30.;
            z -= speed * dz / 30.;
            let k = [(x / 16.).floor() as i32, (z / 16.).floor() as i32];
            p.local = [x.rem_euclid(16.) as f32, z.rem_euclid(16.) as f32];
            let forward = [dx as f32, -dz as f32];
            let motion = if speed > 0. { forward } else { [0.; 2] };
            let height = match phase {
                "glide" => 200.,
                "dive" => 200. - i as f32 * 3.,
                "out" | "return" => 120.,
                _ => 36.,
            };
            let view = View {
                speed: speed as f32,
                height,
                forward,
                motion,
            };
            if matches!(phase, "build" | "edit") && i % 3 == 0 {
                let cell = [k[0] * 16 + (i / 3) % 16, 79 + i % 4, k[1] * 16 + 3];
                game.modify(cell, 10);
                edit::affected(cell, |key| s.dirty(key));
            }
            if phase == "save" {
                let v = save::encode(&game, 7);
                save::decode(&v).unwrap().restore(&mut game);
                assert_eq!(v, save::encode(&game, 7));
            }
            s.focus(k, forward, motion);
            p.frame(&mut s, &mut h, &game.edits, view, |_| {}, |_| {});
            p.ahead(&s, &h, &game.edits, view);
            thread::sleep(Duration::from_micros(200));
            p.presented();
            peak = peak.max(s.pending());
            fill = fill.max(h.fallback);
            holes += (!s.has(k)) as u32;
            samples += 1;
            if phase == "settle" && s.pending() == 0 && p.pending() == 0 && h.deferred == 0 {
                break;
            }
        }
        let b = p.stats;
        println!("{name},{},{d},{slots},{phase},{samples},{},{},{},{},{},{},{},{},{},{holes},{fill},{peak},{},{},{},{},{},{},{}",
            r*2+1,now()-start,b.cpu-before.cpu,b.chunks-before.chunks,b.patches-before.patches,b.cpu_far-before.cpu_far,
            b.wait_us-before.wait_us,b.cancelled-before.cancelled,b.stale-before.stale,b.peak_bytes,p.meter.moved,p.meter.skips,p.meter.blocked,p.meter.max_depth,b.errors,b.waste-before.waste,p.meter.rejected);
    }
    assert!(p.stop());
    assert_eq!(s.pending(), 0);
    assert_eq!(p.stats.errors, 0);
    let mut check = Stream::new(t, r, 8 << 20);
    check.focus(s.center, [0., -1.], [0.; 2]);
    while check.pending() > 0 {
        check.step_with(&game.edits);
    }
    for (l, r) in s.slots.iter().zip(&check.slots) {
        assert_eq!(l.key, r.key);
        assert_eq!(l.rim, r.rim);
        assert!(l.mesh.vertices == r.mesh.vertices);
    }
    let mut far = Horizon::new(d);
    far.sync(&check, |_| {});
    assert!(far.geometry == h.geometry);
    assert!(far.skirts == h.skirts);
}
fn main() {
    println!("name,side,distance,slots,phase,n,wall_us,cpu,me,far,scfar,wait_us,cancel,stale,peak_bytes,holes,fill,queue,copied,reused,pressure,depth,errors,waste,rejected");
    for r in [6, 4, 8] {
        for d in [512, 256, 1024, 2048] {
            for name in ["oldcpu", "oldme", "cpu", "me"] {
                test(name, r, d, if name == "me" { 2 } else { 1 });
            }
        }
    }
    for n in [1, 3, 4, 8] {
        test("me", 6, 512, n);
    }
}
