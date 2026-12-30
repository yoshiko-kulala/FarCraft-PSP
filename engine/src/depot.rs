//! Atomic stack transfers. A receiver must accept the entire offered quantity.
#[cfg(all(test, not(feature = "poll-depots")))]
mod blocked;
mod chest;
mod sorter;
use crate::{
    dynamics::*,
    edit::Cell,
    inventory::{DIRECTIONS, MAX_STACK},
    play::Game,
    pulse::{ahead, behind},
    rail::{CARGO_CAPACITY, HAUL},
};
pub use chest::{Chest, Transfer};
pub use sorter::{Destination, Sorter};
pub const CHEST: u8 = 40;
pub const INTAKE: u8 = 41;
pub const PIPE: u8 = 42;
pub const EJECT: u8 = 43;
pub const FILTER: u8 = 44;
pub const DROP: u8 = 4;
/// Isolated high-density load and replay fixture. Stacks start above a
/// floor and fall under normal simulation. No forced motion or production.
pub fn yard(g: &mut Game, count: usize, mixed: bool) {
    let animals = if mixed { crate::wild::MAX_WILD } else { 0 };
    assert!((animals..=MAX_BODIES).contains(&count));
    crate::wild::herd(g, animals as i32);
    g.player.pos = [8.5, 91., 15.5];
    g.player.pitch = -0.68;
    for i in 0..count - animals {
        let k = i as i32;
        let p = [k % 16, 83 + k % 4, k / 16 - 4];
        assert!(g.drop_stack(p, (i % 15 + 1) as u8, (i % 3 + 1) as u16));
    }
}

pub fn container(id: u8) -> bool {
    matches!(id, CHEST..=FILTER)
}
fn outlet(n: Node) -> u8 {
    if n.kind == FILTER && n.setting != n.item {
        (n.face + 1) % 4
    } else {
        n.face
    }
}

impl Game {
    pub fn deposit(&mut self, p: Cell, item: u8, count: u16) -> bool {
        let Some(dst) = self.sim.node(p) else {
            return false;
        };
        if !container(dst.kind)
            || item == 0
            || item as usize >= crate::inventory::ITEMS
            || count == 0
            || (dst.item != 0 && dst.item != item)
            || count > MAX_STACK - dst.count
        {
            return false;
        }
        self.sim.change(p, |n| {
            n.item = item;
            n.count += count;
        });
        self.stock_signal(p, dst.count == 0, 0);
        true
    }
    pub fn consume(&mut self, p: Cell, count: u16) {
        self.sim.change(p, |n| {
            n.count -= count;
            if n.count == 0 {
                n.item = 0;
            }
        });
        self.stock_signal(p, false, count);
    }
    fn stock_signal(&mut self, p: Cell, was_empty: bool, removed: u16) {
        if let Some(node) = self.sim.node(p) {
            if node.kind == CHEST {
                let next = (node.count as u32 * 15).div_ceil(MAX_STACK as u32) as u8;
                if node.signal != next {
                    self.sim.change(p, |v| v.signal = next);
                    for d in NEIGHBORS {
                        self.sim.schedule(plus(p, d), 1);
                    }
                }
            }
            self.sim.schedule(p, 1);
            for d in DIRECTIONS {
                let q = plus(p, d);
                let Some(k) = self.sim.node(q) else { continue };
                // A one-item transfer becomes possible when a full stack
                // shrinks or a different stack disappears. Signal strength
                // alone cannot distinguish 998 from 999.
                if !cfg!(feature = "poll-depots")
                    && removed != 0
                    && (node.count == 0 || node.count + removed == MAX_STACK)
                    && matches!(k.kind, PIPE | FILTER | INTAKE)
                    && k.count > 0
                    && (node.count == 0 || node.item == k.item)
                    && ahead(q, outlet(k)) == p
                {
                    self.sim.schedule(q, 1);
                }
                if k.kind == crate::life::KILN {
                    // Clear heat now, even if a player refills the chest before
                    // the next simulation step. Old saves may start empty and hot.
                    if k.age != 0
                        && node.kind == CHEST
                        && (was_empty || node.count == 0)
                        && behind(q, k.face) == p
                    {
                        self.sim.change(q, |v| v.age = 0);
                    }
                    self.sim.schedule(q, 1);
                }
            }
        }
    }
    pub fn stow(&mut self, p: Cell) -> bool {
        let Some(n) = self.sim.node(p) else {
            return false;
        };
        let m = self.bag.bar[self.material];
        if n.kind == FILTER {
            self.sim.change(p, |n| n.setting = m);
            if !cfg!(feature = "poll-depots")
                && n.count > 0
                && (n.setting == n.item) != (m == n.item)
            {
                self.sim.schedule(p, 1);
            }
            return true;
        }
        if n.count != 0 {
            // Guest inventories disappear on leave. Keep the whole stack
            // in the shared world, including its signal and scheduled work.
            if self.visitor || !self.bag.add(n.item, n.count) {
                return false;
            }
            self.consume(p, n.count);
            true
        } else if (self.bag.creative || self.bag.count(m) > 0) && self.deposit(p, m, 1) {
            if !self.bag.creative {
                self.bag.take(m, 1);
            }
            true
        } else {
            false
        }
    }
    fn merge(&mut self, p: Cell, m: u8, q: u16) -> bool {
        let Some(r) = self.sim.regions.get_mut(&chunk(p)) else {
            return false;
        };
        if let Some(b) = r
            .bodies
            .values_mut()
            .find(|b| b.kind == DROP && b.item == m && b.cell == p && b.count <= MAX_STACK - q)
        {
            b.count += q;
            return true;
        }
        false
    }
    pub fn drop_stack(&mut self, p: Cell, item: u8, count: u16) -> bool {
        if item == 0
            || item as usize >= crate::inventory::ITEMS
            || !(1..=MAX_STACK).contains(&count)
            || !valid(p)
        {
            return false;
        }
        self.merge(p, item, count)
            || self.sim.spawn(Body {
                kind: DROP,
                item,
                count,
                cell: p,
                ..Default::default()
            })
    }
    pub(crate) fn dropped(&mut self, b: &mut Body) -> bool {
        let under = below(b.cell);
        if self.sim.node(under).is_some_and(|n| n.kind == INTAKE)
            && self.deposit(under, b.item, b.count)
        {
            return false;
        }
        if self.player.overlaps(b.cell) && self.bag.add(b.item, b.count) {
            return false;
        }
        if self.merge(b.cell, b.item, b.count) {
            return false;
        }
        if let Some(q) = self.current(b.cell).filter(|p| valid(*p)) {
            b.cell = q;
        } else if self.block(under) == 0 || crate::fluid::liquid(self.block(under)) {
            b.cell = under;
        }
        true
    }
    pub(crate) fn transport(&mut self, p: Cell, mut n: Node) {
        if matches!(n.kind, PIPE | EJECT) && n.count == 0 {
            let src = behind(p, n.face);
            if let Some(a) = self.sim.node(src) {
                if a.kind == CHEST && a.count > 0 && self.deposit(p, a.item, 1) {
                    self.consume(src, 1);
                    n = self.sim.node(p).unwrap();
                }
            }
        }
        if n.count > 0 && n.kind != CHEST {
            let q = ahead(p, outlet(n));
            let ok = if n.kind == EJECT {
                if self.power(p) == 0 || self.block(q) != 0 {
                    false
                } else if self.drop_stack(q, n.item, 1) {
                    true
                } else {
                    // A body slot can free up anywhere, without any local
                    // signal, edit or stock change. Retain a bounded retry.
                    self.sim.schedule(p, 2);
                    return;
                }
            } else {
                self.deposit(q, n.item, 1)
            };
            if ok {
                self.consume(p, 1);
            }
        }
        // A transfer schedules both endpoints. Blocked lines sleep until
        // a stock change, edit, reroute or signal makes progress possible.
        if cfg!(feature = "poll-depots")
            && n.kind != CHEST
            && (n.count != 0 || matches!(n.kind, PIPE | EJECT))
        {
            self.sim.schedule(p, 2);
        }
    }
    pub(crate) fn freight(&mut self, b: &mut Body) {
        if b.kind != HAUL {
            return;
        }
        let track = below(b.cell);
        for d in DIRECTIONS {
            let p = plus(track, d);
            let Some(n) = self.sim.node(p).filter(|v| v.kind == CHEST) else {
                continue;
            };
            if ahead(p, n.face) == track {
                if n.count > 0 && (b.item == 0 || b.item == n.item) {
                    let q = n.count.min(CARGO_CAPACITY.saturating_sub(b.count));
                    if q > 0 {
                        self.consume(p, q);
                        b.item = n.item;
                        b.count += q;
                    }
                }
            } else if b.count > 0 && self.deposit(p, b.item, b.count) {
                b.count = 0;
                b.item = 0;
            }
        }
    }
    pub fn total(&self, id: u8) -> usize {
        self.bag.count(id) as usize
            + self.life.lost[id as usize] as usize
            + self
                .sim
                .regions
                .values()
                .map(|r| {
                    r.nodes
                        .values()
                        .filter(|n| n.item == id)
                        .map(|n| n.count as usize)
                        .sum::<usize>()
                        + r.bodies
                            .values()
                            .filter(|b| b.item == id)
                            .map(|b| b.count as usize)
                            .sum::<usize>()
                })
                .sum::<usize>()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{rail::*, save, terrain::Terrain};
    #[test]
    fn visitors_can_supply_and_configure_but_not_empty_containers() {
        let mut g = Game::new(Terrain::classic(7));
        g.visitor = true;
        let item = g.bag.bar[g.material];
        for id in CHEST..=FILTER {
            let p = [id as i32, 80, 4];
            assert!(g.modify(p, id));
            if id == FILTER {
                assert!(g.deposit(p, item, 7));
                assert!(g.interact(p));
                let n = g.sim.node(p).unwrap();
                assert_eq!((n.setting, n.count), (item, 7));
            } else {
                assert!(g.interact(p));
                let before = g.sim.clone();
                assert!(!g.interact(p));
                assert!(g.sim == before);
                let n = g.sim.node(p).unwrap();
                assert_eq!((n.item, n.count), (item, 1));
            }
            assert_eq!(g.bag.count(item), 0);
        }
    }

    #[test]
    fn two_routes_conserve_items_under_backpressure() {
        let mut g = Game::new(Terrain::islands(7));
        g.bag.facing = 1;
        let at = |x| [x, 90, 1];
        for (x, m) in [(13, INTAKE), (14, PIPE), (15, FILTER), (16, CHEST)] {
            assert!(g.modify(at(x), m));
        }
        g.modify([15, 90, 2], CHEST);
        g.sim.change(at(15), |n| n.setting = 10);
        assert!(g.deposit(at(16), 10, 999));
        for _ in 0..20 {
            assert!(g.drop_stack(above(at(13)), 10, 2));
        }
        assert_eq!(g.sim.bodies, 1);
        for _ in 0..45 {
            g.dynamics();
            assert_eq!(g.total(10), 1039);
        }
        assert!(!g.modify(at(16), 0));
        assert!(g.stow(at(16)));
        g.drop_stack(above(at(13)), 3, 22);
        for i in 0..200 {
            g.dynamics();
            assert_eq!((g.total(10), g.total(3)), (1039, 22));
            if i == 12 {
                let data = save::encode(&g, 1);
                save::decode(&data).unwrap().restore(&mut g);
            }
        }
        assert_eq!(g.sim.node(at(16)).unwrap().count, 40);
        assert_eq!(g.sim.node([15, 90, 2]).unwrap().count, 22);
    }
    #[test]
    fn jet_and_water_move_items_across_boundary() {
        let mut g = Game::new(Terrain::islands(73));
        for x in 12..=20 {
            g.modify([x, 90, 1], 3);
            for z in [0, 2] {
                g.modify([x, 91, z], 3);
            }
        }
        g.bag.facing = 1;
        g.modify([12, 91, 1], 3);
        g.modify([20, 91, 1], 3);
        g.modify([13, 91, 1], 5);
        g.modify([17, 90, 1], INTAKE);
        g.modify([18, 90, 1], CHEST);
        g.modify([14, 93, 1], EJECT);
        g.modify([13, 93, 1], crate::pulse::LEVER);
        g.interact([13, 93, 1]);
        g.deposit([14, 93, 1], 10, 12);
        for _ in 0..60 {
            g.dynamics();
            assert_eq!(g.total(10), 12);
        }
        assert_eq!(g.sim.node([18, 90, 1]).unwrap().count, 12);
    }
    #[cfg(not(feature = "poll-depots"))]
    #[test]
    fn empty_lines_drain_the_work_queue_but_both_inlets_wake_across_seams() {
        use crate::pulse::LEVER;
        for id in [PIPE, EJECT] {
            let mut g = Game::new(Terrain::islands(7));
            g.bag.facing = 1;
            let p = [-1, 89, 2];
            let line = [0, 89, 2];
            let dst = [1, 89, 2];
            assert!(g.modify(p, CHEST));
            assert!(g.modify(line, id));
            if id == PIPE {
                assert!(g.modify(dst, CHEST));
            } else {
                assert!(g.modify([1, 88, 2], 3));
                assert!(g.modify([0, 89, 3], LEVER));
                assert!(g.interact([0, 89, 3]));
            }
            for _ in 0..10 {
                g.dynamics();
            }
            let before = g.sim.sequence;
            for _ in 0..50 {
                g.dynamics();
            }
            assert_eq!(g.sim.sequence, before, "empty line still polling");
            assert_eq!(g.sim.node(line).unwrap().order, 0);
            save::decode(&save::encode(&g, 1)).unwrap().restore(&mut g);
            // The source remains awake one chunk beyond the active line.
            g.player.base = [-3, 0];
            assert!(g.deposit(p, 10, 3));
            assert_ne!(g.sim.node(line).unwrap().order, 0);
            for _ in 0..10 {
                g.dynamics();
            }
            assert_eq!(g.sim.node(p).unwrap().count, 3);
            g.player.base = [0, 0];
            for _ in 0..10 {
                g.dynamics();
                assert_eq!(g.total(10), 3);
            }
            assert_eq!(g.sim.node(p).unwrap().count, 0);
            assert_eq!(g.sim.node(line).unwrap().count, 0);
            if id == PIPE {
                assert_eq!(g.sim.node(dst).unwrap().count, 3);
            } else {
                assert_eq!(
                    g.sim.active([0, 0]).find(|v| v.cell == dst).unwrap().count,
                    3
                );
            }
            assert_eq!(g.sim.node(line).unwrap().order, 0);
        }
    }

    #[cfg(not(feature = "poll-depots"))]
    #[test]
    fn inactive_conveyors_release_budget_and_replay_interrupted_work() {
        let mut g = Game::new(Terrain::islands(7));
        g.bag.facing = 1;
        for i in 0..1024 {
            assert!(g.modify(
                [i % 32, 88, i / 32 - 24],
                if i % 2 == 0 { PIPE } else { EJECT }
            ));
        }
        for (x, id) in [(14, CHEST), (15, PIPE), (16, CHEST)] {
            assert!(g.modify([x, 88, 9], id));
        }
        assert!(g.deposit([14, 88, 9], 6, 64));
        for _ in 0..3 {
            g.dynamics();
        }
        let mut loaded = Game::new(g.terrain);
        save::decode(&save::encode(&g, 1))
            .unwrap()
            .restore(&mut loaded);
        for i in 3..100 {
            g.dynamics();
            loaded.dynamics();
            assert_eq!(g.total(6), 64);
            if i < 8 {
                assert!(g.sim.deferred > 0);
            }
        }
        assert!(save::encode(&g, 2) == save::encode(&loaded, 2));
        assert_eq!(g.sim.node([16, 88, 9]).unwrap().count, 64);
        assert_eq!(g.sim.deferred, 8);
        let before = g.sim.sequence;
        for _ in 0..100 {
            g.dynamics();
        }
        assert_eq!(g.sim.sequence, before);
    }
    #[test]
    fn occupied_pipe_retries_without_a_signal_change_after_restore() {
        let mut g = Game::new(Terrain::islands(7));
        g.bag.facing = 1;
        let line = [15, 89, 2];
        let dst = [16, 89, 2];
        assert!(g.modify(line, PIPE));
        assert!(g.modify(dst, CHEST));
        assert!(g.deposit(dst, 10, MAX_STACK));
        for _ in 0..8 {
            g.dynamics();
        }
        assert!(g.deposit(line, 10, 1));
        for _ in 0..5 {
            g.dynamics();
        }
        assert_eq!(g.sim.node(line).unwrap().count, 1);
        assert_eq!(
            g.sim.node(line).unwrap().order != 0,
            cfg!(feature = "poll-depots")
        );
        save::decode(&save::encode(&g, 1)).unwrap().restore(&mut g);
        g.consume(dst, 1);
        assert_eq!(g.sim.node(dst).unwrap().signal, 15);
        for _ in 0..3 {
            g.dynamics();
        }
        assert_eq!(g.sim.node(dst).unwrap().count, MAX_STACK);
        assert_eq!(g.sim.node(line).unwrap().count, 0);
        assert_eq!(g.total(10), usize::from(MAX_STACK));
    }

    #[test]
    fn freight_round_trip() {
        let mut g = Game::new(Terrain::islands(7));
        g.bag.facing = 1;
        for x in 1..=23 {
            g.modify([x, 91, 0], RAIL);
        }
        g.modify([0, 91, 0], CHEST);
        g.modify([24, 91, 0], CHEST);
        g.deposit([0, 91, 0], 7, 240);
        g.launch_cart([1, 91, 0], CARGO);
        for _ in 0..450 {
            g.dynamics();
            assert_eq!(g.total(7), 240);
        }
        assert_eq!(g.sim.node([24, 91, 0]).unwrap().count, 240);
    }
}
