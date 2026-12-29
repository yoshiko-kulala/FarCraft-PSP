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

#[test]
fn obsolete_patch_capacity_and_shared_edges() {
    let mut h = Horizon::new(512);
    let mut out = Far::default();
    let mut right = Far::default();
    let t = Terrain::islands(7);
    let a = Horizon::generate(t, [-1, 0], 8, &mut out.vertices);
    let _ = Horizon::generate(t, [0, 0], 8, &mut right.vertices);
    assert!(h.install([128, 0], a, &out.vertices).is_none());
    assert!(h.install([0, 0], a, &out.vertices[..255]).is_none());
    assert!(h.install([0, 0], a, &out.vertices).is_some());
    assert!(h.install([0, 0], a, &out.vertices).is_none());
    for v in out.vertices.iter().filter(|v| v.xyz[0] == 1024) {
        assert!(right
            .vertices
            .iter()
            .any(|r| r.xyz == [0, v.xyz[1], v.xyz[2]] && r.color == v.color));
    }
    let mut pkt = Packet {
        terrain: t,
        key: [0; 2],
        revision: 0,
        data: Payload::Far(vec![out].into(), 2, 8),
    };
    assert_eq!(pkt.execute(), Err(Error::Invalid));
    // Dense isolated cubes overflow 2048 quads. No partial mesh may be published.
    let mut fused = Box::new(Fused::new());
    for y in (64..80).step_by(2) {
        for z in (0..16).step_by(2) {
            for x in (0..16).step_by(2) {
                fused.edits.set(t, [x, y, z], 10);
            }
        }
    }
    pkt.data = Payload::Fused(fused);
    assert_eq!(pkt.execute(), Err(Error::Overflow));
    let Payload::Fused(f) = pkt.data else {
        unreachable!()
    };
    assert!(f.work.mesh.vertices.is_empty());
}

#[test]
fn late_world_and_quarantined_shutdown() {
    let (mut s, mut p) = delayed();
    let e = Edits::default();
    p.near(&mut s, &e, View::default(), false);
    assert!(p.reset_world());
    assert_eq!((p.stats.cancelled, p.stats.chunks), (1, 0));
    let mut other = Stream::new(Terrain::islands(73), 2, 8 << 20);
    other.focus([0; 2], [0., -1.], [0.; 2]);
    assert!(p.near(&mut other, &e, View::default(), true).is_some());
    assert!(p.stop());
    static TIME: AtomicU64 = AtomicU64::new(0);
    let mut p = Pipeline::new(
        Some(Delay {
            reply: None,
            left: 100,
            fail: false,
        }),
        Mode::Full,
        1,
        Timer {
            now: || TIME.fetch_add(1_000_001, Ordering::SeqCst),
            idle: || {},
        },
    );
    assert!(p.near(&mut s, &e, View::default(), true).is_none());
    assert!(!p.stop());
    assert!(p.blocked);
    assert!(p.near(&mut s, &e, View::default(), false).is_some());
    assert_eq!(
        (p.stats.sent, p.stats.done, p.pending(), p.stats.fallback),
        (1, 0, 1, 1)
    );
}

#[test]
fn neighbor_columns_and_biomes() {
    for key in [[0, 0], [-12, 7], [20000, -30000]] {
        let terrain = Terrain::islands(7);
        let mut p = Packet {
            key,
            terrain,
            revision: 0,
            data: Payload::Columns(Box::default()),
        };
        p.execute().unwrap();
        let Payload::Columns(c) = p.data else {
            unreachable!()
        };
        for z in -1..=16 {
            for x in -1..=16 {
                let (a, b) = (key[0] * 16 + x, key[1] * 16 + z);
                assert_eq!(c.tile.col(x, z), terrain.column(a, b));
                if (0..16).contains(&x) && (0..16).contains(&z) {
                    assert_eq!(c.biomes[(16 * z + x) as usize], terrain.biome(a, b) as u8);
                }
            }
        }
    }
}

#[test]
fn ties_and_moving_seams_match_every_publication() {
    let mut a = Pipeline::new(None::<Cpu<Box<Packet>>>, Mode::Cpu, 4, timer());
    let mut b = Pipeline::new(Some(Cpu::default()), Mode::Full, 4, timer());
    a.lockstep = true;
    b.lockstep = true;
    let (mut sa, mut sb) = (world(2), world(2));
    let (mut ha, mut hb) = (Horizon::new(256), Horizon::new(256));
    let e = Edits::default();
    let v = View {
        motion: [0., -1.],
        forward: [0., -1.],
        speed: 30.,
        height: 200.,
    };
    for k in [[-1, -1], [0, 0], [3, 3], [4, 4], [4, 3], [0, -1], [-1, -1]] {
        for s in [&mut sa, &mut sb] {
            s.focus(k, v.forward, v.motion);
        }
        while sa.pending() > 0 {
            a.frame(&mut sa, &mut ha, &e, v, |_| {}, |_| {});
            b.frame(&mut sb, &mut hb, &e, v, |_| {}, |_| {});
            assert_eq!(a.last_chunk, b.last_chunk);
            assert_eq!(sa.pending(), sb.pending());
            assert_eq!(ha.geometry, hb.geometry);
            assert_eq!(ha.skirts, hb.skirts);
            assert_eq!(ha.fallback, hb.fallback);
            for (x, y) in ha.patches.iter().zip(&hb.patches) {
                assert_eq!((x.key, x.mask), (y.key, y.mask));
            }
        }
    }
}
