use farcraft::{
    flight::ROUTES, input::Input, lod::Horizon, play::Game, stream::Stream, terrain::Terrain,
};
use std::time::Instant;
fn main() {
    for name in ROUTES {
        let t = Terrain::classic(7);
        let mut g = Game::new(t);
        g.route(name);
        let mut s = Stream::new(t, 6, 8 << 20);
        let mut h = Horizon::new(512);
        let mut times = Vec::new();
        let mut missed = 0;
        let mut peak = 0;
        for frame in 0..360 {
            let now = Instant::now();
            g.advance(33334, |_| Input::default());
            let p = g.player;
            let dir = p.direction();
            s.focus(
                p.base,
                [dir[0], dir[2]],
                [p.velocity[0] / 30., p.velocity[2] / 30.],
            );
            for _ in 0..if frame == 0 { 2000 } else { 6 } {
                if s.pending() == 0 {
                    break;
                }
                s.step();
            }
            h.sync(&s, |_| {});
            peak = peak.max(h.fallback);
            missed += (!s.has(p.base)) as i32;
            if frame > 0 {
                times.push(now.elapsed().as_micros());
            }
        }
        times.sort();
        println!("{name} final={:?} mode={:?} speed={:.1} pending={peak} missing={missed} rejected={} mesh={} p99_us={}",g.player.xyz(),g.player.mode,g.player.airspeed(),s.stats.rejected,s.stats.peak,times[355]);
    }
}
