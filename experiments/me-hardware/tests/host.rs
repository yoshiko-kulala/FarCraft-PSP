use farcraft_hw::{model::*, *};
fn start(n: usize) -> Controller {
    let mut m = HostMockBackend::create(n).unwrap();
    m.initialize().unwrap();
    m
}
fn stop(m: &mut Controller) {
    assert_eq!(m.shutdown(), Err(Error::Pending));
    assert_eq!(m.health(), State::Stopping);
    assert!(!m.safe_to_release());
    m.acknowledge(m.epoch(), true, true).unwrap();
    m.shutdown().unwrap();
    m.shutdown().unwrap();
    assert!(m.safe_to_release())
}
fn locked(m: &mut Controller) {
    assert_eq!(m.health(), State::Quarantined);
    assert!(!m.safe_to_release());
    assert!(m.initialize().is_err() && m.fallback().is_err());
    assert!(m.submit(Task::Integer(7)).is_err() && m.shutdown().is_err());
    assert!(m.acknowledge(m.epoch(), true, true).is_err())
}
#[test]
fn t00_disabled_and_cpu() {
    let mut d = HardwareMeBackend::disabled();
    assert_eq!(d.capabilities(), (Kind::DisabledHardware, 0));
    assert_eq!(d.initialize(), Err(Error::Unavailable));
    assert_eq!(d.health(), State::Disabled);
    let mut c = d.fallback().unwrap();
    let t = c.submit(Task::Integer(42)).unwrap();
    assert!(c.poll(t).unwrap());
    assert_eq!(c.vertices(t).unwrap(), 127u32.to_le_bytes());
    c.fence(t).unwrap();
    c.shutdown().unwrap();
    assert!(c.safe_to_release());
}
#[test]
fn t01_partial_and_lost_stop() {
    let mut m = start(1);
    stop(&mut m);
    assert_eq!(m.fail_start(false), Err(Error::Unavailable));
    assert!(m.fallback().is_ok());
    m.initialize().unwrap();
    stop(&mut m);
    assert!(m.fail_start(true).is_err());
    locked(&mut m);
    for (idle, restored) in [(false, true), (true, false), (false, false)] {
        let mut m = start(1);
        m.drain().unwrap();
        assert!(m.acknowledge(m.epoch(), idle, restored).is_err());
        locked(&mut m)
    }
    let mut m = start(1);
    m.drain().unwrap();
    assert_eq!(m.acknowledge(m.epoch() - 1, true, true), Err(Error::Stale));
    assert_eq!(m.timeout(), Err(Error::Timeout));
    locked(&mut m)
}
#[test]
fn t02_t03_math_and_reuse() {
    let mut m = start(1);
    for i in 0..128u32 {
        let a = core::array::from_fn(|j| i.rotate_left(j as u32));
        let t = m.submit(Task::Array(a)).unwrap();
        m.step(t).unwrap();
        assert!(m.poll(t).unwrap());
        let expect: Vec<_> = a
            .iter()
            .flat_map(|v| v.wrapping_mul(3).wrapping_add(1).to_le_bytes())
            .collect();
        assert_eq!(m.vertices(t).unwrap(), expect);
        m.fence(t).unwrap()
    }
    stop(&mut m)
}
#[test]
fn t04_bounds() {
    let n = (STRIDE * SLOTS) as u32;
    for i in 0..4 {
        let r = region(64, n, i).unwrap();
        assert_eq!(r.start % 64, 0);
        assert_eq!(r.end - r.start, STRIDE as u32);
        if i > 0 {
            assert_eq!(region(64, n, i - 1).unwrap().end, r.start)
        }
    }
    for (base, size, slot) in [
        (1, n, 0),
        (0, n - 1, 3),
        (0, n, 4),
        (64, u32::MAX, 0),
        (u32::MAX - 63, 128, 0),
        (0, 0, 0),
    ] {
        assert!(region(base, size, slot).is_err())
    }
    assert!(HostMockBackend::create(5).is_err() && HostMockBackend::create(0).is_err());
    let mut m = start(1);
    for task in [
        Task::Far {
            key: [0, 0],
            step: 4,
            seed: 0,
        },
        Task::Near {
            seed: 0,
            key: [i32::MIN, i32::MAX],
            edited: false,
        },
    ] {
        assert!(m.submit(task).is_err());
        assert_eq!(m.pending(), 0)
    }
    stop(&mut m)
}
#[test]
fn t04_noncoherent() {
    use Fault::*;
    for f in [
        SkipScWriteback,
        SkipMeInvalidate,
        SkipMeWriteback,
        SkipScInvalidate,
        EarlyDone,
        DelayedWrite,
        Concurrent,
        FalseSharing,
        BadDescriptor,
        BadLength,
        BadGuard,
        WrongGeneration,
        CorruptData,
        NoBarrier,
        LostReply,
        GeWriteback,
    ] {
        let mut m = start(1);
        let old = m.submit(Task::Integer(3)).unwrap();
        m.step(old).unwrap();
        m.poll(old).unwrap();
        m.fence(old).unwrap();
        let t = m.inject(Task::Integer(9), f).unwrap();
        let r = m.step(t).and_then(|_| m.poll(t));
        if f == LostReply {
            assert_eq!(r, Err(Error::Pending));
            assert_eq!(m.shutdown(), Err(Error::Pending));
            assert_eq!(m.timeout(), Err(Error::Timeout))
        } else {
            assert!(r.is_err(), "{f:?}")
        }
        locked(&mut m);
        assert_eq!(m.statistics().published, 1);
        assert_eq!(m.pending(), 1);
        assert!(m.step(t).is_err() && m.vertices(t).is_err());
        println!("INJECT {f:?} {:?} pinned=1", r.unwrap_err());
    }
}
#[test]
fn t05_reverse_drain_ge() {
    let mut m = start(2);
    let a = m.submit(Task::Integer(7)).unwrap();
    let b = m.submit(Task::Integer(8)).unwrap();
    assert_eq!(m.submit(Task::Integer(0)), Err(Error::Full));
    assert_eq!(m.shutdown(), Err(Error::Pending));
    assert!(m.submit(Task::Integer(0)).is_err());
    assert_eq!(m.poll(a), Err(Error::Pending));
    assert_eq!(m.fence(b), Err(Error::Ownership));
    m.step(b).unwrap();
    assert!(m.poll(b).unwrap());
    assert!(m.cancel(b).is_err());
    m.cancel(a).unwrap();
    m.step(a).unwrap();
    assert!(!m.poll(a).unwrap());
    assert_eq!(m.shutdown(), Err(Error::Pending));
    assert!(!m.safe_to_release());
    assert!(m.fence(a).is_err());
    m.fence(b).unwrap();
    assert!(m.fence(b).is_err());
    stop(&mut m)
}
#[test]
fn t06_epoch_edit_world_and_race() {
    let mut m = start(1);
    let a = m.submit(Task::Integer(1)).unwrap();
    m.step(a).unwrap();
    m.change_world().unwrap();
    assert!(!m.poll(a).unwrap());
    stop(&mut m);
    m.initialize().unwrap();
    let b = m.submit(Task::Integer(2)).unwrap();
    assert_eq!(a.id, b.id);
    assert_ne!(a.epoch, b.epoch);
    assert!(m.poll(a).is_err());
    assert!(m.step(a).is_err());
    m.change_edit().unwrap();
    m.step(b).unwrap();
    assert!(!m.poll(b).unwrap());
    let c = m.submit(Task::Integer(3)).unwrap();
    let mut cpu = CpuBackend::create();
    cpu.initialize().unwrap();
    let w = cpu.submit(Task::Integer(3)).unwrap();
    assert!(cpu.poll(w).unwrap());
    m.cpu_won(c).unwrap();
    assert!(m.cpu_won(c).is_err());
    assert_eq!(m.submit(Task::Integer(4)), Err(Error::Full));
    m.step(c).unwrap();
    assert!(!m.poll(c).unwrap());
    assert_eq!(m.statistics().published, 0);
    assert_eq!(cpu.vertices(w).unwrap(), 10u32.to_le_bytes());
    cpu.fence(w).unwrap();
    cpu.shutdown().unwrap();
    stop(&mut m)
}

#[test]
fn fallback_tickets_are_not_interchangeable() {
    let mut c = CpuBackend::create();
    c.initialize().unwrap();
    let mut m = start(1);
    let a = c.submit(Task::Integer(5)).unwrap();
    let b = m.submit(Task::Integer(5)).unwrap();
    assert_eq!(a.id, b.id);
    assert_eq!(m.cancel(a), Err(Error::Stale));
    assert_eq!(c.poll(b), Err(Error::Stale));
    m.step(b).unwrap();
    m.poll(b).unwrap();
    c.poll(a).unwrap();
    assert_eq!(m.fence(a), Err(Error::Stale));
    assert_eq!(c.fence(b), Err(Error::Stale));
    c.fence(a).unwrap();
    m.fence(b).unwrap();
    c.shutdown().unwrap();
    stop(&mut m)
}
