//! Real PC threads. The only way to reuse a buffer here is to receive it back by value.
//! Distinct from both the noncoherent model and any real ME.
use farcraft_hw::*;
use std::{sync::mpsc::sync_channel, thread};
#[test]
fn stop_after_last_use() {
    let mut pool: Vec<_> = (0..SLOTS).map(|_| Box::new(Wire::empty())).collect();
    let mut total = 0;
    for epoch in 1..=64 {
        let (tx, rx) = sync_channel::<(Token, Box<Wire>)>(SLOTS);
        let (reply, collect) = sync_channel(SLOTS);
        let worker = thread::spawn(move || {
            for (t, mut p) in rx {
                if t.id % 5 == 0 {
                    thread::yield_now()
                }
                p.execute().unwrap();
                reply.send((t, p)).unwrap();
            }
            epoch
        });
        for group in 0..64 {
            let mut expect = Vec::new();
            for (i, mut p) in pool.drain(..).enumerate() {
                let id = group * 4 + i as u32 + 1;
                let t = Token {
                    epoch,
                    id,
                    world: epoch,
                    edit: group,
                };
                p.prepare(t, Task::Array([id; 64])).unwrap();
                expect.push((t, p.fingerprint()));
                tx.send((t, p)).unwrap();
            }
            for (want, h) in expect {
                let (t, p) = collect.recv().unwrap();
                assert_eq!(want, t);
                let out = p.read(want, h).unwrap();
                assert_eq!(out.len(), 256);
                assert!(out
                    .chunks_exact(4)
                    .all(|b| b == (3 * t.id + 1).to_le_bytes()));
                pool.push(p);
                total += 1;
            }
        }
        drop(tx);
        assert!(collect.recv().is_err());
        assert_eq!(worker.join().unwrap(), epoch);
        assert_eq!(pool.len(), SLOTS);
    }
    assert_eq!(total, 16384)
}
