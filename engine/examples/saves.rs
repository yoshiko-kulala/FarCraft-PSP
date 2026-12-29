use farcraft::{
    edit::MAX_EDITS,
    play::Game,
    save::{decode, encode},
    terrain::Terrain,
};
use std::time::Instant;
fn main() {
    let mut g = Game::new(Terrain::classic(7));
    for n in [0, 512, MAX_EDITS] {
        for x in g.edits.0.len()..n {
            assert!(g.edits.set(g.terrain, [x as i32, 94, 0], 10));
        }
        let (mut reads, mut writes) = (Vec::new(), Vec::new());
        for i in 1..=17 {
            let start = Instant::now();
            let bytes = encode(&g, i);
            writes.push(start.elapsed().as_nanos());
            let start = Instant::now();
            let s = decode(&bytes).unwrap();
            reads.push(start.elapsed().as_nanos());
            assert_eq!(s.edits, g.edits);
        }
        writes.sort();
        reads.sort();
        println!(
            "entries={n} bytes={} write_ns={} read_ns={}",
            encode(&g, 1).len(),
            writes[8],
            reads[8]
        );
    }
}
