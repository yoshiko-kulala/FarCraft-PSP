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
}

impl Peer {
    fn new(tick: u32) -> Self {
        Self {
            client: Client::default(),
            view: Game::new(Terrain::classic(0)),
            snapshots: 0,
            bytes: 0,
            dropped: 0,
            last_tick: tick,
            max_gap: 0,
        }
    }

    fn page(&mut self, g: &mut Game, host: &mut Host, id: usize, drop_reply: bool) -> bool {
        let packet = self.client.request(Input::default());
        let reply = host.reply(g, id, &packet).unwrap();
        self.bytes += packet.len() + reply.len();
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
        self.snapshots += 1;
        self.view.pending.clear();
        true
    }
}

fn simulate(ticks: u32, pause_at: u32, restore_at: u32) -> Vec<u8> {
    let baseline = LIVE.load(Relaxed);
    let mut g = start();
    let initial = chests(&g);
    let first = g.ticks;
    let mut host = Host::default();
    let mut peers: [Peer; SEATS] = core::array::from_fn(|_| Peer::new(first));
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
                    peer.client.reconnect();
                }
                // One of every 23 replies per visitor is dropped. A missed
                // page must not publish a partially reconstructed world.
                let drop_reply = (tick / 2 + id as u32 * 7) % 23 == 9;
                let accepted = peer.page(&mut g, &mut host, id, drop_reply);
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
    let terminal = shared_state(&g);
    for (id, peer) in peers.iter_mut().enumerate() {
        for _ in 0..64 {
            if peer.page(&mut g, &mut host, id, false) && peer.view.ticks == g.ticks {
                break;
            }
        }
        assert!(peer.snapshots > 0 && peer.dropped > 0);
        assert_eq!(peer.view.visitors.len(), SEATS);
        assert!(shared_state(&peer.view) == terminal);
        println!(
            "guest={} snapshots={} packet_B={} dropped={} max_gap_ticks={} final_tick={}",
            id + 1,
            peer.snapshots,
            peer.bytes,
            peer.dropped,
            peer.max_gap,
            peer.last_tick
        );
    }
    let end = chests(&g);
    let delta = [end[0] - initial[0], end[1] - initial[1]];
    let bytes = save::encode(&g, 11);
    println!("room_ticks={ticks} wall_ms={} peak_B={} save_B={} plume={delta:?} total_plume={} all_items={} peak_entities={peak_bodies} deferred={} skipped_B={}",start.elapsed().as_millis(),PEAK.load(Relaxed)-baseline,bytes.len(),g.total(PLUME),(1..64).map(|i|g.total(i)).sum::<usize>(),g.sim.deferred,host.skipped);
    bytes
}

pub fn hour() {
    let solo = run(false);
    let room = simulate(216000, 72000, 108006);
    assert!(solo == room);
    println!("solo and four-player saves byte-identical after 60 minutes");
}

#[test]
fn reconnect_during_production() {
    let mut g = start();
    advance(&mut g, 1200);
    assert!(save::encode(&g, 11) == simulate(1200, 240, 606));
}
