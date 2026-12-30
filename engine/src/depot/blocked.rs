use super::*;
use crate::{pulse::LEVER, save, terrain::Terrain};

const LINE: Cell = [-1, 80, 8];
const OUT: Cell = [0, 80, 8];

fn advance(g: &mut Game, steps: usize) {
    for _ in 0..steps {
        g.dynamics();
    }
}

fn stopped(g: &mut Game) {
    advance(g, 4);
    let seq = g.sim.sequence;
    advance(g, 30);
    assert_eq!(g.sim.sequence, seq);
    assert_eq!(g.sim.node(LINE).unwrap().order, 0);
}

#[test]
fn one_empty_slot_wakes_the_correct_feeder_across_a_sleeping_seam() {
    for kind in [INTAKE, PIPE, FILTER] {
        let mut g = Game::new(Terrain::islands(7));
        g.bag.facing = 1;
        g.bag.bar[0] = 12;
        assert!(g.modify(LINE, kind));
        if kind == FILTER {
            assert!(g.interact(LINE));
        }
        assert!(g.modify(OUT, CHEST));
        assert!(g.deposit(OUT, 12, MAX_STACK));
        assert!(g.deposit(LINE, 12, 3));
        stopped(&mut g);
        save::decode(&save::encode(&g, 1)).unwrap().restore(&mut g);
        g.player.base = [2, 0];
        g.consume(OUT, 1);
        assert_eq!(g.sim.node(OUT).unwrap().signal, 15);
        advance(&mut g, 20);
        assert_eq!(g.sim.node(LINE).unwrap().count, 3);
        g.player.base = [0, 0];
        advance(&mut g, 1);
        assert_eq!(g.sim.node(OUT).unwrap().count, MAX_STACK);
        assert_eq!(g.sim.node(LINE).unwrap().count, 2);
        stopped(&mut g);
    }
}

#[test]
fn a_filter_reacts_to_player_settings_and_waits_for_the_selected_stack() {
    let mut g = Game::new(Terrain::islands(7));
    g.bag.facing = 1;
    g.bag.bar[0] = 12;
    let side = [-1, 80, 9];
    for (p, id) in [(LINE, FILTER), (OUT, INTAKE), (side, CHEST)] {
        assert!(g.modify(p, id));
    }
    assert!(g.deposit(LINE, 12, 3));
    assert!(g.deposit(side, 11, 1));
    assert!(g.deposit(OUT, 10, 2));
    stopped(&mut g);
    assert!(g.interact(LINE));
    stopped(&mut g);
    g.consume(side, 1);
    advance(&mut g, 2);
    assert_eq!(g.sim.node(LINE).unwrap().count, 3);
    g.consume(OUT, 1);
    stopped(&mut g);
    g.consume(OUT, 1);
    advance(&mut g, 4);
    assert_eq!(g.sim.node(OUT).unwrap().count, 3);
    assert_eq!(g.total(12), 3);
    assert!(g.deposit(LINE, 13, 2));
    advance(&mut g, 3);
    assert_eq!(g.sim.node(side).unwrap().count, 2);
}

#[test]
fn receiver_placement_and_reconfiguration_resume_a_blocked_route() {
    let mut g = Game::new(Terrain::islands(7));
    g.bag.facing = 1;
    g.bag.bar[0] = 12;
    assert!(g.modify(LINE, FILTER));
    assert!(g.deposit(LINE, 12, 2));
    assert!(g.modify(OUT, CHEST));
    stopped(&mut g);
    assert!(g.interact(LINE));
    advance(&mut g, 2);
    assert_eq!(g.sim.node(OUT).unwrap().count, 2);
    let side = [-1, 80, 9];
    assert!(g.deposit(LINE, 10, 1));
    stopped(&mut g);
    assert!(g.modify(side, CHEST));
    advance(&mut g, 1);
    assert_eq!(g.sim.node(side).unwrap().count, 1);
}

#[test]
fn an_ejector_wakes_for_power_or_an_opening() {
    let mut g = Game::new(Terrain::islands(7));
    g.bag.facing = 1;
    let lever = [-1, 80, 7];
    assert!(g.modify(LINE, EJECT));
    assert!(g.modify(lever, LEVER));
    assert!(g.modify(below(OUT), 3));
    assert!(g.deposit(LINE, 10, 3));
    stopped(&mut g);
    assert!(g.modify(OUT, 3));
    assert!(g.interact(lever));
    stopped(&mut g);
    assert!(g.modify(OUT, 0));
    advance(&mut g, 4);
    assert_eq!(g.total(10), 3);
    assert_eq!(g.sim.node(LINE).unwrap().count, 0);
    assert_eq!(g.sim.bodies, 1);
}

#[test]
fn powered_ejector_retries_when_a_distant_slot_is_released() {
    let mut g = Game::new(Terrain::islands(7));
    g.bag.facing = 1;
    g.player.pos = [6.5, 81., 8.5];
    let lever = [-1, 80, 7];
    assert!(g.modify(LINE, EJECT));
    assert!(g.modify(below(OUT), 3));
    assert!(g.modify(lever, LEVER));
    assert!(g.interact(lever));
    advance(&mut g, 3);
    for x in 0..MAX_BODIES as i32 - 1 {
        assert!(g.drop_stack([256 + x, 89, 2], 12, 1));
    }
    assert!(g.drop_stack([6, 81, 8], 13, 1));
    assert!(g.deposit(LINE, 10, 1));
    advance(&mut g, 1);
    // The player only picks up the final body after the ejector ran.
    assert_eq!(g.bag.count(13), 1);
    assert_eq!(g.sim.bodies, MAX_BODIES - 1);
    assert_eq!(g.sim.node(LINE).unwrap().count, 1);
    assert_ne!(g.sim.node(LINE).unwrap().order, 0);
    advance(&mut g, 2);
    assert_eq!(g.sim.bodies, MAX_BODIES);
    assert_eq!(g.sim.node(LINE).unwrap().count, 0);
    assert_eq!(g.total(10), 1);
}

#[test]
fn two_feeders_compete_for_the_last_slot_and_resume_after_another_removal() {
    let mut g = Game::new(Terrain::islands(7));
    let other = [1, 80, 8];
    assert!(g.modify(OUT, CHEST));
    assert!(g.deposit(OUT, 10, MAX_STACK));
    for (pos, face) in [(LINE, 1), (other, 3)] {
        g.bag.facing = face;
        assert!(g.modify(pos, INTAKE));
        assert!(g.deposit(pos, 10, 1));
    }
    stopped(&mut g);
    g.consume(OUT, 1);
    advance(&mut g, 3);
    assert_eq!(g.sim.node(OUT).unwrap().count, MAX_STACK);
    assert_eq!(g.total(10), 1000);
    let before = save::encode(&g, 1);
    save::decode(&before).unwrap().restore(&mut g);
    g.consume(OUT, 1);
    advance(&mut g, 2);
    assert_eq!(g.sim.node(OUT).unwrap().count, MAX_STACK);
    assert_eq!(g.total(10), 999);
}
