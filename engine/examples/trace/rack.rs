//! A balcony facing three working basalt lines. The player can reach all
//! three chests by looking up without changing the simulation radius.
use super::*;
use farcraft::{
    input::{CIRCLE, CROSS, L, R, SELECT, TRIANGLE},
    inventory::MAX_STACK,
};

const ROWS: [i32; 3] = [79, 82, 85];
const BASALT: u8 = 12;

fn bins(g: &Game) -> [u16; 3] {
    ROWS.map(|y| {
        let n = g.sim.node([21, y, 12]).unwrap();
        assert_eq!(n.kind, CHEST);
        assert!(n.count == 0 || n.item == BASALT);
        n.count
    })
}

fn rack() -> Game {
    let mut g = start_layout(&ROWS.map(|y| (16, y)));
    advance(&mut g, 4 * 3600);
    assert_eq!(bins(&g), [MAX_STACK; 3]);
    for y in ROWS {
        let n = g.sim.node([20, y, 12]).unwrap();
        assert_eq!((n.kind, n.item, n.count), (INTAKE, BASALT, 1));
    }
    assert_eq!(g.total(BASALT), 3000);
    assert!(g.modify([21, 80, 15], 3));
    g.player.base = [1, 0];
    g.player.pos = [5.5, 81., 15.5];
    g.player.yaw = 0.;
    g.player.pitch = -0.83;
    g.player.sensitivity = 2;
    g.player.switch(Mode::Walk);
    g.bag.creative = false;
    g.material = 8;
    assert_eq!(g.bag.bar[g.material], BASALT);
    g.building = true;
    advance(&mut g, 6);
    assert!(g.player.grounded);
    assert_eq!(g.hit.unwrap().cell, [21, ROWS[0], 12]);
    g
}

fn input(keys: u16) -> Input {
    Input {
        keys,
        ..Input::default()
    }
}

fn transfer(g: &mut Game, index: usize) {
    let y = ROWS[index];
    assert_eq!(g.hit.map(|h| h.cell), Some([21, y, 12]));
    let before = (g.ticks, g.total(BASALT), g.bag.count(BASALT));
    let button = |g: &mut Game, k| {
        g.tick(input(k));
        g.tick(Input::default());
    };
    button(g, SELECT);
    let panel = g.chest().unwrap();
    assert!(panel.take && panel.count == MAX_STACK);
    let keys: &[u16] = match index {
        0 => &[TRIANGLE, L, L, L, L, L],
        1 => &[R, R, R],
        _ => &[TRIANGLE],
    };
    for &key in keys {
        button(g, key);
    }
    let n = [949, 31, 19][index];
    assert_eq!(g.chest().unwrap().amount, n);
    button(g, CROSS);
    assert_eq!(g.chest().unwrap().moved(), Some((BASALT, n)));
    assert_eq!(bins(g)[index], MAX_STACK - n);
    assert_eq!(g.bag.count(BASALT), before.2 + n);
    assert_eq!((g.ticks, g.total(BASALT)), (before.0, before.1));
    g.tick(input(CIRCLE));
    assert!(!g.panel && g.ticks == before.0);
}

fn play(g: &mut Game, ticks: u32, count: usize, reload: bool) {
    let begin = chests(g);
    let mut first = None;
    let mut removed = [0; 3];
    for t in 0..ticks {
        let slot = match t {
            63 => Some(0),
            147 => Some(1),
            231 => Some(2),
            _ => None,
        };
        if let Some(i) = slot.filter(|&i| i < count) {
            transfer(g, i);
            if reload {
                let bytes = save::encode(g, 1);
                save::decode(&bytes).unwrap().restore(g);
                g.paused = false;
                assert!(save::encode(g, 1) == bytes);
            }
        }
        let turn = (count > 1 && (81..121).contains(&t)) || (count > 2 && (165..205).contains(&t));
        let prev = ROWS.map(|y| g.block([20, y, 10]));
        g.tick(input(if turn { TRIANGLE } else { 0 }));
        if t == 231 {
            first = Some(bins(g));
        }
        for (i, y) in ROWS.into_iter().enumerate() {
            removed[i] += usize::from(prev[i] == BASALT && g.block([20, y, 10]) == 0);
        }
        assert_eq!(g.total(BASALT), 3000 + removed.iter().sum::<usize>());
        assert!(!g.sim.blocked && g.sim.deferred == 0);
    }
    let then = first.unwrap();
    let now = bins(g);
    for i in 0..3 {
        if i < count {
            assert!(then[i] < now[i] && now[i] < MAX_STACK && removed[i] > 0);
        } else {
            assert_eq!((then[i], now[i], removed[i]), (MAX_STACK, MAX_STACK, 0));
        }
    }
    assert_eq!(g.total(7), 240);
    assert_eq!(g.bag.count(BASALT), if count == 3 { 999 } else { 980 });
    assert!(chests(g).iter().zip(begin).all(|(&b, a)| b > a));
    println!("rack {count} active, {ticks} ticks, {then:?} -> {now:?}, cuts {removed:?}, plumes {begin:?} -> {:?}",chests(g));
}

#[test]
fn open_outputs_from_the_balcony_and_restore_each_withdrawal() {
    let mut g = rack();
    let bytes = save::encode(&g, 1);
    for count in [2, 3] {
        let mut run = |reload| {
            save::decode(&bytes).unwrap().restore(&mut g);
            g.paused = false;
            play(&mut g, 348, count, reload);
            save::encode(&g, 2)
        };
        assert!(run(false) == run(true));
    }
}

#[test]
fn recover_a_full_hour_with_three_restarted_lines() {
    let first = rack();
    let bytes = save::encode(&first, 1);
    let before = chests(&first);
    let run = |restore| {
        let mut g = Game::new(first.terrain);
        let resume = |g: &mut Game, b: &[u8]| {
            save::decode(b).unwrap().restore(g);
            assert!(save::encode(g, 1) == b);
            g.paused = false;
        };
        resume(&mut g, &bytes);
        play(&mut g, 348, 3, restore);
        let mut full = [0; 3];
        let mut last = bins(&g);
        for dt in 349..=216000 {
            g.tick(Input::default());
            if dt % 6 == 0 {
                let counts = bins(&g);
                for i in 0..3 {
                    assert!(counts[i] >= last[i]);
                    if counts[i] == MAX_STACK && full[i] == 0 {
                        full[i] = dt;
                    }
                }
                last = counts;
                assert!(!g.sim.blocked && g.sim.deferred == 0);
            }
            if restore && matches!(dt, 351 | 454 | 507 | 2041 | 11862 | 108000) {
                let b = save::encode(&g, 1);
                resume(&mut g, &b);
            }
        }
        assert!(full[2] > 348 && full[2] < full[1] && full[1] < full[0] && full[0] < 14400);
        assert_eq!(last, [MAX_STACK; 3]);
        assert_eq!(g.bag.count(BASALT), MAX_STACK);
        assert_eq!(g.total(BASALT), 3999);
        assert_eq!(g.total(7), 240);
        assert_eq!(g.life.deaths, 0);
        assert_eq!(g.ticks - first.ticks, 216000);
        let after = chests(&g);
        assert!(after.iter().zip(before).all(|(&n, m)| n - m > 1100));
        let record = save::encode(&g, 2);
        println!("rack hour, restore={restore}, full {full:?}, plume {before:?} -> {after:?}, basalt {}, bytes {}", g.total(BASALT),record.len());
        record
    };
    assert!(run(false) == run(true));
}

pub(super) fn replay(args: &[String]) {
    let mut g = rack();
    let start = save::encode(&g, 1);
    if let Some(path) = args.get(1) {
        assert_eq!(std::fs::read(&args[0]).unwrap(), start);
        let data = std::fs::read(path).unwrap();
        let end = save::decode(&data).unwrap();
        let elapsed = end.ticks - g.ticks;
        assert_eq!(end.sequence, 2);
        println!(
            "got {elapsed} ticks pitch={} bag={} bins={:?}",
            end.player.pitch,
            end.bag.count(12),
            ROWS.map(|y| end.sim.node([21, y, 12]).unwrap().count)
        );
        assert!((336..=360).contains(&elapsed));
        save::decode(&start).unwrap().restore(&mut g);
        g.paused = false;
        play(&mut g, elapsed, 3, false);
        println!("expected pitch={}", g.player.pitch);
        assert!(data == save::encode(&g, 2));
        println!("rack save exact {} bytes", data.len());
    } else {
        std::fs::write(&args[0], start).unwrap();
    }
}
