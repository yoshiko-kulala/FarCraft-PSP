//! One unit of the same input must stay in the rear chest for a full cycle.
use super::{ALLOY, GRAIN, KILN, RATION};
use crate::{
    depot::{container, CHEST},
    dynamics::Node,
    edit::Cell,
    inventory::MAX_STACK,
    play::Game,
    pulse::{ahead, behind},
};

pub const KILN_STEPS: u16 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KilnState {
    MissingChest,
    Empty,
    Unsupported,
    Heating,
    MissingOutput,
    OtherStack,
    Full,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kiln {
    pub face: u8,
    pub input: u8,
    pub count: u16,
    pub product: Option<u8>,
    pub progress: u16,
    pub state: KilnState,
}

fn product(item: u8) -> Option<u8> {
    match item {
        12 | 13 => Some(ALLOY),
        14 => Some(15),
        GRAIN => Some(RATION),
        _ => None,
    }
}

impl Game {
    pub fn kiln(&self, p: Cell) -> Option<Kiln> {
        let n = self.sim.node(p).filter(|n| n.kind == KILN)?;
        let source = self.sim.node(behind(p, n.face)).filter(|a| a.kind == CHEST);
        let (input, count) = source.map_or((0, 0), |a| (a.item, a.count));
        let output = product(input);
        let state = match output {
            None if source.is_none() => KilnState::MissingChest,
            None if count == 0 => KilnState::Empty,
            None => KilnState::Unsupported,
            Some(id) => match self
                .sim
                .node(ahead(p, n.face))
                .filter(|a| container(a.kind))
            {
                None => KilnState::MissingOutput,
                Some(a) if a.item != 0 && a.item != id => KilnState::OtherStack,
                Some(a) if a.count == MAX_STACK => KilnState::Full,
                Some(_) => KilnState::Heating,
            },
        };
        Some(Kiln {
            face: n.face,
            input,
            count,
            product: output,
            progress: if output.is_some() {
                n.age.min(KILN_STEPS - 1)
            } else {
                0
            },
            state,
        })
    }

    pub fn cook(&mut self, p: Cell, n: Node) {
        let src = behind(p, n.face);
        let Some(output) = self
            .sim
            .node(src)
            .filter(|a| a.kind == CHEST && a.count > 0)
            .and_then(|a| product(a.item))
        else {
            if n.age != 0 {
                self.sim.change(p, |k| k.age = 0);
            }
            return;
        };
        if n.age < KILN_STEPS - 1 {
            self.sim.change(p, |k| k.age += 1);
            self.sim.schedule(p, 1);
        } else if self.deposit(ahead(p, n.face), output, 1) {
            self.consume(src, 1);
            self.sim.change(p, |k| k.age = 0);
        }
        // Successful transfers schedule this kiln through stock_signal.
        // Otherwise keep the batch and wait for a stock or block change.
    }
}
#[cfg(test)]
mod tests {
    use crate::{
        depot::{CHEST, PIPE},
        inventory::MAX_STACK,
        life::{ALLOY, GRAIN, KILN},
        play::Game,
        save,
        terrain::Terrain,
    };
    const SRC: [i32; 3] = [-1, 80, 8];
    const OVEN: [i32; 3] = [0, 80, 8];
    const DST: [i32; 3] = [1, 80, 8];
    fn line() -> Game {
        let mut g = Game::new(Terrain::islands(7));
        g.bag.facing = 1;
        for (p, kind) in [(SRC, CHEST), (OVEN, KILN), (DST, CHEST)] {
            assert!(g.modify(p, kind));
        }
        g
    }
    fn run(g: &mut Game, n: usize) {
        for _ in 0..n {
            g.dynamics();
        }
    }
    #[test]
    fn new_input_cannot_inherit_a_finished_batch() {
        let mut g = line();
        assert!(g.deposit(SRC, GRAIN, 4));
        run(&mut g, 10);
        g.consume(SRC, 2);
        assert!(g.deposit(SRC, GRAIN, 1));
        run(&mut g, 9);
        assert_eq!(g.sim.node(OVEN).unwrap().age, 19);
        g.consume(SRC, 3);
        assert!(g.deposit(SRC, 12, 1));
        run(&mut g, 19);
        assert_eq!(g.sim.node(DST).unwrap().count, 0);
        run(&mut g, 1);
        assert_eq!(g.sim.node(DST).unwrap().item, ALLOY);
        assert_eq!(g.sim.node(SRC).unwrap().count, 0);
    }
    #[test]
    fn saturated_output_sleeps_until_a_slot_opens_even_without_a_signal_edge() {
        let mut g = line();
        assert!(g.deposit(SRC, 13, 2));
        assert!(g.deposit(DST, ALLOY, MAX_STACK));
        run(&mut g, 20);
        let n = g.sim.node(OVEN).unwrap();
        assert_eq!((n.age, n.order), (19, 0));
        let seq = g.sim.sequence;
        let world = save::decode(&save::encode(&g, 1)).unwrap();
        world.restore(&mut g);
        run(&mut g, 100);
        assert_eq!(g.sim.sequence, seq);
        assert_eq!(g.sim.node(SRC).unwrap().count, 2);
        g.consume(DST, 1);
        assert_eq!(g.sim.node(DST).unwrap().signal, 15);
        run(&mut g, 1);
        assert_eq!(g.sim.node(SRC).unwrap().count, 1);
        assert_eq!(g.sim.node(DST).unwrap().count, MAX_STACK);
        assert_eq!(g.sim.node(OVEN).unwrap().age, 0);
    }
    #[test]
    fn replacing_a_blocked_receiver_wakes_the_kiln() {
        let mut g = line();
        assert!(g.deposit(SRC, 14, 1));
        assert!(g.deposit(DST, ALLOY, 1));
        run(&mut g, 25);
        assert_eq!(g.sim.node(OVEN).unwrap().order, 0);
        g.consume(DST, 1);
        assert!(g.modify(DST, 0));
        run(&mut g, 5);
        assert_eq!(g.sim.node(OVEN).unwrap().order, 0);
        assert!(g.modify(DST, PIPE));
        run(&mut g, 1);
        assert_eq!(g.sim.node(DST).unwrap().item, 15);
        assert_eq!(g.sim.node(SRC).unwrap().count, 0);
    }
    #[test]
    fn inspection_covers_all_bottlenecks_without_mutation() {
        use super::KilnState::*;
        let mut g = line();
        assert!(g.kiln(SRC).is_none());
        assert_eq!(g.kiln(OVEN).unwrap().state, Empty);
        assert!(g.modify(SRC, 0));
        assert_eq!(g.kiln(OVEN).unwrap().state, MissingChest);
        assert!(g.modify(SRC, CHEST));
        assert!(g.deposit(SRC, 1, 1));
        assert_eq!(g.kiln(OVEN).unwrap().state, Unsupported);
        g.consume(SRC, 1);
        assert!(g.deposit(SRC, GRAIN, 3));
        run(&mut g, 7);
        let bytes = save::encode(&g, 1);
        let k = g.kiln(OVEN).unwrap();
        assert_eq!(
            (k.face, k.input, k.count, k.product, k.progress, k.state),
            (1, GRAIN, 3, Some(super::RATION), 7, Heating)
        );
        assert_eq!(bytes, save::encode(&g, 1));
        assert!(g.deposit(DST, 12, 1));
        assert_eq!(g.kiln(OVEN).unwrap().state, OtherStack);
        g.consume(DST, 1);
        assert!(g.deposit(DST, super::RATION, MAX_STACK));
        assert_eq!(g.kiln(OVEN).unwrap().state, Full);
        g.consume(DST, MAX_STACK);
        assert!(g.modify(DST, 0));
        assert_eq!(g.kiln(OVEN).unwrap().state, MissingOutput);
        assert_eq!(g.kiln(OVEN).unwrap().progress, 7);
    }
    #[test]
    fn sleeping_kiln_receives_cross_chunk_inventory_changes() {
        let mut g = line();
        assert!(g.deposit(SRC, 12, 1));
        run(&mut g, 19);
        g.player.base = [-3, 0]; // Only the rear chest is still active.
        g.consume(SRC, 1);
        assert!(g.deposit(SRC, 13, 1));
        run(&mut g, 30);
        assert_eq!(g.sim.node(OVEN).unwrap().age, 0);
        g.player.base = [0, 0];
        run(&mut g, 19);
        assert_eq!(g.sim.node(DST).unwrap().count, 0);
        run(&mut g, 1);
        assert_eq!(g.sim.node(DST).unwrap().count, 1);
    }
    #[test]
    fn old_empty_chest_cannot_restore_heat_on_refill() {
        let mut g = line();
        run(&mut g, 1);
        g.sim.change(OVEN, |n| n.age = 19);
        save::decode(&save::encode(&g, 1)).unwrap().restore(&mut g);
        assert!(g.deposit(SRC, 12, 1));
        run(&mut g, 1);
        assert_eq!(g.kiln(OVEN).unwrap().progress, 1);
        assert_eq!(g.sim.node(DST).unwrap().count, 0);
    }
}
