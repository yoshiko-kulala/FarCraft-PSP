//! Time only mesh construction, excluding column survey and publication.
use farcraft::{
    edit::Edits,
    stream::{Path, Stream},
    terrain::Terrain,
};
use std::time::{Duration, Instant};
fn build(terrain: Terrain, path: Path) -> (Stream, Duration) {
    let mut stream = Stream::new(terrain, 6, 8 << 20);
    stream.path = path;
    stream.focus([0, 0], [0., -1.], [0.; 2]);
    let edits = Edits::default();
    let mut elapsed = Duration::ZERO;
    while stream.pending() != 0 {
        assert!(stream.surveying());
        stream.prepare(&edits, None);
        let start = Instant::now();
        while !stream.ready() {
            stream.prepare(&edits, None);
            assert_eq!(stream.stats.rejected, 0);
        }
        elapsed += start.elapsed();
        assert!(stream.publish(&edits).is_some());
    }
    assert_eq!(stream.stats.generated, 169);
    (stream, elapsed)
}
fn main() {
    for terrain in [Terrain::classic(7), Terrain::islands(73)] {
        let mut base = Vec::new();
        let mut trial = Vec::new();
        for n in 0..10 {
            let (a, b) = if n % 2 == 0 {
                (Path::Masked, Path::Buried)
            } else {
                (Path::Buried, Path::Masked)
            };
            let (left, t1) = build(terrain, a);
            let (right, t2) = build(terrain, b);
            for (l, r) in left.slots.iter().zip(&right.slots) {
                assert_eq!(l.key, r.key);
                assert!(l.mesh.vertices == r.mesh.vertices);
                assert_eq!(l.rim, r.rim);
            }
            if n >= 2 {
                let (x, y) = if a == Path::Masked {
                    (t1, t2)
                } else {
                    (t2, t1)
                };
                base.push(x.as_nanos() / 169);
                trial.push(y.as_nanos() / 169);
            }
        }
        for values in [&mut base, &mut trial] {
            values.sort_unstable();
        }
        println!("{terrain:?} ns/chunk for 169 chunks, 8 paired runs after 2 warmups");
        println!("masks {base:?} buried {trial:?}");
    }
}
