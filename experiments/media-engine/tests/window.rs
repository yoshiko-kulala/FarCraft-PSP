#![cfg(feature = "game")]
use farcraft::{edit::Edits, lod::Horizon, stream::Stream, terrain::Terrain};
use farcraft_me::{game::*, host::Fifo, Backend, Job, Reply, Ticket};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
fn timer() -> Timer {
    static NOW: AtomicU64 = AtomicU64::new(0);
    Timer {
        now: || NOW.fetch_add(1, Ordering::Relaxed),
        idle: || {},
    }
}
#[derive(Default)]
struct Serial(VecDeque<Reply<Box<Packet>>>);
impl Backend<Box<Packet>> for Serial {
    fn start(&mut self, ticket: Ticket, mut buffer: Box<Packet>) -> Result<(), Box<Packet>> {
        if self.0.len() == 8 {
            return Err(buffer);
        }
        let status = buffer.execute();
        self.0.push_back(Reply {
            ticket,
            buffer,
            status,
        });
        Ok(())
    }
    fn poll(&mut self) -> Option<Reply<Box<Packet>>> {
        self.0.pop_front()
    }
    fn stop(&mut self) -> bool {
        self.0.is_empty()
    }
}
fn focus(s: &mut Stream, k: [i32; 2]) {
    s.focus(k, [1., 0.], [1., 0.]);
}
#[test]
fn all_depths_turn_edit_and_return() {
    for n in [1, 2, 3, 4, 8] {
        let terrain = Terrain::islands(7);
        let mut p = Pipeline::new(Some(Serial::default()), Mode::Full, 4, timer());
        p.parallel(n, false);
        let mut s = Stream::new(terrain, 2, 8 << 20);
        let mut h = Horizon::new(256);
        let mut e = Edits::default();
        let v = View {
            speed: 60.,
            height: 180.,
            forward: [1., 0.],
            motion: [1., 0.],
        };
        focus(&mut s, [0, 0]);
        while s.pending() > 0 {
            p.near(&mut s, &e, v, true).unwrap();
        }
        p.horizon(&s, &mut h, |_| {});
        h.sync(&s, |_| {});
        let wait = p.stats.wait_us;
        let mut peak = 0;
        for (i, k) in [
            [3, 0],
            [4, 0],
            [4, 0],
            [5, 0],
            [4, 0],
            [3, 0],
            [0, 0],
            [-1, 0],
            [-40, 40],
            [0, 0],
        ]
        .into_iter()
        .chain(std::iter::repeat_n([0, 0], 90))
        .enumerate()
        {
            if i == 1 || i == 12 {
                let cell = if i == 1 { [48, 78, 3] } else { [16, 79, -16] };
                e.set(terrain, cell, 15);
                farcraft::edit::affected(cell, |k| s.dirty(k));
            }
            focus(&mut s, k);
            p.frame(&mut s, &mut h, &e, v, |_| {}, |_| {});
            p.ahead(&s, &h, &e, v);
            p.presented();
            peak = peak.max(p.pending());
            assert!(p.pending() <= 8);
            assert!(s.has(k));
        }
        assert!(peak >= n);
        assert_eq!(p.stats.wait_us, wait);
        assert_eq!(p.meter.rejected, 0);
        assert_eq!(s.pending(), 0);
        let mut cpu = Stream::new(terrain, 2, 8 << 20);
        focus(&mut cpu, [0, 0]);
        while cpu.pending() > 0 {
            cpu.step_with(&e);
        }
        for (a, b) in s.slots.iter().zip(&cpu.slots) {
            assert_eq!(a.key, b.key);
            assert_eq!(a.rim, b.rim);
            assert_eq!(a.mesh.vertices, b.mesh.vertices);
        }
        let mut reference = Horizon::new(256);
        reference.sync(&cpu, |_| {});
        assert_eq!(reference.geometry, h.geometry);
        assert_eq!(reference.skirts, h.skirts);
        assert!(p.stop());
        assert_eq!(p.stats.sent, p.stats.done);
    }
}
#[test]
fn local_revision_matches_neighbors_only() {
    let mut s = Stream::new(Terrain::islands(7), 3, 8 << 20);
    let old = s.stamp([0, 0]);
    s.dirty([7, 8]);
    assert_eq!(s.stamp([0, 0]), old);
    farcraft::edit::affected([16, 40, 0], |k| s.dirty(k));
    assert_ne!(s.stamp([0, 0]), old);
    assert_ne!(s.stamp([1, -1]), old);
    assert_eq!(s.stamp([-1, -1]), old);
}
#[test]
fn real_fifo_fills_drains_and_stops() {
    let mut fifo = Fifo::new(Duration::from_micros(100));
    fn task(i: u32) -> Box<Packet> {
        Box::new(Packet {
            terrain: Terrain::islands(7),
            key: [i as i32, 1],
            revision: 0,
            data: Payload::Columns(Box::default()),
        })
    }
    for id in 0..9 {
        assert_eq!(
            fifo.start(Ticket { id, generation: 1 }, task(id)).is_ok(),
            id != 8
        );
    }
    assert!(!fifo.stop());
    let start = Instant::now();
    for i in 0..8 {
        loop {
            if let Some(r) = fifo.poll() {
                assert_eq!(r.ticket.id, i);
                assert!(r.status.is_ok());
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(3));
            std::thread::yield_now();
        }
    }
    assert!(fifo.stop());
}

#[test]
fn timeout_keeps_all_unacknowledged_storage_quarantined() {
    // Deliberately retain each packet. Never acknowledge a write or a stop.
    struct Stalled(Vec<Box<Packet>>);
    impl Backend<Box<Packet>> for Stalled {
        fn start(&mut self, _: Ticket, b: Box<Packet>) -> Result<(), Box<Packet>> {
            assert!(self.0.iter().all(|other| !std::ptr::eq(&**other, &*b)));
            self.0.push(b);
            Ok(())
        }
        fn poll(&mut self) -> Option<Reply<Box<Packet>>> {
            None
        }
        fn stop(&mut self) -> bool {
            panic!("stop before drain")
        }
    }
    static TIME: AtomicU64 = AtomicU64::new(0);
    let mut p = Pipeline::new(
        Some(Stalled(Vec::new())),
        Mode::Full,
        4,
        Timer {
            now: || TIME.load(Ordering::Relaxed),
            idle: || {},
        },
    );
    p.parallel(2, false);
    let mut s = Stream::new(Terrain::islands(7), 2, 8 << 20);
    let mut h = Horizon::new(256);
    focus(&mut s, [0, 0]);
    let e = Edits::default();
    let v = View::default();
    p.frame(&mut s, &mut h, &e, v, |_| {}, |_| {});
    p.ahead(&s, &h, &e, v);
    let reserved = p.stats.sent;
    assert!(reserved > 0);
    TIME.store(2_000_001, Ordering::Relaxed);
    for _ in 0..30 {
        p.frame(&mut s, &mut h, &e, v, |_| {}, |_| {});
        p.ahead(&s, &h, &e, v);
    }
    assert_eq!(s.pending(), 0);
    assert!(p.blocked && p.stats.fallback > 0);
    assert_eq!(p.stats.sent, reserved);
    assert_eq!(p.stats.done, 0);
    assert!(!p.stop());
    assert_eq!(p.pending(), reserved as usize);
}

#[test]
fn delayed_dirty_mesh_cannot_overwrite_new_edit_or_publish_twice() {
    use std::{cell::Cell, rc::Rc};
    struct Held(Serial, Rc<Cell<bool>>);
    impl Backend<Box<Packet>> for Held {
        fn start(&mut self, t: Ticket, p: Box<Packet>) -> Result<(), Box<Packet>> {
            self.0.start(t, p)
        }
        fn poll(&mut self) -> Option<Reply<Box<Packet>>> {
            if self.1.get() {
                self.0 .0.pop_back()
            } else {
                None
            }
        }
        fn stop(&mut self) -> bool {
            self.0.stop()
        }
    }
    let t = Terrain::islands(7);
    let mut s = Stream::new(t, 2, 8 << 20);
    let mut h = Horizon::new(256);
    let mut e = Edits::default();
    let v = View::default();
    let release = Rc::new(Cell::new(false));
    let mut p = Pipeline::new(
        Some(Held(Serial::default(), release.clone())),
        Mode::Full,
        4,
        timer(),
    );
    p.parallel(2, false);
    focus(&mut s, [0, 0]);
    while s.pending() > 0 {
        s.step_with(&e);
    }
    h.sync(&s, |_| {});
    let before = s.stats.generated;
    // The first job will be obsolete. The second will lose an urgent SC race.
    for x in [0, 1] {
        s.dirty([x, 0]);
    }
    focus(&mut s, [0, 0]);
    p.ahead(&s, &h, &e, v);
    assert_eq!(p.pending(), 2);
    e.set(t, [7, 81, 7], 15);
    s.dirty([0, 0]);
    for _ in 0..2 {
        p.frame(&mut s, &mut h, &e, v, |_| {}, |_| {});
    }
    assert_eq!(s.pending(), 0);
    assert_eq!(p.stats.cpu, 2);
    assert_eq!(p.stats.stale, 1);
    release.set(true);
    p.frame(&mut s, &mut h, &e, v, |_| {}, |_| {});
    assert_eq!(p.stats.done, 2);
    assert_eq!(p.stats.cancelled, 2);
    assert_eq!(p.stats.chunks, 0);
    assert_eq!(s.stats.generated, before + 2);
    let mut cpu = Stream::new(t, 2, 8 << 20);
    focus(&mut cpu, [0, 0]);
    while cpu.pending() > 0 {
        cpu.step_with(&e);
    }
    for (left, right) in s.slots.iter().zip(cpu.slots.iter()) {
        assert!(left.mesh.vertices == right.mesh.vertices);
    }
    assert!(p.stop());
}

#[test]
fn every_policy_drains_and_matches_with_a_lamp_on_the_seam() {
    for policy in 0..=5 {
        let t = Terrain::islands(73);
        let mut p = Pipeline::new(Some(Serial::default()), Mode::Full, 4, timer());
        p.parallel(2, false);
        p.budget = Budget {
            policy,
            limit: 250,
            offload: true,
            prior_ge: 14300,
            prior_sc: 3900,
            elapsed: 500,
        };
        let mut s = Stream::new(t, 2, 8 << 20);
        let mut h = Horizon::new(512);
        let mut g = farcraft::play::Game::new(t);
        let v = View {
            height: 180.,
            speed: 60.,
            forward: [1., 0.],
            motion: [1., 0.],
        };
        focus(&mut s, [0, 0]);
        while s.pending() > 0 {
            s.step_with(&g.edits);
        }
        h.sync(&s, |_| {});
        let mut lit = 0;
        for i in 0..160 {
            if i == 2 {
                assert!(g.modify([80, 65, 3], 15));
                for (k, mask) in g.pending.drain(..) {
                    s.dirty_sections(k, mask);
                }
            }
            focus(&mut s, [4, 0]);
            p.meter = Default::default();
            p.frame(&mut s, &mut h, &g.edits, v, |_| {}, |_| {});
            p.ahead(&s, &h, &g.edits, v);
            assert!(p.pending() <= 8);
            assert!(s.has([4, 0]));
            lit += p.meter.shaded;
        }
        assert!(lit > 0);
        assert_eq!(s.pending(), 0);
        assert_eq!(h.deferred, 0);
        assert!(p.stop());
        assert_eq!(p.stats.wait_us, 0);
        let mut reference = Stream::new(t, 2, 8 << 20);
        focus(&mut reference, [4, 0]);
        while reference.pending() > 0 {
            reference.step_with(&g.edits);
        }
        for (a, b) in reference.slots.iter().zip(&s.slots) {
            assert!(
                a.mesh.vertices == b.mesh.vertices,
                "policy {policy} {:?}",
                a.key
            );
            assert_eq!(a.rim, b.rim);
        }
        let mut far = Horizon::new(512);
        far.sync(&reference, |_| {});
        assert_eq!(h.geometry, far.geometry);
        assert_eq!(h.skirts, far.skirts);
    }
}
