//! Four seats work on one or four points of a single wall. All changes must
//! come from normal controller input processed by the authoritative host.
mod trace;
use farcraft::{
    crew::{Client, Host, SEATS},
    input::{Input, CIRCLE, DOWN, L, R, RIGHT},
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

// The first tick of a right turn crosses a column boundary. The next
// press, still turning, keeps the newly acknowledged face in sight.
fn edge() -> Game {
    let mut g = wall();
    g.player.pos[0] = 6.97;
    g.player.sensitivity = 1;
    g
}

const UNISON: [[u32; 3]; 4] = [[15, 40, 60]; 4];

fn controls(t: u32, [place, take, replace]: [u32; 3], cross: Option<u32>) -> Input {
    let keys = if cross
        .is_some_and(|first| (first..first + 6).contains(&t) || (place..place + 4).contains(&t))
    {
        CIRCLE | R
    } else if t == 6 {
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

fn check(g: &Game, applied: [u32; 4], offset: i32) {
    let cells = [[6, 81, 5], [8, 83, 5], [10, 83, 5], [12, 83, 5]];
    let mut edited = 45;
    for (mut p, count) in cells.into_iter().zip(applied) {
        p[0] += offset;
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
fn build(g: &mut Game, plan: [[u32; 3]; 4], samples: &[u32], same: bool, cross: Option<[u32; 4]>) {
    let mut host = Host::default();
    let mut clients: [Client; SEATS] = Default::default();
    let mut views: Vec<_> = (0..SEATS).map(|_| Game::new(g.terrain)).collect();
    if let Some(times) = cross {
        assert!(!same);
        for (t, row) in times.into_iter().zip(plan) {
            assert!(t > 8 && t + 18 < row[0]);
        }
    }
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
            let pad = controls(tick, row, cross.map(|r| r[id + 1]));
            let b = host.reply(g, id, &c.request(pad)).unwrap();
            assert!(c.accept(&mut views[id], &b).unwrap());
        }
        if same && tick == stage[0] - 1 {
            assert!(views.iter().all(|v| v.hit == g.hit));
            assert_eq!(g.hit.unwrap().cell, [6, 81, 4]);
        }
        let input = controls(tick, plan[0], cross.map(|r| r[0]));
        let expected = plan.iter().enumerate().fold(0, |mask, (seat, row)| {
            mask | (u8::from(row.contains(&tick) || cross.is_some_and(|r| r[seat] == tick)) << seat)
        });
        assert_eq!(host.building_presses(g, input), expected);
        let yaw = host.building_yaws(g);
        host.tick(g, input);
        if cross.is_some() && expected != 0 {
            for (i, after) in host.building_yaws(g).into_iter().enumerate() {
                if expected & (1 << i) != 0 {
                    assert_eq!(after > yaw[i], tick <= plan[i][0]);
                }
            }
        }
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
            check(g, applied, i32::from(cross.is_some()));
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

// Three holds per builder. Replay the measured start and duration of each
// movement, never the resulting edits. The reference must place two layers,
// remove both, then replace both with a different material.
fn stride_wall() -> Game {
    let mut g = edge();
    g.player.pos[0] = 6.19;
    g
}

fn stride_pad(t: u32, holds: [u32; 6]) -> Input {
    for (which, pair) in holds.chunks_exact(2).enumerate() {
        if (pair[0]..pair[0] + pair[1]).contains(&t) {
            return if which == 1 {
                Input {
                    keys: farcraft::input::SQUARE | L,
                    x: 0,
                    y: 36,
                }
            } else {
                Input {
                    keys: CIRCLE | R,
                    x: 0,
                    y: -36,
                }
            };
        }
    }
    Input {
        keys: if t == 6 {
            DOWN
        } else if t == holds[4] - 10 {
            RIGHT
        } else {
            0
        },
        ..Default::default()
    }
}

fn stride(g: &mut Game, plan: [[u32; 6]; 4], samples: &[u32]) {
    let mut host = Host::default();
    let mut clients: [Client; SEATS] = Default::default();
    let mut views: Vec<_> = (0..SEATS).map(|_| Game::new(g.terrain)).collect();
    let end = samples.last().copied().unwrap_or(150);
    for row in plan {
        assert!(row[0] > 8 && row[0] + row[1] + 11 < row[2] && row[2] + row[3] + 11 < row[4]);
        assert!(row[4] + row[5] < end && end <= 5400);
        assert!([row[1], row[3], row[5]]
            .iter()
            .all(|v| (12..=22).contains(v)));
    }
    for t in 1..=end {
        for (id, c) in clients.iter_mut().enumerate() {
            let b = host
                .reply(g, id, &c.request(stride_pad(t, plan[id + 1])))
                .unwrap();
            assert!(c.accept(&mut views[id], &b).unwrap());
        }
        host.tick(g, stride_pad(t, plan[0]));
        let expected = plan.map(|row| {
            row.chunks_exact(2)
                .map(|h| u32::from(t >= h[0]) + u32::from(t >= h[0] + 11))
                .sum::<u32>()
        });
        assert_eq!(host.building_counts(g), expected, "at tick {t}");
        let mut total = 45;
        for (seat, n) in expected.into_iter().enumerate() {
            let x = 6 + seat as i32 * 2;
            let y = if seat == 0 { 81 } else { 83 };
            let layers = match n {
                0 | 4 => [0, 0],
                1 | 3 => [10, 0],
                2 => [10, 10],
                5 => [1, 0],
                6 => [1, 1],
                _ => unreachable!(),
            };
            for (z, kind) in [5, 6].into_iter().zip(layers) {
                assert_eq!(g.block([x, y, z]), kind, "at tick {t}, seat {seat}, z {z}");
                total += usize::from(kind != 0);
            }
        }
        assert_eq!(g.edits.0.len(), total);
        if samples.binary_search(&t).is_ok() {
            trace::print_world(g);
        }
    }
    for v in views {
        assert_eq!(g.edits, v.edits);
    }
}

#[test]
fn four_moving_builders_hold_for_two_layers() {
    stride(&mut stride_wall(), [[18, 18, 60, 18, 110, 18]; 4], &[]);
    stride(
        &mut stride_wall(),
        [
            [18, 18, 60, 18, 110, 18],
            [20, 16, 62, 18, 112, 19],
            [21, 18, 63, 17, 113, 16],
            [19, 17, 64, 19, 114, 18],
        ],
        &[],
    );
}

fn main() {
    let mut args: Vec<_> = std::env::args().collect();
    if args.get(1).is_some_and(|s| s == "--stride") {
        let mut g = stride_wall();
        if args[2] == "--world-trace" {
            let plan = core::array::from_fn(|id| {
                args[3 + id]
                    .split(',')
                    .map(|n| n.parse().unwrap())
                    .collect::<Vec<u32>>()
                    .try_into()
                    .unwrap()
            });
            let samples: Vec<u32> = args[7..].iter().map(|t| t.parse().unwrap()).collect();
            stride(&mut g, plan, &samples);
        } else {
            std::fs::write(&args[2], save::encode(&g, 1)).unwrap();
        }
        return;
    }
    let same = args.get(1).is_some_and(|s| s == "--same");
    let turn = args.get(1).is_some_and(|s| s == "--turn");
    if same || turn {
        args.remove(1);
    }
    let mut g = if same {
        crowded()
    } else if turn {
        edge()
    } else {
        wall()
    };
    match args.get(1).map(String::as_str) {
        Some("--world-trace") => {
            let mut plan = UNISON;
            let mut turns = [0; 4];
            for (id, (row, raw)) in plan.iter_mut().zip(&args[2..6]).enumerate() {
                let mut fields: Vec<u32> = raw.split(',').map(|n| n.parse().unwrap()).collect();
                if turn {
                    turns[id] = fields.remove(0);
                }
                *row = fields.try_into().unwrap();
            }
            let samples: Vec<u32> = args[6..].iter().map(|t| t.parse().unwrap()).collect();
            build(&mut g, plan, &samples, same, turn.then_some(turns));
        }
        Some(file) => std::fs::write(file, save::encode(&g, 1)).unwrap(),
        None => build(
            &mut g,
            if turn { [[40, 60, 80]; 4] } else { UNISON },
            &[],
            same,
            turn.then_some([15; 4]),
        ),
    }
}

#[test]
fn simultaneous_build_remove_and_replace() {
    build(&mut wall(), UNISON, &[], false, None);
    build(
        &mut wall(),
        [[15, 40, 60], [16, 44, 63], [17, 44, 62], [17, 41, 61]],
        &[],
        false,
        None,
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
    build(&mut crowded(), UNISON, &[], true, None);
    build(
        &mut crowded(),
        [[15, 40, 60], [15, 42, 61], [17, 43, 62], [21, 45, 64]],
        &[],
        true,
        None,
    );
}

#[test]
fn moving_aim_requires_the_new_face_before_building() {
    build(&mut edge(), [[40, 60, 80]; 4], &[], false, Some([15; 4]));
    build(
        &mut edge(),
        [[40, 60, 80], [41, 61, 81], [44, 62, 82], [42, 60, 83]],
        &[],
        false,
        Some([15, 16, 16, 18]),
    );
}
