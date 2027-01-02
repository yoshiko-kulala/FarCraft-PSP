//! Temporary host save for the shared-pack controller check. Never overwrites
//! a fixture. A second path compares the manual save after all seats have left.
use farcraft::{
    fluid::WATER,
    inventory::{BUCKET, WATER_BUCKET},
    life::GRAIN,
    play::Game,
    save,
    simulation::Mode,
    terrain::Terrain,
};
use std::{env, fs, io::Write};

#[derive(Clone, Copy, PartialEq)]
enum Trial {
    Meal,
    Landing,
    Rescue,
    Mining,
    Wagon,
    Shore(bool),
}

const SEA: [i32; 3] = [24, 22, 8];

fn beach() -> Game {
    let mut g = Game::new(Terrain::islands(8111));
    g.bag.creative = false;
    g.player.switch(Mode::Walk);
    g.player.base = [1, 0];
    g.player.pos = [6.5, 24., 10.5];
    g.player.velocity = [0.; 3];
    g.player.grounded = true;
    g.player.pitch = -0.75;
    g.player.yaw = core::f32::consts::FRAC_PI_4;
    g.building = true;
    for x in [22, 24] {
        assert!(g.modify([x, 23, 10], 3) || g.block([x, 23, 10]) == 3);
    }
    // Keep the ray from picking another source through the withdrawn cell.
    assert!(g.modify([25, 22, 8], 3) || g.block([25, 22, 8]) == 3);
    assert_eq!(g.block(SEA), WATER);
    assert!(g.sim.node(SEA).is_none());
    assert!(g.bag.add(BUCKET, 1));
    g.bag.bar[g.material] = BUCKET;
    g.tick(Default::default());
    assert_eq!(g.hit.unwrap().cell, SEA);
    g
}

fn replay_beach(g: &mut Game, bucket_first: bool, end: u32, lost: bool) {
    use farcraft::{
        crew::{Client, Host, TIMEOUT},
        input::{Input, CROSS, DOWN, L, R},
    };
    let mut h = Host::team();
    let mut c = Client::team().with_mining();
    let mut v = Game::new(g.terrain);
    // Lose all subsequent packets while the guest is still holding L.
    // In the emulator the guest exits after seeing the new stock.
    let stop = if !lost {
        550
    } else if bucket_first {
        355
    } else {
        364
    };
    for t in 1..=end {
        if (100..stop).contains(&t) {
            let key = match t {
                150 => DOWN,
                200..227 => CROSS,
                340..367 => L,
                _ => 0,
            };
            let mut received = false;
            for _ in 0..8 {
                let page = h
                    .reply(
                        g,
                        0,
                        &c.request(Input {
                            keys: key,
                            ..Default::default()
                        }),
                    )
                    .unwrap();
                if c.accept(&mut v, &page).unwrap() {
                    received = true;
                    break;
                }
            }
            assert!(received);
            if t == 340 {
                assert_eq!(v.player.xyz(), [24, 24, 10]);
                assert_eq!(v.hit.unwrap().cell, SEA);
                assert_eq!(g.hit.unwrap().cell, SEA);
            }
        } else if !lost && t == stop {
            h.leave(0);
        }
        let fill = if bucket_first { 354 } else { 375 };
        h.tick(
            g,
            Input {
                keys: if (fill..fill + 7).contains(&t) { R } else { 0 },
                ..Default::default()
            },
        );
        if lost && t >= stop {
            assert_eq!(h.active(0), t < stop + TIMEOUT - 1);
            assert_eq!(g.block(SEA), 0);
        }
        if t == 374 {
            assert_eq!(g.hit.unwrap().cell, [25, 22, 8]);
        }
        if t == 353 {
            assert_eq!(g.block(SEA), WATER);
            assert!(v.mining_percent() > 0);
        }
    }
    assert_eq!(g.block(SEA), 0);
    assert_eq!(g.bag.count(BUCKET), u16::from(!bucket_first));
    assert_eq!(g.bag.count(WATER_BUCKET), u16::from(bucket_first));
    assert_eq!(g.bag.count(WATER), u16::from(!bucket_first));
    assert_eq!(g.life.deaths, 0);
}

#[cfg(not(feature = "sea-refill"))]
#[test]
fn two_seats_contest_one_sea_cell() {
    let run = |first, lost| {
        let mut g = beach();
        replay_beach(&mut g, first, 697, lost);
        let bytes = save::encode(&g, 2);
        save::decode(&bytes).unwrap().restore(&mut g);
        assert!(bytes == save::encode(&g, 2));
        bytes
    };
    for first in [true, false] {
        assert!(run(first, false) == run(first, true));
    }
}

fn start(trial: Trial) -> Game {
    if matches!(trial, Trial::Shore(_)) {
        return beach();
    }
    let mut g = Game::new(Terrain::islands(7));
    g.bag.creative = false;
    g.player.switch(Mode::Walk);
    g.player.pos = [8.5, 81., 8.5];
    g.player.velocity = [0.; 3];
    g.player.grounded = true;
    g.player.yaw = 0.;
    g.player.pitch = -0.1;
    for z in 5..12 {
        for x in 5..12 {
            if trial != Trial::Landing || (x - 8_i32).abs() + (z - 8_i32).abs() <= 1 {
                assert!(g.modify([x, 80, z], 3));
            }
        }
    }
    if trial == Trial::Wagon {
        use farcraft::{
            depot::CHEST,
            rail::{CARGO, RAIL},
        };
        // The first visitor arrives at x=10 facing north. The wagon
        // crosses their aim at tick 330 and leaves at tick 342.
        g.building = true;
        g.bag.facing = 1;
        for x in -18..=43 {
            assert!(g.modify([x, 82, 6], RAIL));
        }
        assert!(g.modify([-19, 82, 6], CHEST));
        assert!(g.deposit([-19, 82, 6], WATER_BUCKET, 64));
        assert!(g.launch_cart([-18, 82, 6], CARGO));
    } else if trial == Trial::Mining {
        // The host and the first guest can each reach two blocks, but
        // there is room for only one more in the shared pack.
        g.building = true;
        g.material = 8;
        assert_eq!(g.bag.bar[g.material], 12);
        for x in [8, 10] {
            for z in [5, 6] {
                assert!(g.modify([x, 82, z], 12));
            }
        }
        assert!(g.bag.add(12, 998));
    } else if trial == Trial::Rescue {
        // Two sources inside a watertight column. The host runs out of
        // breath during the session, well after the initial terrain load.
        for y in [81, 82] {
            for [dx, _, dz] in farcraft::inventory::DIRECTIONS {
                assert!(g.modify([8 + dx, y, 8 + dz], 3));
            }
            assert!(g.replace([8, y, 8], farcraft::fluid::WATER, 0));
        }
        let home = [5, 80, 5];
        assert!(g.modify(home, farcraft::life::CAMP));
        assert!(g.interact(home));
        g.life.food = 6;
        g.life.breath = 65;
        g.life.hp = 1;
        assert!(g.bag.add(6, 18));
    } else {
        assert!(g.bag.add(GRAIN, 2));
    }
    g
}

#[test]
fn guests_face_outward_on_the_sides_and_rear_of_a_small_platform() {
    use farcraft::crew::{Client, Host};
    for [fx, fz] in [[0, -1], [0, 1], [-1, 0], [1, 0]] {
        let mut g = start(Trial::Landing);
        g.player.yaw = libm::atan2f(fx as f32, -fz as f32);
        let mut host = Host::team();
        for id in 0..3 {
            host.reply(&mut g, id, &Client::team().request(Default::default()))
                .unwrap();
        }
        host.tick(&mut g, Default::default());
        assert_eq!(g.visitors.len(), 3);
        for p in host.poses() {
            let [x, y, z] = p.xyz();
            let (dx, dz) = (x - 8, z - 8);
            assert_eq!(y, 81);
            assert_eq!(dx.abs() + dz.abs(), 1);
            assert!(fx * dx + fz * dz <= 0);
            let [sx, _, sz] = p.direction();
            assert!(sx * dx as f32 + sz * dz as f32 > 0.95);
        }
    }
}

#[test]
fn four_survivors_arrive_on_a_small_platform_without_sharing_a_column() {
    use farcraft::crew::{Client, Host};
    for delay in [false, true] {
        let mut g = start(Trial::Landing);
        let mut host = Host::team();
        let mut cells = vec![g.player.xyz()];
        for id in 0..3 {
            let mut c = Client::team().with_mining();
            let mut view = Game::new(g.terrain);
            let mut accepted = false;
            for _ in 0..8 {
                let packet = host
                    .reply(&mut g, id, &c.request(Default::default()))
                    .unwrap();
                if c.accept(&mut view, &packet).unwrap() {
                    accepted = true;
                    break;
                }
            }
            assert!(accepted);
            let p = view.player.xyz();
            assert!(
                !cells.contains(&p),
                "visitor {id} landed on an occupied floor {p:?}"
            );
            cells.push(p);
            if delay {
                host.tick(&mut g, Default::default());
            }
        }
        assert_eq!(cells, [[8, 81, 8], [7, 81, 8], [9, 81, 8], [8, 81, 9]]);
        for _ in 0..120 {
            host.tick(&mut g, Default::default());
            assert_eq!(g.visitors, cells[1..]);
        }
        let mut solo = start(Trial::Landing);
        while solo.ticks < g.ticks {
            solo.tick(Default::default());
        }
        assert_eq!(save::encode(&g, 2), save::encode(&solo, 2));
    }
}

fn main() {
    let mut args = env::args_os().skip(1).peekable();
    let trial = if args.next_if(|arg| arg == "--landing").is_some() {
        Trial::Landing
    } else if args.next_if(|arg| arg == "--rescue").is_some() {
        Trial::Rescue
    } else if args.next_if(|arg| arg == "--mining").is_some() {
        Trial::Mining
    } else if args.next_if(|arg| arg == "--wagon").is_some() {
        Trial::Wagon
    } else if args.next_if(|arg| arg == "--shore").is_some() {
        Trial::Shore(match args.next().unwrap().to_str().unwrap() {
            "fill" => true,
            "mine" => false,
            _ => panic!("expected fill or mine"),
        })
    } else {
        Trial::Meal
    };
    let contact = trial == Trial::Rescue && args.next_if(|arg| arg == "--wall").is_some();
    let source = args.next().unwrap();
    let mut g = start(trial);
    if contact {
        g.player.pos[2] = 8.29;
    }
    let bytes = save::encode(&g, 1);
    if let Some(saved) = args.next() {
        assert_eq!(fs::read(source).unwrap(), bytes);
        let snap = save::decode(&fs::read(saved).unwrap()).unwrap();
        assert_eq!(snap.sequence, 2);
        assert!(snap.ticks > 600 && snap.ticks < 1800);
        let action = match trial {
            Trial::Shore(first) => {
                replay_beach(
                    &mut g,
                    first,
                    snap.ticks - 1,
                    args.next_if(|arg| arg == "--lost").is_some(),
                );
                println!(
                    "coast {} ticks, WATER {} BUCKET {} WATER PAIL {}",
                    g.ticks,
                    g.bag.count(WATER),
                    g.bag.count(BUCKET),
                    g.bag.count(WATER_BUCKET)
                );
                "shared sea cell"
            }
            Trial::Meal | Trial::Landing => {
                assert!(g.bag.take(GRAIN, 2));
                "one ration"
            }
            Trial::Rescue => "one rescue",
            Trial::Wagon => {
                use farcraft::rail::RAIL;
                assert_eq!(snap.bag.count(RAIL), 0);
                for t in 1..=snap.ticks {
                    g.tick(Default::default());
                    let cart = g.cart_on([10, 82, 6]);
                    assert_eq!(cart.is_some(), (330..342).contains(&t));
                    if let Some(b) = cart {
                        assert_eq!((b.item, b.count), (WATER_BUCKET, 64));
                    }
                }
                assert_eq!(g.total(WATER_BUCKET), 64);
                "holding L as a full wagon departed"
            }
            Trial::Mining => {
                // The guest reinstalls their block. Only the host's
                // front block should be missing at the manual save.
                assert!(g.modify([8, 82, 6], 0));
                assert!(g.bag.add(12, 1));
                assert_eq!(snap.bag.count(12), 999);
                "two miners sharing one free slot"
            }
        };
        while g.ticks < snap.ticks {
            g.tick(Default::default());
        }
        if trial == Trial::Rescue {
            assert_eq!(g.life.deaths, 1);
            assert_eq!(g.life.lost[6], 18);
            assert_eq!(g.life.grave, [8, 81, 8]);
            assert_eq!(g.player.xyz(), [5, 81, 5]);
        }
        let mut restored = start(trial);
        snap.restore(&mut restored);
        assert_eq!(save::encode(&g, 2), save::encode(&restored, 2));
        println!(
            "Team host save tick {} matches PC replay after {}",
            g.ticks, action
        );
    } else {
        fs::File::create_new(source)
            .unwrap()
            .write_all(&bytes)
            .unwrap();
    }
}
