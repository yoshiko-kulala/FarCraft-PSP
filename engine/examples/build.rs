use farcraft::{input::Input, play::Game, stream::Stream, terrain::Terrain};
use std::time::Instant;
fn main() {
    let mut reference = None;
    for (cache, partial) in [(false, false), (true, false), (true, true)] {
        let mut times = Vec::new();
        for _ in 0..9 {
            let t = Terrain::classic(7);
            let mut g = Game::new(t);
            g.player.pitch = -0.72;
            let mut s = Stream::new(t, 6, 8 << 20);
            s.focus([0, 0], [0., -1.], [0.; 2]);
            while s.pending() != 0 {
                s.step();
            }
            for i in 0..120 {
                g.tick(Input::build(i));
                if g.pending.is_empty() {
                    continue;
                }
                let start = Instant::now();
                for (k, mask) in g.pending.drain(..) {
                    if partial {
                        s.dirty_sections(k, mask);
                    } else {
                        s.dirty(k);
                    }
                }
                s.focus([0, 0], [0., -1.], [0.; 2]);
                while s.pending() != 0 {
                    s.step_cached(&g.edits, cache.then_some((g.origin, &g.tile)));
                }
                times.push(start.elapsed().as_nanos());
                assert_eq!(s.stats.rejected, 0);
            }
            let mesh = &s.slots[0].mesh.vertices;
            assert_eq!(reference.get_or_insert_with(|| mesh.clone()), mesh);
            assert_eq!(s.stats.generated, 169 + g.edit_count);
        }
        times.sort();
        println!(
            "cache={cache} partial={partial} n={} median_ns={} p95_ns={}",
            times.len(),
            times[times.len() / 2],
            times[times.len() * 95 / 100]
        );
    }
}
