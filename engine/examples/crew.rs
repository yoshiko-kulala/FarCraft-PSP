//! A loopback-only host and two independent clients with repeatable impairment.
use farcraft::{crew::*, input::*, play::Game, pulse::CLOCK, terrain::Terrain};
use std::{net::UdpSocket, process::Command, time::Duration};
const STEPS: usize = 120;
fn player(addr: &str, id: usize) {
    let sock = UdpSocket::bind(("127.0.0.1", 0)).unwrap();
    sock.connect(addr).unwrap();
    sock.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut client = Client::default();
    let mut g = Game::new(Terrain::classic(0));
    let mut buf = [0; 1024];
    let mut delayed = None;
    let mut accepted = 0;
    for step in 0..STEPS {
        if step == 64 {
            client.reconnect();
        }
        let keys = if id == 0 {
            match step {
                6..=8 => DOWN,
                10..=20 => CROSS,
                23..=25 => R,
                33..=34 => SELECT,
                37..=39 => RIGHT,
                41..=43 => CROSS,
                _ => 0,
            }
        } else {
            0
        };
        let x = if id == 1 && step > 20 && step < 40 {
            95
        } else {
            0
        };
        let mut req = vec![id as u8];
        req.extend(client.request(Input { keys, x, y: 0 }));
        sock.send(&req).unwrap();
        let n = sock.recv(&mut buf).unwrap();
        if step < 90 && step % 11 == 0 {
            continue;
        }
        if step < 90 && step % 13 == 0 {
            delayed = Some(buf[..n].to_vec());
            continue;
        }
        accepted += client.accept(&mut g, &buf[..n]).unwrap() as usize;
        if let Some(b) = delayed.take() {
            client.accept(&mut g, &b).unwrap();
        }
    }
    assert!(g.sim.node([15, 80, -1]).is_some() && g.sim.bodies > 0);
    assert_eq!(g.visitors.len(), 2);
    assert_eq!(g.block([-16, 82, -1]), 6);
    assert!(g.edits.0.iter().any(|v| v.material == 10));
    println!(
        "client={id} accepted={accepted} ticks={} edits={} bodies={} peers={}",
        g.ticks,
        g.edits.0.len(),
        g.sim.bodies,
        g.visitors.len()
    );
    sock.send(&farcraft::save::encode(&g, client.revision))
        .unwrap();
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args.len() == 3 {
        return player(&args[1], args[2].parse().unwrap());
    }
    let sock = UdpSocket::bind(("127.0.0.1", 0)).unwrap();
    sock.set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut g = Game::new(Terrain::islands(7));
    let mut h = Host::default();
    assert!(g.modify([15, 80, -1], CLOCK));
    assert!(g.modify([15, 80, 3], 3));
    assert!(g.wild([15, 81, 3], farcraft::wild::TUFT));
    let mut children = [0, 1].map(|id| {
        Command::new(std::env::current_exe().unwrap())
            .arg(sock.local_addr().unwrap().to_string())
            .arg(id.to_string())
            .spawn()
            .unwrap()
    });
    let mut addr = [None; 2];
    let mut packet = [0; 4096];
    let mut data = [Vec::new(), Vec::new()];
    for step in 0..STEPS {
        let mut messages = [None, None];
        for _ in 0..2 {
            let (n, sender) = sock.recv_from(&mut packet).unwrap();
            assert!(sender.ip().is_loopback());
            let id = packet[0] as usize;
            let endpoint = addr[id].get_or_insert(sender);
            assert_eq!(*endpoint, sender);
            messages[id] = Some(packet[1..n].to_vec());
        }
        if step == 63 {
            assert!(g.edits.0.iter().any(|v| v.material == 10));
            assert_ne!(h.poses().nth(1).unwrap().xyz()[0], g.player.xyz()[0] - 4);
            assert_eq!(
                farcraft::save::decode(h.state(0).unwrap()).unwrap().bag.bar[0],
                11
            );
            h.leave(1);
        }
        if step == 89 {
            assert!(g.modify([-16, 82, -1], 6));
        }
        for id in 0..2 {
            let r = h.reply(&mut g, id, messages[id].as_ref().unwrap()).unwrap();
            if step % 17 == 2 {
                std::thread::sleep(Duration::from_millis(4));
            }
            sock.send_to(&r, addr[id].unwrap()).unwrap();
            if step == STEPS - 1 {
                data[id] = h.state(id).unwrap().to_vec();
            }
        }
        for _ in 0..3 {
            h.tick(&mut g, Input::default());
        }
    }
    for _ in 0..2 {
        let (n, a) = sock.recv_from(&mut packet).unwrap();
        let id = addr.iter().position(|v| *v == Some(a)).unwrap();
        assert!(packet[..n] == data[id]);
        data[id].clear();
    }
    for c in &mut children {
        assert!(c.wait().unwrap().success());
    }
    assert!(data.iter().all(Vec::is_empty));
    println!(
        "two clients exact, skipped_edit_bytes={} frames={}",
        h.skipped, h.frames
    );
}
