//! Four local simulations use the same request, paging and installation
//! code as the PBP. The transport is an in-process loss model, not WLAN.
use super::*;
use farcraft::crew::{shared_state, Client, Host, SEATS, TIMEOUT};

struct Peer {
    client: Client,
    view: Game,
    snapshots: u32,
    bytes: usize,
    dropped: u32,
    last_tick: u32,
    max_gap: u32,
    age: u32,
    replies: u32,
    paced: bool,
    layout: Option<Expected>,
}

struct Expected {
    precise: bool,
    revision: u32,
    poses: Vec<farcraft::simulation::Player>,
    checked: u32,
}

impl Expected {
    fn record(&mut self, host: &Host, g: &Game, id: usize, reply: &[u8]) {
        let revision = u32::from_le_bytes(reply[8..12].try_into().unwrap());
        if revision == self.revision {
            return;
        }
        assert_eq!(&reply[..4], if self.precise { b"FCN3" } else { b"FCN1" });
        assert_eq!(&reply[12..14], &[0; 2]);
        self.revision = revision;
        self.poses.clear();
        self.poses.push(g.player);
        let others = (0..SEATS).filter(|i| host.active(*i)).zip(host.poses());
        self.poses
            .extend(others.filter_map(|(seat, p)| (seat != id).then_some(p)));
    }

    fn verify(&mut self, view: &Game, revision: u32) {
        assert_eq!(revision, self.revision);
        assert!(view
            .visitors
            .iter()
            .copied()
            .eq(self.poses.iter().map(|p| p.xyz())));
        for p in &self.poses {
            let [x, y, z] = p.xyz();
            for dx in -1..=1 {
                for dy in 0..=2 {
                    for dz in -1..=1 {
                        let c = [x + dx, y + dy, z + dz];
                        let expected = self.poses.iter().any(|other| {
                            if self.precise {
                                other.overlaps(c)
                            } else {
                                c == other.xyz() || c == above(other.xyz())
                            }
                        });
                        assert_eq!(view.other_at(c), expected);
                    }
                }
            }
        }
        self.checked += 1;
    }
}

impl Peer {
    fn new(tick: u32, packed: bool, paced: bool, boundary: bool) -> Self {
        Self {
            layout: boundary.then(|| Expected {
                precise: true,
                revision: 0,
                poses: Vec::with_capacity(SEATS),
                checked: 0,
            }),
            client: if boundary {
                Client::default().with_bounds()
            } else if packed {
                Client::packed()
            } else {
                Client::default()
            },
            view: Game::new(Terrain::classic(0)),
            snapshots: 0,
            bytes: 0,
            dropped: 0,
            last_tick: tick,
            max_gap: 0,
            age: 0,
            replies: 0,
            paced,
        }
    }

    fn page(&mut self, g: &mut Game, host: &mut Host, id: usize, tick: Option<u32>) -> bool {
        let packet = self.client.request(Input::default());
        self.bytes += packet.len();
        let Some(reply) = host.reply(g, id, &packet) else {
            assert!(self.paced && host.active(id) && self.client.revision > 0);
            return false;
        };
        self.bytes += reply.len();
        // Record at the start of the transfer, even when page zero is lost.
        if let Some(layout) = &mut self.layout {
            layout.record(host, g, id, &reply);
        }
        let drop_reply = tick.is_some_and(|t| {
            let slot = if self.paced { self.replies } else { t / 2 };
            (slot + id as u32 * 7) % 23 == 9
        });
        self.replies += 1;
        if drop_reply {
            self.dropped += 1;
            return false;
        }
        if !self.client.accept(&mut self.view, &reply).unwrap() {
            return false;
        }
        // The host retains the personal state and world from the start of
        // this transfer. Host simulation ticks may have advanced since then.
        assert!(save::encode(&self.view, self.client.revision) == host.state(id).unwrap());
        assert!(self.view.ticks >= self.last_tick && self.view.ticks <= g.ticks);
        self.max_gap = self.max_gap.max(self.view.ticks - self.last_tick);
        self.last_tick = self.view.ticks;
        if let Some(layout) = &mut self.layout {
            layout.verify(&self.view, self.client.revision);
        }
        self.snapshots += 1;
        self.age += g.ticks - self.view.ticks;
        self.view.pending.clear();
        true
    }
}

fn simulate(
    ticks: u32,
    pause_at: u32,
    restore_at: u32,
    packed: bool,
    paced: bool,
    boundary: bool,
) -> Vec<u8> {
    let baseline = LIVE.load(Relaxed);
    let mut g = hour_world(boundary);
    let initial = chests(&g);
    let first = g.ticks;
    let mut host = if packed {
        Host::packed(paced)
    } else {
        Host::default()
    };
    let mut peers: [Peer; SEATS] =
        core::array::from_fn(|_| Peer::new(first, packed, paced, boundary));
    let mut peak_bodies = 0;
    let mut expelled = false;
    let mut returned = false;
    let resume_at = pause_at + TIMEOUT + 60;
    assert!(pause_at > 100 && resume_at + 100 < restore_at && restore_at < ticks);
    let start = Instant::now();
    PEAK.store(LIVE.load(Relaxed), Relaxed);
    for tick in 0..ticks {
        if tick % 2 == 0 {
            for (id, peer) in peers.iter_mut().enumerate() {
                if id == 2 && (pause_at..resume_at).contains(&tick) {
                    if tick > pause_at + TIMEOUT {
                        assert!(!host.active(id));
                        expelled = true;
                    }
                    continue;
                }
                if id == 2 && tick == resume_at {
                    assert!(expelled);
                    if let Some(layout) = &mut peer.layout {
                        // Match ordinary reconnect without a new room announcement.
                        layout.precise = false;
                        layout.revision = 0;
                        peer.client.reconnect_classic();
                    } else {
                        peer.client.reconnect();
                    }
                }
                // One of every 23 replies per visitor is dropped. A missed
                // page must not publish a partially reconstructed world.
                let accepted = peer.page(&mut g, &mut host, id, Some(tick));
                if id == 2 && tick >= resume_at && accepted {
                    returned = true;
                }
            }
        }
        host.tick(&mut g, Input::default());
        peak_bodies = peak_bodies.max(g.sim.bodies);
        if tick + 1 == restore_at {
            assert!(returned);
            let bytes = save::encode(&g, 10);
            save::decode(&bytes).unwrap().restore(&mut g);
            assert!(save::encode(&g, 10) == bytes);
            g.paused = false;
        }
    }
    assert_eq!(g.ticks - first, ticks);
    assert!(expelled && returned && !g.sim.blocked);
    // Finish the in-flight transfer, then request the terminal snapshot
    // without ticking the host again.
    host.drain();
    let terminal = shared_state(&g);
    for (id, peer) in peers.iter_mut().enumerate() {
        for _ in 0..64 {
            if peer.page(&mut g, &mut host, id, None) && peer.view.ticks == g.ticks {
                break;
            }
        }
        assert!(peer.snapshots > 0 && peer.dropped > 0);
        if let Some(layout) = &peer.layout {
            assert_eq!(layout.checked, peer.snapshots);
            assert_eq!(layout.precise, id != 2);
            println!(
                "guest={} checked_occupancy={} final_precise={}",
                id + 1,
                layout.checked,
                layout.precise
            );
        }
        assert_eq!(peer.view.visitors.len(), SEATS);
        assert!(shared_state(&peer.view) == terminal);
        println!(
            "guest={} snapshots={} packet_B={} dropped={} max_gap_ticks={} final_tick={} replies={} mean_age_ticks={:.3}",
            id + 1,
            peer.snapshots,
            peer.bytes,
            peer.dropped,
            peer.max_gap,
            peer.last_tick,peer.replies,peer.age as f64 / peer.snapshots as f64
        );
    }
    let end = chests(&g);
    let delta = [end[0] - initial[0], end[1] - initial[1]];
    let bytes = save::encode(&g, 11);
    println!("room_ticks={ticks} wall_ms={} peak_B={} save_B={} plume={delta:?} total_plume={} all_items={} peak_entities={peak_bodies} deferred={} skipped_B={}",start.elapsed().as_millis(),PEAK.load(Relaxed)-baseline,bytes.len(),g.total(PLUME),(1..64).map(|i|g.total(i)).sum::<usize>(),g.sim.deferred,host.skipped);
    bytes
}

pub fn hour(packed: bool, paced: bool, boundary: bool) {
    let solo = run(false, boundary);
    if boundary {
        assert!(solo == run(true, boundary));
    }
    let room = simulate(216000, 72000, 108006, packed, paced, boundary);
    assert!(solo == room);
    println!("solo and four-player saves byte-identical after 60 minutes");
}

#[test]
fn reconnect_during_production() {
    let mut g = start();
    advance(&mut g, 1200);
    for (packed, paced) in [(false, false), (true, false), (true, true)] {
        assert!(save::encode(&g, 11) == simulate(1200, 240, 606, packed, paced, false));
    }
}

#[test]
fn joined_occupancy_matches_the_first_page_across_expiry() {
    let mut g = hour_world(true);
    advance(&mut g, 1200);
    assert!(save::encode(&g, 11) == simulate(1200, 240, 606, false, false, true));
}
