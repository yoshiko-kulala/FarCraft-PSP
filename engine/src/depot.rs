//! Atomic stack transfers. A receiver must accept the entire offered quantity.
mod chest;
use crate::{
    dynamics::*,
    edit::Cell,
    inventory::{DIRECTIONS, MAX_STACK},
    play::Game,
    pulse::{ahead, behind},
    rail::HAUL,
};
pub use chest::{Chest, Transfer};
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
impl Game {
    pub fn deposit(&mut self, p: Cell, item: u8, count: u16) -> bool {
        let Some(dst) = self.sim.node(p) else {
            return false;
        };
        if !container(dst.kind)
            || item == 0
            || item >= 64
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
        self.stock_signal(p);
        true
    }
    pub fn consume(&mut self, p: Cell, count: u16) {
        self.sim.change(p, |n| {
            n.count -= count;
            if n.count == 0 {
                n.item = 0;
            }
        });
        self.stock_signal(p);
    }
    fn stock_signal(&mut self, p: Cell) {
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
                if self
                    .sim
                    .node(q)
                    .is_some_and(|a| a.kind == crate::life::KILN)
                {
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
        if item == 0 || item >= 64 || !(1..=MAX_STACK).contains(&count) || !valid(p) {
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
            let face = if n.kind == FILTER && n.setting != n.item {
                (n.face + 1) % 4
            } else {
                n.face
            };
            let q = ahead(p, face);
            let ok = if n.kind == EJECT {
                self.power(p) > 0 && self.block(q) == 0 && self.drop_stack(q, n.item, 1)
            } else {
                self.deposit(q, n.item, 1)
            };
            if ok {
                self.consume(p, 1);
            }
        }
        if n.kind != CHEST && (n.count != 0 || matches!(n.kind, PIPE | EJECT)) {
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
                    let q = n.count.min(64u16.saturating_sub(b.count));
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
