#![cfg(feature = "game")]
use farcraft::{edit::Edits, lod::Horizon, stream::Stream, terrain::Terrain};
use farcraft_me::{game::*, Backend, Cpu, Error, Job, Reply, Ticket};
use std::sync::atomic::{AtomicU64, Ordering};
fn timer() -> Timer {
    static CLOCK: AtomicU64 = AtomicU64::new(0);
    Timer {
        now: || CLOCK.fetch_add(1, Ordering::Relaxed),
        idle: || {},
    }
}
fn world(r: i32) -> Stream {
    let mut s = Stream::new(Terrain::islands(7), r, 8 << 20);
    s.focus([-1, -1], [0., -1.], [0.; 2]);
    s
}
#[test]
fn exact_geometry_and_seams() {
    let mut e = Edits::default();
    let mut reference = world(4);
    for (cell, m) in [([0, 28, -1], 15), ([-1, 24, -16], 0), ([-15, 80, -15], 11)] {
        e.set(reference.terrain, cell, m);
    }
    while reference.pending() > 0 {
        reference.step_with(&e);
    }
    for mode in [Mode::Split, Mode::Full] {
        let mut p = Pipeline::new(Some(Cpu::default()), mode, 4, timer());
        let mut s = world(4);
        while s.pending() > 0 {
            p.near(&mut s, &e, View::default(), true).unwrap();
        }
        for (a, b) in reference.slots.iter().zip(&s.slots) {
            assert_eq!(a.key, b.key);
            assert_eq!(a.rim, b.rim);
            assert_eq!(a.mesh.vertices, b.mesh.vertices);
        }
        for far in [256, 512, 1024, 2048] {
            let mut a = Horizon::new(far);
            let mut b = Horizon::new(far);
            a.sync(&reference, |_| {});
            p.horizon(&s, &mut b, |_| {});
            b.sync(&s, |_| {});
            assert_eq!(a.geometry, b.geometry);
            assert_eq!(a.skirts, b.skirts);
            for (x, y) in a.patches.iter().zip(&b.patches) {
                assert_eq!((x.mask, x.key, x.heights), (y.mask, y.key, y.heights));
            }
        }
        assert!(p.stop());
    }
}
struct Delay {
    reply: Option<Reply<Box<Packet>>>,
    left: u32,
    fail: bool,
}
impl Backend<Box<Packet>> for Delay {
    fn start(&mut self, ticket: Ticket, mut buffer: Box<Packet>) -> Result<(), Box<Packet>> {
        let status = if self.fail {
            Err(Error::Fault)
        } else {
            buffer.execute()
        };
        self.reply = Some(Reply {
            ticket,
            buffer,
            status,
        });
        Ok(())
    }
    fn poll(&mut self) -> Option<Reply<Box<Packet>>> {
        if self.left > 0 {
            self.left -= 1;
            None
        } else {
            self.reply.take()
        }
    }
    fn stop(&mut self) -> bool {
        self.reply.is_none()
    }
}
fn delayed() -> (Stream, Pipeline<Delay>) {
    let mut s = world(2);
    let e = Edits::default();
    while s.pending() > 0 {
        s.step_with(&e);
    }
    s.focus([0, -1], [1., 0.], [1., 0.]);
    let p = Pipeline::new(
        Some(Delay {
            reply: None,
            left: 1,
            fail: false,
        }),
        Mode::Full,
        2,
        timer(),
    );
    (s, p)
}
#[test]
fn edit_invalidates_flight_and_shutdown_drains() {
    let (mut s, mut p) = delayed();
    let mut e = Edits::default();
    assert!(p.near(&mut s, &e, View::default(), false).is_none());
    assert_eq!(p.pending(), 1);
    e.set(s.terrain, [32, 81, -16], 15);
    s.dirty([2, -1]);
    p.near(&mut s, &e, View::default(), false);
    assert_eq!(p.stats.stale, 1);
    assert!(p.stop());
    assert_eq!(p.stats.sent, p.stats.done);
}
#[test]
fn fallback_and_duplicate_retirement() {
    let (mut s, mut p) = delayed();
    let e = Edits::default();
    p.near(&mut s, &e, View::default(), false);
    while s.pending() > 0 {
        s.step_with(&e);
    }
    let n = s.stats.generated;
    p.near(&mut s, &e, View::default(), false);
    assert_eq!(s.stats.generated, n);
    assert_eq!(p.stats.waste, 1);
    let (mut s, mut p) = delayed();
    p.near(&mut s, &e, View::default(), false);
    assert!(p.stop());
    assert_eq!(p.stats.cancelled, 1);
    for b in [
        None,
        Some(Delay {
            reply: None,
            left: 0,
            fail: true,
        }),
    ] {
        let mut s = world(2);
        let mut p = Pipeline::new(b, Mode::Full, 1, timer());
        assert!(p.near(&mut s, &e, View::default(), true).is_some());
        assert_eq!(p.stats.fallback, 1);
    }
}
