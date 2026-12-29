//! Vary queue pressure, lease order, cancellation, fallback, edits and world boundaries.
use farcraft_hw::{model::*, *};
fn random(s: &mut u64) -> u32 {
    *s ^= *s << 13;
    *s ^= *s >> 7;
    *s ^= *s << 17;
    (*s >> 16) as u32
}
fn main() {
    let cycles: u64 = std::env::args()
        .nth(1)
        .map_or(25000, |s| s.parse().unwrap());
    println!("seed,cycles,submitted,retired,cancelled,fallback,published,dropped,fenced,faults");
    for seed in [
        7,
        73,
        813,
        99211,
        0x12349876,
        0xfeedce11,
        0x45786533,
        0xfedcba99u64,
    ] {
        let mut s = seed;
        let mut m = HostMockBackend::create(SLOTS).unwrap();
        let mut last = None;
        for _ in 0..cycles {
            assert!(m.safe_to_release());
            m.initialize().unwrap();
            for batch in 0..4 {
                let mut pending = Vec::with_capacity(4);
                for _ in 0..4 {
                    let v = random(&mut s);
                    let one = v % 2 == 0;
                    let t = m
                        .submit(if one {
                            Task::Integer(v)
                        } else {
                            Task::Array([v; 64])
                        })
                        .unwrap();
                    if let Some(old) = last {
                        assert!(m.step(old).is_err())
                    }
                    let cancelled = match random(&mut s) % 10 {
                        0 => {
                            m.cpu_won(t).unwrap();
                            true
                        }
                        1 | 2 => {
                            m.cancel(t).unwrap();
                            true
                        }
                        _ => false,
                    };
                    pending.push((t, v, one, cancelled));
                }
                assert_eq!(m.submit(Task::Integer(0)), Err(Error::Full));
                let changed = match random(&mut s) % 10 {
                    0 => {
                        m.change_world().unwrap();
                        true
                    }
                    1 => {
                        m.change_edit().unwrap();
                        true
                    }
                    _ => false,
                };
                if batch == 3 {
                    assert_eq!(m.shutdown(), Err(Error::Pending))
                }
                let mut leases = Vec::with_capacity(4);
                while !pending.is_empty() {
                    let (t, v, one, cancelled) =
                        pending.swap_remove(random(&mut s) as usize % pending.len());
                    assert_eq!(m.poll(t), Err(Error::Pending));
                    m.step(t).unwrap();
                    assert_eq!(m.poll(t).unwrap(), !changed && !cancelled);
                    assert!(m.poll(t).is_err());
                    if !changed && !cancelled {
                        let b = m.vertices(t).unwrap();
                        assert_eq!(b.len(), if one { 4 } else { 256 });
                        assert!(b
                            .chunks_exact(4)
                            .all(|c| c == v.wrapping_mul(3).wrapping_add(1).to_le_bytes()));
                        leases.push(t)
                    }
                    last = Some(t);
                }
                assert_eq!(m.pending(), leases.len());
                for t in leases.iter().rev() {
                    m.fence(*t).unwrap();
                    assert!(m.fence(*t).is_err())
                }
            }
            m.drain().unwrap();
            assert!(m.acknowledge(m.epoch() - 1, true, true).is_err());
            assert_eq!(m.shutdown(), Err(Error::Pending));
            m.acknowledge(m.epoch(), true, true).unwrap();
            m.shutdown().unwrap();
            let a = m.statistics();
            assert!(m.safe_to_release() && m.pending() == 0 && a.faults == 0);
            assert_eq!(a.submitted, a.retired);
            assert_eq!(a.retired, a.published + a.dropped);
            assert_eq!(a.published, a.fenced);
        }
        let a = m.statistics();
        assert_eq!(a.submitted, cycles * 16);
        println!(
            "{seed},{cycles},{},{},{},{},{},{},{},{}",
            a.submitted,
            a.retired,
            a.cancelled,
            a.fallback,
            a.published,
            a.dropped,
            a.fenced,
            a.faults
        )
    }
}
