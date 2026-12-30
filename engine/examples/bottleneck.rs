//! Crowded survival flume. Only Game::tick moves bodies and creates loot.
use farcraft::{
    depot::{CHEST, INTAKE, PIPE},
    edit::Cell,
    fluid::{STREAM, WATER},
    input::{Input, UP},
    inventory::MAX_STACK,
    life::PLUME,
    play::Game,
    save,
    terrain::Terrain,
    wild::{KEEL, TUFT},
};

const LIP: Cell = [15, 90, 16];
const MOUTH: Cell = [15, 75, 16];
const PORT: Cell = [15, 74, 16];
const LINE: Cell = [16, 74, 16];
const BOX: Cell = [17, 74, 16];
const WAY: [Cell; 4] = [[14, 90, 14], [15, 90, 14], [15, 90, 15], LIP];

fn flume() -> Game {
    let mut g = Game::new(Terrain::islands(7));
    for x in 12..=16 {
        for z in 13..=16 {
            let p = [x, 90, z];
            if p == LIP {
                continue;
            }
            if WAY.contains(&p) || p == [13, 90, 14] {
                assert!(g.modify([x, 89, z], 3));
            } else {
                assert!(g.modify(p, 3));
            }
        }
    }
    for (x, z) in [(14, 16), (16, 16), (15, 15), (15, 17)] {
        assert!(g.modify([x, 75, z], 3));
    }
    for (p, id) in [(PORT, INTAKE), (LINE, PIPE), (BOX, CHEST)] {
        assert!(g.replace(p, id, 1));
        assert!(g.deposit(p, PLUME, MAX_STACK));
    }
    assert!(g.modify([17, 74, 19], 3));
    g.bag.creative = false;
    g.building = true;
    g.player.base = [1, 1];
    g.player.pos = [1.5, 75., 3.5];
    g.player.yaw = 0.;
    g.player.pitch = -0.6;
    g.player.grounded = true;
    assert!(g.modify([13, 90, 14], WATER));
    for _ in 0..180 {
        g.tick(Input::default());
    }
    assert_eq!(g.hit.map(|h| h.cell), Some(BOX));
    for p in WAY.into_iter().chain([MOUTH]) {
        assert_eq!(g.block(p), STREAM);
    }
    assert_eq!(g.current(MOUTH), None);
    g
}

fn crowded(reverse: bool) -> Game {
    let mut g = flume();
    for n in 0..WAY.len() {
        let i = if reverse { WAY.len() - 1 - n } else { n };
        assert!(g.wild(WAY[i], if i % 2 == 0 { KEEL } else { TUFT }));
    }
    g
}

fn fixture(view: &str) -> Game {
    let mut g = crowded(false);
    match view {
        "crowd" => {
            for y in 91..=92 {
                assert!(g.modify([15, y, 13], 3));
            }
            g.player.base = [0, 0];
            g.player.pos = [15.5, 93., 13.5];
            g.player.yaw = core::f32::consts::PI;
            g.player.pitch = -1.12;
        }
        "bottleneck" => {}
        _ => panic!("unknown view"),
    }
    g
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let view = &args[1];
    let g = fixture(view);
    let initial = save::encode(&g, 1);
    let Some(path) = args.get(3) else {
        std::fs::write(&args[2], initial).unwrap();
        return;
    };
    assert_eq!(std::fs::read(&args[2]).unwrap(), initial);
    let bytes = std::fs::read(path).unwrap();
    let result = save::decode(&bytes).unwrap();
    let dt = result.ticks - g.ticks;
    assert_eq!(result.sequence, 2);
    assert!((260..=290).contains(&dt));
    // A normal PBP records the pause tick but not the time of a press.
    let unload = view == "bottleneck";
    let mut matches = Vec::new();
    for start in if unload { 175..=185 } else { 0..=0 } {
        let mut sim = Game::new(g.terrain);
        save::decode(&initial).unwrap().restore(&mut sim);
        sim.paused = false;
        for t in 0..dt {
            sim.tick(Input {
                keys: if unload && (start..start + 6).contains(&t) {
                    UP
                } else {
                    0
                },
                ..Input::default()
            });
        }
        if save::encode(&sim, 2) != bytes {
            continue;
        }
        assert_eq!(sim.total(PLUME), 3001);
        assert!(!sim.sim.blocked);
        if unload {
            assert_eq!(sim.sim.bodies, 0);
            assert!((1..MAX_STACK).contains(&sim.sim.node(BOX).unwrap().count));
        } else {
            assert_eq!(sim.sim.bodies, 1);
            let d = sim.sim.active(sim.player.base).next().unwrap();
            assert_eq!(
                (d.kind, d.cell, d.item, d.count),
                (farcraft::depot::DROP, MOUTH, PLUME, 4)
            );
        }
        assert_eq!(sim.bag.count(PLUME), if unload { MAX_STACK } else { 0 });
        matches.push(start);
    }
    let log = format!(
        "{view} ticks={dt} bytes={} unload={unload} matching offsets={matches:?}",
        bytes.len()
    );
    println!("{log}");
    std::fs::write(&args[4], log).unwrap();
    assert!(!matches.is_empty(), "complete save differs");
}

#[cfg(test)]
mod tests {
    use super::*;
    use farcraft::{depot::DROP, wild::creature};
    #[test]
    fn no_midair_landing_or_escaping_the_current() {
        for rev in [false, true] {
            let mut g = crowded(rev);
            for i in 0..180 {
                g.tick(Input::default());
                let mut living = 0;
                for b in g.sim.active(g.player.base) {
                    if creature(b) {
                        living += 1;
                        let [x, y, z] = b.cell;
                        assert!(
                            WAY.contains(&b.cell) || x == 15 && z == 16 && (75..=90).contains(&y),
                            "tick {i} {b:?}"
                        );
                        assert_eq!(i32::from(b.fall), 90 - y, "tick {i} {b:?}");
                    } else {
                        assert_eq!((b.kind, b.cell), (DROP, MOUTH), "tick {i} {b:?}");
                    }
                }
                assert_eq!(g.total(PLUME) + living, 3001);
            }
            assert_eq!(g.total(PLUME), 3001);
        }
    }

    #[test]
    fn occupied_shaft_holds_the_fall_until_the_visitor_leaves() {
        let mut g = flume();
        assert!(g.wild(LIP, KEEL));
        g.visitors.push([15, 80, 16]);
        for _ in 0..120 {
            g.tick(Input::default());
        }
        let b = *g.sim.active(g.player.base).next().unwrap();
        assert_eq!((b.kind, b.cell, b.fall, b.hp), (KEEL, [15, 82, 16], 8, 10));
        g.visitors.clear();
        for _ in 0..48 {
            g.tick(Input::default());
        }
        let d = *g.sim.active(g.player.base).next().unwrap();
        assert_eq!((d.kind, d.cell, d.item, d.count), (DROP, MOUTH, PLUME, 1));
        assert!(g.occupied(MOUTH), "loose items must still trigger sensors");
    }

    #[test]
    fn horizontal_flow_ends_the_previous_fall_on_a_floor() {
        let mut g = flume();
        assert!(g.wild([14, 95, 14], KEEL));
        for _ in 0..36 {
            g.tick(Input::default());
        }
        let b = *g.sim.active(g.player.base).next().unwrap();
        assert_eq!((b.cell, b.fall, b.hp), (WAY[1], 0, 8));
    }

    #[test]
    fn resume_above_a_full_intake_then_empty_the_chest() {
        let press = |t| Input {
            keys: if (360..366).contains(&t) { UP } else { 0 },
            ..Input::default()
        };
        let mut g = crowded(false);
        let mut snapshots = Vec::new();
        for elapsed in 1..=300 {
            g.tick(press(g.ticks));
            if matches!(elapsed, 102 | 156 | 198) {
                let dropped = g
                    .sim
                    .active(g.player.base)
                    .find(|b| b.kind == DROP)
                    .unwrap();
                assert_eq!(dropped.cell, MOUTH);
                assert_eq!(dropped.count, if elapsed == 102 { 1 } else { 4 });
                assert_eq!(
                    g.bag.count(PLUME),
                    if elapsed == 198 { MAX_STACK } else { 0 }
                );
                snapshots.push(save::encode(&g, 2));
            }
        }
        assert_eq!(g.sim.bodies, 0);
        assert_eq!(g.bag.count(PLUME), MAX_STACK);
        assert_eq!(g.total(PLUME), 3001);
        assert!(g.sim.node(BOX).unwrap().count > 0);
        let expected = save::encode(&g, 3);
        for snapshot in snapshots {
            for intervals in [
                &[16_683][..],
                &[33_367],
                &[66_667],
                &[9_000, 71_000, 110_000],
            ] {
                let mut replay = Game::new(g.terrain);
                save::decode(&snapshot).unwrap().restore(&mut replay);
                assert_eq!(save::encode(&replay, 2), snapshot);
                replay.paused = false;
                let mut remaining = (g.ticks - replay.ticks) * 1_000_000 / 60;
                for dt in intervals.iter().cycle() {
                    let step = remaining.min(*dt);
                    replay.advance(step, press);
                    remaining -= step;
                    if remaining == 0 {
                        break;
                    }
                }
                assert_eq!(replay.ticks, g.ticks);
                assert!(save::encode(&replay, 3) == expected);
            }
        }
    }
}
