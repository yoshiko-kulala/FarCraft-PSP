//! Empty one of the three full outputs using the same UP press as in the game.
use super::*;
use farcraft::{farm::HarvestState, input::UP, inventory::MAX_STACK};

const BINS: [[i32; 3]; 3] = [[5, 82, 12], [21, 82, 12], [37, 82, 12]];

fn stock(g: &Game) -> [u16; 3] {
    BINS.map(|p| {
        let n = g.sim.node(p).unwrap();
        assert_eq!(n.kind, CHEST);
        assert!(n.count == 0 || n.item == 12);
        n.count
    })
}

pub(super) fn full(i: usize) -> Game {
    let mut g = start_lines(&[0, 16, 32]);
    // No stock injection. All three producers have to stop on their own.
    advance(&mut g, 4 * 3600);
    g.player.base = [i as i32, 0];
    g.player.pos = [5.5, 82., 15.5];
    g.player.yaw = 0.;
    g.player.pitch = -0.35;
    g.building = true;
    advance(&mut g, 6);
    assert_eq!(g.hit.map(|h| h.cell), Some(BINS[i]));
    assert_eq!(stock(&g), [MAX_STACK; 3]);
    assert_eq!(g.bag.count(12), 0);
    assert_eq!(g.total(12), 3000);
    g
}

fn operate(g: &mut Game, i: usize, ticks: u32) {
    assert!((690..=750).contains(&ticks));
    let start = chests(g);
    let mut middle = 0;
    let [x, y, z] = BINS[i];
    let rock = [x - 1, y, z - 2];
    let mut harvested = 0;
    for t in 0..ticks {
        if t == 63 {
            assert_eq!(g.hit.map(|h| h.cell), Some(BINS[i]));
            assert_eq!(stock(g), [MAX_STACK; 3]);
        }
        // Hold UP for several simulation steps, then try again with the bag full.
        let keys = if (63..81).contains(&t) || (303..309).contains(&t) {
            UP
        } else {
            0
        };
        let stone = g.block(rock) == 12;
        g.tick(Input {
            keys,
            ..Input::default()
        });
        if t == 63 {
            assert_eq!(stock(g)[i], 0);
            assert_eq!(g.total(12), 3000);
        }
        if t >= 63 {
            assert_eq!(g.bag.count(12), MAX_STACK);
        }
        if t == 303 {
            assert_eq!(stock(g)[i], middle);
        }
        if t == 302 {
            middle = stock(g)[i];
            assert!(middle > 0 && middle < MAX_STACK);
        }
        if t % 6 == 5 {
            harvested += usize::from(stone && g.block(rock) == 0);
            assert_eq!(g.total(12), 3000 + harvested);
            for (j, [x, y, z]) in BINS.into_iter().enumerate() {
                if j == i {
                    continue;
                }
                let port = g.sim.node([x - 1, y, z]).unwrap();
                assert_eq!((port.kind, port.item, port.count), (INTAKE, 12, 1));
                assert_eq!(g.sim.node([x, y, z]).unwrap().count, MAX_STACK);
            }
        }
    }
    let after = stock(g);
    assert!(after[i] > middle && after[i] < MAX_STACK);
    assert!(harvested > 0);
    let port = g.sim.node([x - 1, y, z]).unwrap();
    let stored = usize::from(MAX_STACK) * 3 + 2 + usize::from(after[i]) + usize::from(port.count);
    let travelling = g
        .sim
        .active(g.player.base)
        .filter(|n| n.kind == DROP && n.item == 12)
        .map(|n| n.count as usize)
        .sum::<usize>();
    assert_eq!(g.total(12), stored + travelling);
    assert_eq!(g.total(7), 240);
    let end = chests(g);
    assert!(end.iter().zip(start).all(|(&a, b)| a > b));
    assert!(!g.sim.blocked && g.sim.deferred == 0);
    println!(
        "bin {i} at {ticks} ticks, 999 -> 0 -> {middle} -> {}, bins {after:?}, basalt {} (+{harvested}), plume {start:?} -> {end:?}",
        after[i], g.total(12)
    );
}

pub(super) fn replay(args: &[String]) {
    let i = args[0].parse().unwrap();
    let mut g = full(i);
    let bytes = save::encode(&g, 1);
    if let Some(out) = args.get(2) {
        assert_eq!(std::fs::read(&args[1]).unwrap(), bytes);
        let saved = std::fs::read(out).unwrap();
        let state = save::decode(&saved).unwrap();
        assert_eq!(state.sequence, 2);
        let dt = state.ticks - g.ticks;
        operate(&mut g, i, dt);
        assert!(save::encode(&g, 2) == saved);
        println!("unload {i} {dt} ticks exact, {} bytes", saved.len());
    } else {
        std::fs::write(&args[1], bytes).unwrap();
    }
}

#[test]
fn resume_only_the_aimed_line_with_the_up_button() {
    for i in 0..3 {
        let mut g = full(i);
        let data = save::encode(&g, 1);
        save::decode(&data).unwrap().restore(&mut g);
        g.paused = false;
        operate(&mut g, i, 720);
    }
}

fn inspect(case: &str) -> (Game, [i32; 3], HarvestState) {
    use HarvestState::*;
    let mut g = if case == "crop" || case == "run" {
        cutters()
    } else {
        full(1)
    };
    g.player.base = [1, 0];
    g.player.pos = [1.5, 84.5, 11.5];
    g.player.yaw = std::f32::consts::FRAC_PI_2;
    g.player.pitch = -0.87;
    g.building = true;
    let mut cell = [20, 82, 11];
    let want = match case {
        "jam" => IntakeBusy,
        "block" => {
            assert!(g.modify([20, 83, 12], 3));
            Blocked
        }
        "off" => {
            assert!(g.interact([21, 82, 11]));
            NoPower
        }
        "crop" => {
            g.player.base = [0, 0];
            g.player.pos = [15.5, 87., 9.5];
            g.player.yaw = 0.;
            g.player.pitch = -0.8;
            cell = [15, 85, 6];
            Waiting
        }
        "run" => Ready,
        _ => panic!("unknown harvester case"),
    };
    advance(&mut g, 12);
    if case == "run" {
        for _ in 0..12 {
            if g.harvester(cell).unwrap().state == Ready {
                break;
            }
            advance(&mut g, 1);
        }
    }
    assert_eq!(g.hit.map(|h| h.cell), Some(cell));
    assert_eq!(g.harvester(cell).unwrap().state, want);
    (g, cell, want)
}

fn observe(g: &mut Game, cell: [i32; 3], want: HarvestState, dt: u32) {
    let before = stock(g);
    let mut ready = 0;
    for _ in 0..dt {
        advance(g, 1);
        assert_eq!(g.hit.map(|h| h.cell), Some(cell));
        let state = g.harvester(cell).unwrap().state;
        if want == HarvestState::Ready {
            assert!(matches!(state, HarvestState::Ready | HarvestState::Waiting));
            ready += usize::from(state == HarvestState::Ready);
        } else {
            assert_eq!(state, want);
        }
    }
    if want == HarvestState::Ready {
        assert!(ready > 0 && ready < dt as usize);
        assert!(stock(g)[1] > before[1]);
    } else if want != HarvestState::Waiting {
        assert_eq!(stock(g), before);
        assert_eq!(g.total(12), 3000);
    }
    assert!(!g.sim.blocked && g.sim.deferred == 0);
    println!(
        "{want:?} ready={ready}/{dt} boxes={:?} stone={:?}",
        chests(g),
        stock(g)
    );
}

pub(super) fn panel(args: &[String]) {
    let (mut g, cell, want) = inspect(&args[0]);
    let bytes = save::encode(&g, 1);
    if let Some(out) = args.get(2) {
        assert_eq!(std::fs::read(&args[1]).unwrap(), bytes);
        let saved = std::fs::read(out).unwrap();
        let state = save::decode(&saved).unwrap();
        assert_eq!(state.sequence, 2);
        let dt = state.ticks - g.ticks;
        assert!((240..=300).contains(&dt));
        observe(&mut g, cell, want, dt);
        assert!(save::encode(&g, 2) == saved);
        println!(
            "machine {} {dt} ticks exact, {} bytes",
            args[0],
            saved.len()
        );
    } else {
        std::fs::write(&args[1], bytes).unwrap();
    }
}

#[test]
fn inspect_equipment_at_a_working_tower() {
    for case in ["jam", "off", "block", "crop", "run"] {
        let (mut g, cell, want) = inspect(case);
        let bytes = save::encode(&g, 1);
        save::decode(&bytes).unwrap().restore(&mut g);
        g.paused = false;
        observe(&mut g, cell, want, 300);
    }
}

// A timed trial can end between physics steps. Check every allowed
// ending tick and sample both falling paths at several display rates.
#[test]
fn short_recovery_keeps_both_floors_running_at_slow_swap_rates() {
    let save = save::encode(&full(1), 1);
    for stride in 1..=5 {
        let mut g = Game::new(Terrain::islands(7));
        save::decode(&save).unwrap().restore(&mut g);
        g.paused = false;
        let first = chests(&g);
        let mut falls = 0;
        for t in 0..240 {
            g.tick(farcraft::benchmark::tower_unload(t));
            if (t + 1) % stride == 0 {
                for b in g.sim.active(g.player.base) {
                    if b.kind == KEEL && b.fall > 0 && b.cell[0] == 7 {
                        falls |= match b.cell[2] {
                            0 => 1,
                            5 => 2,
                            _ => 0,
                        };
                    }
                }
            }
            if t == 63 {
                assert_eq!(stock(&g), [999, 0, 999]);
                assert_eq!(g.total(12), 3000);
            }
            if t + 1 >= 192 {
                assert_eq!(falls, 3);
                assert!(chests(&g).iter().zip(first).all(|(&a, b)| a > b));
                assert_eq!(g.bag.count(12), MAX_STACK);
                let [left, middle, right] = stock(&g);
                assert_eq!((left, right), (999, 999));
                assert!((1..999).contains(&middle));
                assert!((3001..=3020).contains(&g.total(12)));
                if t == 191 || t == 239 {
                    println!(
                        "stride={stride} dt={} bins={:?} total={} plume={first:?}->{:?}",
                        t + 1,
                        stock(&g),
                        g.total(12),
                        chests(&g)
                    );
                }
            }
        }
    }
}

// A prepared survival position on the rim of the middle generator.
// Look through an intermittent basalt block to the water underneath it.
fn quarry() -> Game {
    let mut g = full(1);
    g.tick(Input {
        keys: UP,
        ..Input::default()
    });
    assert_eq!(g.bag.count(12), MAX_STACK);
    g.bag.creative = false;
    g.player.switch(Mode::Walk);
    g.player.pos = [4.5, 83., 9.5];
    g.player.yaw = std::f32::consts::PI;
    g.player.pitch = -1.1;
    advance(&mut g, 89);
    assert!(g.player.grounded);
    assert!(stock(&g)[1] > 0);
    g
}

fn mine(g: &mut Game, ticks: u32) {
    let before = (g.edit_count, g.life.wear, stock(g)[1]);
    let mut transitions = 0;
    for t in 0..ticks {
        let rock = [20, 82, 10];
        let previous = g.block(rock);
        g.tick(Input {
            keys: if (42..240).contains(&t) {
                farcraft::input::L
            } else {
                0
            },
            ..Input::default()
        });
        // The PPSSPP trace uses this phase to identify the mesh on
        // frames skipped by the 30 Hz screenshot sampler.
        assert_eq!(g.block(rock), if g.ticks / 6 % 2 == 0 { 0 } else { 12 });
        let target = match g.block(rock) {
            0 => [20, 81, 10],
            12 => rock,
            other => panic!("unexpected generator output {other}"),
        };
        assert_eq!(g.hit.map(|h| h.cell), Some(target), "tick {}", g.ticks);
        if previous != g.block(rock) {
            transitions += 1;
            assert!(g.mining.is_none());
        } else if (42..240).contains(&t) {
            assert_eq!(g.mining.is_some(), target != rock);
        }
        assert_eq!(g.digging(), (42..240).contains(&t));
    }
    assert!(transitions >= 40);
    assert_eq!((g.edit_count, g.life.wear), (before.0, before.1));
    assert!(stock(g)[1] > before.2);
    assert!(!g.sim.blocked && g.sim.deferred == 0);
    println!(
        "quarry {ticks} ticks, {transitions} switches, bins {:?}",
        stock(g)
    );
}

fn place(g: &mut Game, ticks: u32, phase: u32) {
    use farcraft::input::{L, LEFT, R};
    let rock = [20, 82, 10];
    let cap = [20, 83, 10];
    let on_top = phase >= 6;
    let target = if on_top { cap } else { rock };
    let initial = g.total(12);
    let edits = g.edit_count;
    let when = 60 + phase;
    let mut made = 0;
    for t in 0..ticks {
        if t == when {
            let hit = g.hit.unwrap();
            assert_eq!(g.bag.bar[g.material], 12);
            assert_eq!(hit.adjacent, target);
            assert_eq!(g.placement(hit, 12), Placement::Block(target));
        }
        let previous = g.block(rock);
        let keys = match t {
            20..26 => LEFT,
            168..216 => L,
            _ if (when..when + 6).contains(&t) => R,
            _ => 0,
        };
        g.tick(Input {
            keys,
            ..Input::default()
        });
        if t == when {
            assert_eq!(g.edit_count, edits + 1);
            assert_eq!(g.bag.count(12), MAX_STACK - 1);
            assert_eq!(g.block(target), 12);
        }
        if previous == 0 && g.block(rock) == 12 && !(t == when && !on_top) {
            made += 1;
        }
        // Count the loose and installed blocks separately. A cutter can
        // take the player's block, in which case it belongs to the line.
        let installed = [rock, cap].iter().filter(|&&p| g.block(p) == 12).count();
        assert_eq!(g.total(12) + installed, initial + made, "tick {}", g.ticks);
        assert_eq!(g.block([20, 81, 10]), farcraft::fluid::STREAM);
        if on_top && (when..212).contains(&t) {
            assert_eq!(g.hit.unwrap().cell, cap);
        }
    }
    assert_eq!(g.edit_count, edits + 1 + u32::from(on_top));
    assert_eq!(g.bag.count(12), MAX_STACK - u16::from(!on_top));
    assert_eq!(g.block(cap), 0);
    assert!(made > 0 && !g.sim.blocked && g.sim.deferred == 0);
    println!(
        "placed at {target:?}, mined={on_top}, produced={made}, bins {:?}",
        stock(g)
    );
}

#[test]
fn placing_at_every_phase_keeps_the_preview_and_accounts_for_each_block() {
    let mut g = quarry();
    let bytes = save::encode(&g, 1);
    for phase in 0..12 {
        save::decode(&bytes).unwrap().restore(&mut g);
        g.paused = false;
        place(&mut g, 275, phase);
        let saved = save::encode(&g, 2);
        save::decode(&saved).unwrap().restore(&mut g);
        assert!(save::encode(&g, 2) == saved);
    }
}

pub(super) fn quarry_save(args: &[String]) {
    let mut g = quarry();
    let bytes = save::encode(&g, 1);
    if let Some(out) = args.get(1) {
        assert_eq!(std::fs::read(&args[0]).unwrap(), bytes);
        let saved = std::fs::read(out).unwrap();
        let state = save::decode(&saved).unwrap();
        let dt = state.ticks - g.ticks;
        assert!((260..=290).contains(&dt));
        save::decode(&bytes).unwrap().restore(&mut g);
        g.paused = false;
        match args.get(2).map(String::as_str) {
            None => mine(&mut g, dt),
            Some("gap") => place(&mut g, dt, 3),
            Some("top") => place(&mut g, dt, 9),
            _ => panic!("unknown quarry input"),
        }
        assert!(save::encode(&g, 2) == saved);
        println!("quarry exact, {} bytes", saved.len());
    } else {
        save::decode(&bytes).unwrap();
        std::fs::write(&args[0], bytes).unwrap();
    }
}

#[test]
fn aim_and_progress_follow_the_working_generator() {
    let mut g = quarry();
    let bytes = save::encode(&g, 1);
    save::decode(&bytes).unwrap().restore(&mut g);
    g.paused = false;
    mine(&mut g, 276);
}

#[cfg(all(feature = "lava-bounds", feature = "mesh-bank"))]
#[test]
fn reuse_only_matching_lit_quarry_chunks_and_cancel_when_the_feed_changes() {
    use farcraft::stream::{Stream, DETAIL_LIMIT};
    let mut g = quarry();
    save::decode(&save::encode(&g, 1)).unwrap().restore(&mut g);
    g.paused = false;
    let center = g.player.base;
    let focus = |s: &mut Stream| s.focus(center, [0., 1.], [0.; 2]);
    let fresh = |g: &Game| {
        let mut s = Stream::new(g.terrain, 1, DETAIL_LIMIT);
        focus(&mut s);
        s.preload_batch(&g.edits, usize::MAX, |_, _| {});
        s
    };
    let schedule = |s: &mut Stream, g: &mut Game| {
        for (k, mask) in g.pending.drain(..) {
            s.dirty_sections(k, mask);
        }
        focus(s);
    };
    let check = |s: &Stream, g: &Game| {
        assert_eq!((s.pending(), s.stats.rejected), (0, 0));
        assert!(s.stats.peak <= DETAIL_LIMIT);
        for (a, b) in s.slots.iter().zip(fresh(g).slots) {
            assert_eq!(a.key, b.key);
            assert_eq!(a.rim, b.rim);
            assert!(
                a.mesh.vertices == b.mesh.vertices,
                "stale vertex in {:?}",
                a.key
            );
        }
    };
    let mut s = fresh(&g);
    assert_eq!(s.history_bytes(), 0);
    for change in 0..6 {
        advance(&mut g, 6);
        assert_eq!(g.pending.len(), 3);
        schedule(&mut s, &mut g);
        for left in (1..=3).rev() {
            assert_eq!(s.pending(), left);
            let reuse = change >= 2;
            assert_eq!(s.next_is_retired(&g.edits), reuse);
            let hits = s.stats.recalled;
            for _ in 0..8 {
                if s.step_with(&g.edits).is_some() {
                    break;
                }
            }
            assert_eq!(s.stats.recalled - hits, u32::from(reuse));
        }
        check(&s, &g);
    }
    assert_eq!(s.stats.recalled, 12);
    assert!(s.history_bytes() > 0);

    // Remove the source after an exact match has been prepared, while
    // the previous frame can still be reading all nine resident meshes.
    advance(&mut g, 6);
    schedule(&mut s, &mut g);
    assert!(s.next_is_retired(&g.edits));
    let resident = |s: &Stream| {
        s.slots
            .iter()
            .map(|v| v.mesh.vertices.as_ptr())
            .collect::<Vec<_>>()
    };
    let old = resident(&s);
    s.prepare(&g.edits, None);
    assert!(s.ready());
    let source = [21, 82, 10];
    assert_eq!(g.block(source), 17);
    assert!(g.modify(source, 0));
    schedule(&mut s, &mut g);
    assert_eq!(s.publish(&g.edits), None);
    assert_eq!(resident(&s), old);
    assert!(!s.next_is_retired(&g.edits));
    s.preload_batch(&g.edits, usize::MAX, |_, _| {});
    assert_eq!(s.stats.recalled, 12);
    check(&s, &g);
    for cell in [[17, 82, 10], source] {
        assert!(g.modify(cell, if cell == source { 17 } else { 0 }));
        schedule(&mut s, &mut g);
        s.preload_batch(&g.edits, usize::MAX, |_, _| {});
        check(&s, &g);
    }
}
