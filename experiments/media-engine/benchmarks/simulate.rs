use farcraft::terrain::Terrain;
use farcraft_me::{
    host::Threads,
    trace::{route, Batch},
    worker::*,
    Backend, Cpu, Job, Queue,
};
use std::{
    fs::File,
    hint::black_box,
    io::{BufWriter, Write},
    thread,
    time::{Duration, Instant},
};

fn csv(name: &str, header: &str) -> BufWriter<File> {
    let mut f = BufWriter::new(
        File::create(format!("{}/{}.csv", std::env::var("OUTPUT").unwrap(), name)).unwrap(),
    );
    writeln!(f, "{header}").unwrap();
    f
}
fn task() -> Task {
    Task::new(Command::new(Terrain::islands(7), 0, 0))
}
fn consume(t: &Task) -> (usize, u64) {
    // Simulate reading published geometry, including UVs and color.
    let mut hash = 0u64;
    let mut push = |v: u64| hash = hash.rotate_left(7).wrapping_add(v).wrapping_mul(0x9e3779b1);
    if t.cmd.stage == Stage::Far {
        let v = t.data.far_ref();
        for a in v {
            push(
                a.color as u64
                    | (a.xyz[0] as u16 as u64) << 16
                    | (a.xyz[1] as u16 as u64) << 32
                    | (a.xyz[2] as u16 as u64) << 48,
            );
        }
        (v.len() * 8, hash)
    } else {
        let v = t.data.vertices_ref();
        for a in v {
            push(
                u16::from_le_bytes(a.uv) as u64
                    | (a.color as u64) << 16
                    | (u32::from_le_bytes([a.xyz[0] as u8, a.xyz[1] as u8, a.xyz[2] as u8, a.pad])
                        as u64)
                        << 32,
            );
        }
        (v.len() * 8, hash)
    }
}
fn simulate<B: Backend<Task>>(
    backend: B,
    batches: &[Batch],
    label: &str,
    file: &mut impl Write,
) -> Vec<(Command, usize, u64)> {
    let mut q = Queue::<_, _, 4>::new(backend);
    let mut buffers: Vec<Task> = (0..4).map(|_| task()).collect();
    let mut events = Vec::new();
    let mut starts = [Instant::now(); 4];
    for batch in batches {
        if batch.name == "jump" {
            q.change_world();
        }
        let start = Instant::now();
        if batch.name == "stop" {
            let mut cancelled = 0;
            for group in batch.jobs.chunks(4) {
                let mut ids = Vec::new();
                for cmd in group {
                    let mut t = buffers.pop().unwrap();
                    t.cmd = *cmd;
                    ids.push(q.submit(t, u64::MAX).ok().unwrap());
                }
                if cancelled == 0 {
                    q.poll(0);
                }
                for id in ids {
                    assert!(q.cancel(id));
                }
                while q.active() != 0 {
                    if let Some(r) = q.poll(0) {
                        assert_eq!(r.status, Err(farcraft_me::Error::Cancelled));
                        buffers.push(r.buffer);
                        cancelled += 1;
                    } else {
                        thread::sleep(Duration::from_micros(10));
                    }
                    assert!(start.elapsed() < Duration::from_secs(5));
                }
            }
            writeln!(
                file,
                "{label},stop,{cancelled},0,0,{},,0",
                start.elapsed().as_micros()
            )
            .unwrap();
            continue;
        }
        let mut pending = batch.jobs.iter();
        let mut latencies = vec![];
        let mut bytes = 0;
        let mut work = Duration::ZERO;
        loop {
            let begin = Instant::now();
            while !buffers.is_empty() {
                let Some(cmd) = pending.next() else { break };
                let mut b = buffers.pop().unwrap();
                b.cmd = *cmd;
                let id = q.submit(b, u64::MAX).ok().unwrap();
                starts[id.id as usize % 4] = Instant::now();
            }
            if q.active() == 0 {
                break;
            }
            if let Some(reply) = q.poll(0) {
                reply.status.unwrap();
                latencies.push(starts[reply.ticket.id as usize % 4].elapsed().as_micros());
                let (size, digest) = consume(&reply.buffer);
                bytes += size;
                events.push((reply.buffer.cmd, size, digest));
                buffers.push(reply.buffer);
                work += begin.elapsed();
            } else {
                work += begin.elapsed();
                if !label.ends_with("cpu") {
                    thread::sleep(Duration::from_micros(10));
                }
            }
            assert!(start.elapsed() < Duration::from_secs(20), "worker timeout");
        }
        let elapsed = start.elapsed().as_micros();
        latencies.sort_unstable();
        let p95 = latencies
            .get(latencies.len() * 95 / 100)
            .copied()
            .unwrap_or(0);
        let near = batch
            .jobs
            .iter()
            .filter(|c| c.stage == Stage::Chunk)
            .count();
        writeln!(
            file,
            "{label},{},{near},{},{bytes},{elapsed},{},{p95}",
            batch.name,
            batch.jobs.len() - near,
            work.as_micros()
        )
        .unwrap();
    }
    assert!(q.stop());
    events
}

fn stages() {
    let mut f = csv(
        "stages",
        "stage,input_bytes,output_bytes,median_ns,p95_ns,reserved_bytes",
    );
    let mut t = task();
    t.cmd.x = -224;
    t.cmd.z = 16;
    let mut samples = [const { Vec::new() }; 12];
    for rep in 0..130 {
        for (i, stage) in PIPELINE.into_iter().chain([Stage::FarDirect]).enumerate() {
            t.cmd.stage = stage;
            let start = Instant::now();
            black_box(&mut t).execute().unwrap();
            if rep >= 2 {
                samples[i].push(start.elapsed().as_nanos());
            }
        }
    }
    let face = t.data.faces().len();
    let tile = size_of::<farcraft::terrain::Tile>();
    let cmd = size_of::<Command>();
    let sizes = [
        (cmd, tile + 256),
        (tile, 5832),
        (5832 + tile, 1296),
        (1296, 3072),
        (5832, face * 7),
        (1296 + face * 7, face * 4),
        (face * 11, face * 32),
        (cmd, 324),
        (324, 2048),
        (cmd, t.data.vertices_ref().len() * 8),
        (cmd, 2048),
        (cmd, 2048),
    ];
    for ((s, v), (input, output)) in PIPELINE
        .into_iter()
        .chain([Stage::FarDirect])
        .zip(&mut samples)
        .zip(sizes)
    {
        v.sort_unstable();
        writeln!(
            f,
            "{s:?},{input},{output},{},{},{}",
            v[64],
            v[121],
            t.data.reserved()
        )
        .unwrap();
    }
}
struct Group(Vec<Task>);
impl Job for Group {
    fn execute(&mut self) -> Result<(), farcraft_me::Error> {
        for t in &mut self.0 {
            t.execute()?;
        }
        Ok(())
    }
}
fn grouped(cmds: &[Command], expected: &[(Command, usize, u64)], width: usize, delay: u64) -> u128 {
    let mut q = Queue::<_, _, 1>::new(Threads::new(1, Duration::from_micros(delay)));
    let mut group = Group((0..width).map(|_| task()).collect());
    let mut count = 0;
    let start = Instant::now();
    for bundle in cmds.chunks_exact(width) {
        for (t, c) in group.0.iter_mut().zip(bundle) {
            t.cmd = *c;
        }
        q.submit(group, u64::MAX).ok().unwrap();
        q.poll(0);
        loop {
            if let Some(r) = q.poll(0) {
                r.status.unwrap();
                group = r.buffer;
                for t in &group.0 {
                    let (size, digest) = consume(t);
                    assert_eq!((t.cmd, size, digest), expected[count]);
                    count += 1;
                }
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(10));
            thread::sleep(Duration::from_micros(10));
        }
    }
    let wall = start.elapsed().as_micros();
    assert_eq!(count, expected.len());
    assert!(q.stop());
    wall
}
fn main() {
    stages();
    let mut f = csv(
        "route",
        "trial,side,far,backend,phase,near,patches,bytes,wall_us,main_us,p95_us",
    );
    for trial in 1..=3 {
        for side in [9, 13, 17] {
            for far in [256, 512, 1024] {
                let batches = route(side, far);
                let reference = simulate(
                    Cpu::default(),
                    &batches,
                    &format!("{trial},{side},{far},cpu"),
                    &mut f,
                );
                let actual = simulate(
                    Threads::new(1, Duration::ZERO),
                    &batches,
                    &format!("{trial},{side},{far},async"),
                    &mut f,
                );
                assert_eq!(actual, reference);
                println!("side={side} far={far} matched={} jobs", actual.len());
            }
        }
    }
    // Same 96 jobs for all latency settings. Delay is per dispatch, not per byte.
    let mut b = route(13, 512);
    b.truncate(1);
    b[0].jobs.truncate(48);
    b[0].jobs
        .extend_from_slice(&route(13, 512)[0].jobs[169..217]);
    let mut f = csv(
        "delay",
        "delay_us,phase,near,patches,bytes,wall_us,main_us,p95_us",
    );
    let expected = simulate(Cpu::default(), &b, "cpu", &mut f);
    for delay in [0, 100, 250, 500, 1000] {
        assert_eq!(
            simulate(
                Threads::new(1, Duration::from_micros(delay)),
                &b,
                &delay.to_string(),
                &mut f
            ),
            expected
        );
    }

    let mut file = csv("batch", "trial,width,delay_us,wall_us");
    for trial in 1..=3 {
        for d in [0, 100, 250, 500, 1000] {
            for width in if trial == 2 { [4, 1] } else { [1, 4] } {
                let us = grouped(&b[0].jobs, &expected, width, d);
                writeln!(file, "{trial},{width},{d},{us}").unwrap();
            }
        }
    }
}
