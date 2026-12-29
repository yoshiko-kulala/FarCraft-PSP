//! PC only. Compare immutable snapshots on one FIFO worker with local calls.
//! No Game mutation or worker-side commit. Not linked into the PSP application.
use farcraft::{
    chunk::{Packed, Section},
    fluid, light,
    play::Game,
    pulse,
    render::Mesh,
    terrain::{Terrain, Tile},
};
use farcraft_me::{host::Fifo, Backend, Error, Job, Ticket};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

struct Snapshot {
    game: Game,
    sections: Vec<Section>,
}
struct Query {
    src: Arc<Snapshot>,
    kind: &'static str,
    index: usize,
    answer: Vec<i32>,
}
impl Job for Query {
    fn execute(&mut self) -> Result<(), Error> {
        let g = &self.src.game;
        let t = g.terrain;
        let s = &self.src.sections[self.index];
        let a = &mut self.answer;
        let origin = self.index as i32 * 16;
        match self.kind {
            "lamps" => {
                let mut f = light::Field::default();
                for z in 0..16 {
                    for x in 0..16 {
                        a.push(
                            f.amount(t, &g.edits, [x, 78 + self.index as i32 % 4, z], 32000) as i32,
                        )
                    }
                }
            }
            "mesh_ao" => {
                let mut m = Mesh::default();
                assert!(m.append(s, 16, 4096));
                a.extend(m.vertices.iter().map(|v| v.color as i32));
            }
            "caves" | "trees" => {
                for z in 0..18 {
                    for x in 0..18 {
                        let c = t.column(origin + x, z);
                        let data = if self.kind == "caves" {
                            [c.cave[0], c.cave[1], c.vault[0], c.vault[1]]
                        } else {
                            [c.trunk, c.crown, c.reach, c.leaves]
                        };
                        a.push(i32::from_le_bytes(data));
                    }
                }
            }
            "codec" => {
                let dense = s.dense();
                let p = Packed::new(&dense);
                a.push(p.bytes() as i32);
                for (i, &x) in dense.iter().enumerate() {
                    let y = p.get(i);
                    assert_eq!(x, y);
                    a.push(y as i32);
                }
            }
            "paths" => {
                // Bounded surface distance field, one-block steps in a 16x16 window.
                let height: [i32; 256] = core::array::from_fn(|i| {
                    t.ground(origin + (i % 16) as i32, (i / 16) as i32)
                        .surface()
                });
                let mut queue = [0usize; 256];
                let mut end = 1;
                let mut at = 0;
                a.resize(256, -1);
                a[0] = 0;
                while at < end {
                    let i = queue[at];
                    at += 1;
                    for j in [i.wrapping_sub(1), i + 1, i.wrapping_sub(16), i + 16] {
                        if j < 256
                            && a[j] < 0
                            && (i % 16).abs_diff(j % 16) <= 1
                            && (height[j] - height[i]).abs() <= 1
                        {
                            queue[end] = j;
                            end += 1;
                            a[j] = a[i] + 1;
                        }
                    }
                }
            }
            "fluid" | "pulse" => {
                for z in 0..16 {
                    for x in 0..16 {
                        if self.kind == "fluid" {
                            a.extend(g.current([x, 80, z]).unwrap_or([-1; 3]))
                        } else {
                            a.push(g.power([x, 82, z]) as i32);
                        }
                    }
                }
            }
            _ => return Err(Error::Invalid),
        }
        Ok(())
    }
}
fn main() {
    let t = Terrain::islands(7);
    let mut g = Game::new(t);
    assert!(g.modify([5, 79, 6], light::PEARL));
    assert!(g.modify([3, 82, 4], pulse::LEVER));
    assert!(g.interact([3, 82, 4]));
    for x in 4..12 {
        assert!(g.modify([x, 82, 4], pulse::WIRE));
    }
    for _ in 0..5 {
        g.dynamics();
    }
    assert!(g.modify([5, 80, 9], fluid::STREAM));
    assert!(g.current([5, 80, 9]).is_some());
    assert!(g.power([4, 82, 4]) > 0);
    let mut sections = Vec::new();
    for i in 0..8 {
        let mut tile = Tile::default();
        tile.generate(t, i * 16, 0);
        let mut s = Section::default();
        tile.fill(&mut s, 16);
        sections.push(s);
    }
    let src = Arc::new(Snapshot { game: g, sections });
    let mut fifo = Fifo::<Query>::new(Duration::ZERO);
    println!("kind,repeat,n,serial_ns,fifo_ns,words");
    for kind in [
        "lamps", "mesh_ao", "caves", "trees", "codec", "paths", "fluid", "pulse",
    ] {
        for generation in 1..=5 {
            let make = |index| Query {
                src: src.clone(),
                kind,
                index,
                answer: Vec::new(),
            };
            let start = Instant::now();
            let expected: Vec<_> = (0..8)
                .map(|i| {
                    let mut q = make(i);
                    q.execute().unwrap();
                    q.answer
                })
                .collect();
            let serial = start.elapsed();
            let start = Instant::now();
            for id in 0..8 {
                assert!(fifo
                    .start(Ticket { id, generation }, make(id as usize))
                    .is_ok());
            }
            let mut received = Vec::new();
            while received.len() < 8 {
                if let Some(r) = fifo.poll() {
                    assert_eq!(
                        r.ticket,
                        Ticket {
                            id: received.len() as u32,
                            generation
                        }
                    );
                    assert!(r.status.is_ok());
                    received.push(r.buffer.answer);
                } else {
                    std::thread::yield_now();
                }
            }
            let elapsed = start.elapsed();
            assert_eq!(received, expected);
            println!(
                "{kind},{generation},8,{},{},{}",
                serial.as_nanos(),
                elapsed.as_nanos(),
                expected.iter().map(Vec::len).sum::<usize>()
            );
        }
    }
    assert!(fifo.stop());
    // Projected height samples hidden by a nearer crest. Not a visibility proof.
    for y in [40, 100, 200] {
        let mut hidden = 0;
        for i in 0..64 {
            let a = i as f32 * std::f32::consts::TAU / 64.;
            let mut slope = f32::NEG_INFINITY;
            for d in (4..=2048).step_by(4) {
                let r = d as f32;
                let h = t
                    .ground((r * a.cos()).round() as i32, (r * a.sin()).round() as i32)
                    .surface();
                let p = (h - y) as f32 / r;
                hidden += (p < slope) as usize;
                slope = slope.max(p);
            }
        }
        eprintln!("height={y} hidden={hidden} samples=32768");
    }
}
