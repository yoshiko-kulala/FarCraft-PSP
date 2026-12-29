//! Measure the same world repeatedly without timing its construction.
use farcraft::{
    benchmark,
    edit::{order, Edits},
    input::{Input, R},
    landmarks::Landmarks,
    play::Game,
    save,
    simulation::Mode,
    stream::Stream,
    terrain::Terrain,
};
use std::{hint::black_box, time::Instant};

fn play(path: String, result: Option<String>) {
    let mut g = Game::new(Terrain::islands(7));
    g.edits = benchmark::archive();
    g.building = true;
    g.player.switch(Mode::Fly);
    g.player.pos = [8.5, 80., 8.5];
    g.player.yaw = 0.;
    g.player.pitch = -0.48;
    assert!(g.modify([8, 79, 4], 3));
    if let Some(output) = result {
        let original = std::fs::read(path).unwrap();
        assert!(original == save::encode(&g, 1), "changed first record");
        let actual = std::fs::read(output).unwrap();
        let final_state = save::decode(&actual).unwrap();
        assert!((30..=300).contains(&final_state.ticks));
        // Only one local edit, without any moving devices nearby.
        for tick in 0..final_state.ticks {
            g.tick(Input {
                keys: if tick == 20 { R } else { 0 },
                ..Default::default()
            });
        }
        assert_eq!(g.edit_count, 1);
        assert_eq!(g.edits.0.len(), 65_026);
        assert_eq!(g.block([8, 79, 5]), 10);
        assert_eq!(final_state.edits.0.len(), g.edits.0.len());
        assert!(save::encode(&g, 2) == actual, "large save differs");
        println!(
            "{} ticks, {} edits, {} bytes exact",
            g.ticks,
            g.edits.0.len(),
            actual.len()
        );
    } else {
        std::fs::write(path, save::encode(&g, 1)).unwrap();
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    if let Some(path) = args.next() {
        return play(path, args.next());
    }
    let mut stream = Stream::new(Terrain::classic(7), 6, 8 << 20);
    stream.focus([0, 0], [0., -1.], [0.; 2]);
    let archive = benchmark::archive();
    assert_eq!(archive.0.len(), 65_024);
    assert!(archive
        .0
        .windows(2)
        .all(|p| order(p[0].cell) < order(p[1].cell)));
    let mut blank = Landmarks::default();
    blank.update(&stream, &Edits::default(), true);
    for n in [0, 8, 512, 4096, 65_024] {
        let mut edits = archive.clone();
        let offset = (65_024 - n) / 2;
        edits.0 = edits.0[offset..offset + n].to_vec();
        let mut marks = [Landmarks::default(), Landmarks::default()];
        let mut times = [[0; 9]; 2];
        for i in 0..10 {
            for j in 0..2 {
                let k = j ^ (i & 1);
                let m = &mut marks[k];
                let start = Instant::now();
                for _ in 0..128 {
                    if k == 0 {
                        m.update(&stream, black_box(&edits), true);
                    } else {
                        m.indexed(&stream, black_box(&edits), true);
                    }
                    black_box(&m.vertices);
                }
                if i != 0 {
                    times[k][i - 1] = start.elapsed().as_nanos() / 128;
                }
            }
            assert_eq!(marks[0].vertices, marks[1].vertices);
            assert_eq!(marks[0].capped, marks[1].capped);
        }
        let visible = (marks[0].vertices.len() - blank.vertices.len()) / 12;
        if n == 65_024 {
            assert_eq!(visible, 64);
        }
        for row in &mut times {
            row.sort_unstable();
        }
        println!(
            "entries={n} visible={visible} median_ns={} indexed_ns={}",
            times[0][4], times[1][4]
        );
    }
}
