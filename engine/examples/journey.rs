//! Simulate sustained exploration without requiring graphics, device I/O or a wall clock.
use farcraft::{input::Input, lod::Horizon, play::Game, save, stream::Stream, terrain::Terrain};
use std::time::Instant;
fn main() {
    for seed in [7, 73, 971] {
        let mut g = Game::new(if std::env::args().any(|a| a == "--islands") {
            Terrain::islands(seed)
        } else {
            Terrain::classic(seed)
        });
        g.player.pitch = -0.72;
        for i in 0..120 {
            g.tick(Input::build(i));
        }
        g.building = false;
        g.hit = None;
        let ground = save::encode(&g, 1);
        let mut s = Stream::new(g.terrain, 6, 8 << 20);
        let mut h = Horizon::new(512);
        s.focus(g.player.base, [0., -1.], [0.; 2]);
        while s.pending() > 0 {
            s.step_with(&g.edits);
        }
        let original = s.slots[0].mesh.vertices.clone();
        g.route("high");
        let mut peak = 0;
        let mut times = Vec::new();
        for i in 0..18_000 {
            let start = Instant::now();
            g.advance(33334, |_| Input::default());
            s.focus(g.player.base, [0., -1.], [0., -1.]);
            for _ in 0..6 {
                if s.pending() == 0 {
                    break;
                }
                s.step_cached(&g.edits, Some((g.origin, &g.tile)));
            }
            h.sync(&s, |_| {});
            times.push(start.elapsed().as_micros());
            peak = peak.max(h.fallback);
            assert!(s.has(g.player.base));
            assert_eq!(s.stats.rejected, 0);
            assert_eq!(g.player.xyz()[1], 200);
            assert_eq!(
                h.fallback + s.slots.iter().filter(|m| m.key.is_some()).count(),
                169
            );
            if i % 300 == 0 {
                for p in &h.patches {
                    let [a, b] = p.key.unwrap();
                    for bit in 0..16 {
                        assert_eq!(
                            p.mask & (1 << bit) != 0,
                            s.has([4 * a + bit % 4, 4 * b + bit / 4])
                        );
                    }
                }
                let v = save::encode(&g, 2);
                let mut restored = Game::new(Terrain::classic(0));
                save::decode(&v).unwrap().restore(&mut restored);
                assert_eq!(v, save::encode(&restored, 2));
            }
        }
        let z = g.player.xyz()[2];
        assert_eq!(z, -17992);
        save::decode(&ground).unwrap().restore(&mut g);
        s.focus(g.player.base, [0., -1.], [0.; 2]);
        while s.pending() > 0 {
            s.step_with(&g.edits);
        }
        assert_eq!(s.slots[0].mesh.vertices, original);
        times.sort();
        println!("seed={seed} frames={} generated={} peak_b={} fallback={peak} p99_us={} max_us={} z={z}",times.len(),s.stats.generated,s.stats.peak,times[times.len()*99/100],times.last().unwrap());
    }
}
