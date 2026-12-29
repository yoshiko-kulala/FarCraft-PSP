//! Four seats work on one or four points of a single wall. All changes must
//! come from normal controller input processed by the authoritative host.
mod trace;
use farcraft::{
    crew::{Client, Host, SEATS},
    input::{Input, DOWN, L, R, RIGHT},
    play::Game,
    save,
    simulation::Mode,
    terrain::Terrain,
};

fn wall() -> Game {
    let mut g = Game::new(Terrain::classic(7));
    g.player.switch(Mode::Fly);
    g.player.pos = [6.5, 80., 9.5];
    g.player.yaw = 0.;
    g.player.pitch = 0.;
    for x in 5..=13 {
        for y in 80..=84 {
            let m = if x % 2 == 1 || y % 2 == 0 { 6 } else { 3 };
            assert!(g.modify([x, y, 4], m));
        }
    }
    g
}

const UNISON: [[u32; 3]; 4] = [[15, 40, 60]; 4];

fn controls(t: u32, [place, take, replace]: [u32; 3]) -> Input {
    let keys = if t == 6 {
        DOWN
    } else if t == place || t == replace {
        R
    } else if t == take {
        L
    } else if t == replace - 10 {
        RIGHT
    } else {
        0
    };
    Input {
        keys,
        ..Default::default()
    }
}

fn check(g: &Game, applied: [u32; 4]) {
    let cells = [[6, 81, 5], [8, 83, 5], [10, 83, 5], [12, 83, 5]];
    let mut edited = 45;
    for (p, count) in cells.into_iter().zip(applied) {
        let material = match count {
            1 => 10,
            3 => 1,
            _ => 0,
        };
        edited += usize::from(material != 0);
        assert_eq!(g.block(p), material, "at {p:?}");
    }
    assert_eq!(g.edits.0.len(), edited);
}

// Only the press timings come from the host trace. In the contested
// fixture all four controllers act on a common confirmed view. Keep
// that view until the last request of the group arrives.
fn build(g: &mut Game, plan: [[u32; 3]; 4], samples: &[u32], same: bool) {
    let mut host = Host::default();
    let mut clients: [Client; SEATS] = Default::default();
    let mut views: Vec<_> = (0..SEATS).map(|_| Game::new(g.terrain)).collect();
    for [first, take, last] in plan {
        assert!(first > 8 && first + 12 < take && take + 12 < last && last < 5400);
    }
    let last = plan.iter().map(|row| row[2]).max().unwrap();
    let end = samples.last().copied().unwrap_or(90);
    assert!(end > last && end <= 5400);
    let stage = core::array::from_fn::<_, 3, _>(|i| plan.iter().map(|r| r[i]).min().unwrap());
    for tick in 1..=end {
        for (id, c) in clients.iter_mut().enumerate() {
            let row = plan[id + 1];
            if same && (0..3).any(|i| tick >= stage[i] && tick < row[i]) {
                continue;
            }
            let pad = controls(tick, row);
            let b = host.reply(g, id, &c.request(pad)).unwrap();
            assert!(c.accept(&mut views[id], &b).unwrap());
        }
        if same && tick == stage[0] - 1 {
            assert!(views.iter().all(|v| v.hit == g.hit));
            assert_eq!(g.hit.unwrap().cell, [6, 81, 4]);
        }
        let input = controls(tick, plan[0]);
        let expected = plan.iter().enumerate().fold(0, |mask, (seat, row)| {
            mask | (u8::from(row.contains(&tick)) << seat)
        });
        assert_eq!(host.building_presses(g, input), expected);
        host.tick(g, input);
        let applied = plan.map(|row| row.iter().filter(|&&t| t <= tick).count() as u32);
        if same {
            assert_eq!(stage, plan[0]);
            let count = applied[0];
            assert_eq!(host.building_counts(g), [count, 0, 0, 0], "at tick {tick}");
            assert_eq!(g.edits.0.len(), 54 + (count % 2) as usize);
            assert_eq!(
                g.block([6, 81, 5]),
                match count {
                    1 => 10,
                    3 => 1,
                    _ => 0,
                }
            );
            assert_eq!(g.block([6, 81, 4]), 3);
        } else {
            assert_eq!(host.building_counts(g), applied, "tick {tick}");
            check(g, applied);
        }
        if samples.binary_search(&tick).is_ok() {
            trace::print_world(g);
        }
    }
    for view in views {
        assert_eq!(g.edits, view.edits);
    }
    println!(
        "Four builders, successful actions {:?}",
        host.building_counts(g)
    );
}

fn main() {
    let mut args: Vec<_> = std::env::args().collect();
    let same = args.get(1).is_some_and(|s| s == "--same");
    if same {
        args.remove(1);
    }
    let mut g = if same { crowded() } else { wall() };
    match args.get(1).map(String::as_str) {
        Some("--world-trace") => {
            let mut plan = UNISON;
            for (row, raw) in plan.iter_mut().zip(&args[2..6]) {
                let fields: Vec<u32> = raw.split(',').map(|n| n.parse().unwrap()).collect();
                *row = fields.try_into().unwrap();
            }
            let samples: Vec<u32> = args[6..].iter().map(|t| t.parse().unwrap()).collect();
            build(&mut g, plan, &samples, same);
        }
        Some(file) => std::fs::write(file, save::encode(&g, 1)).unwrap(),
        None => build(&mut g, UNISON, &[], same),
    }
}

#[test]
fn simultaneous_build_remove_and_replace() {
    build(&mut wall(), UNISON, &[], false);
    build(
        &mut wall(),
        [[15, 40, 60], [16, 44, 63], [17, 44, 62], [17, 41, 61]],
        &[],
        false,
    );
}

// Limit all three adjacent spawn positions so the guests share the host's
// initial viewpoint. Nothing lies along the sightline to the wall.
fn crowded() -> Game {
    let mut g = wall();
    for x in [8, 10, 12] {
        for y in [82, 84, 86] {
            assert!(g.modify([x, y, 9], 3));
        }
    }
    g
}

#[test]
fn one_wall_face_is_edited_once_per_shared_view() {
    build(&mut crowded(), UNISON, &[], true);
    build(
        &mut crowded(),
        [[15, 40, 60], [15, 42, 61], [17, 43, 62], [21, 45, 64]],
        &[],
        true,
    );
}
