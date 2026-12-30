//! Snapshot of the actual filter route for the build HUD.
use super::{container, outlet, FILTER};
use crate::{edit::Cell, inventory::MAX_STACK, play::Game, pulse::ahead};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Destination {
    Idle,
    Missing,
    Occupied(u8),
    Full,
    Ready(u16),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Sorter {
    pub face: u8,
    pub setting: u8,
    pub item: u8,
    pub count: u16,
    pub direction: u8,
    pub destination: Destination,
}

impl Game {
    pub fn sorter(&self, p: Cell) -> Option<Sorter> {
        let n = self.sim.node(p).filter(|v| v.kind == FILTER)?;
        let direction = outlet(n);
        let destination = if n.count == 0 {
            Destination::Idle
        } else {
            match self
                .sim
                .node(ahead(p, direction))
                .filter(|v| container(v.kind))
            {
                None => Destination::Missing,
                Some(v) if v.count != 0 && v.item != n.item => Destination::Occupied(v.item),
                Some(v) if v.count == MAX_STACK => Destination::Full,
                Some(v) => Destination::Ready(v.count),
            }
        };
        Some(Sorter {
            face: n.face,
            setting: n.setting,
            item: n.item,
            count: n.count,
            direction,
            destination,
        })
    }
}

#[test]
fn preview_uses_the_live_filter_route_in_all_directions() {
    use crate::{depot::CHEST, save, terrain::Terrain};
    let p = [-16, 80, -1];
    for face in 0..4 {
        let mut g = Game::new(Terrain::islands(7));
        g.bag.facing = face;
        g.bag.bar[0] = 12;
        let front = ahead(p, face);
        let side = ahead(p, (face + 1) % 4);
        assert!(g.modify(p, FILTER));
        assert_eq!(g.sorter(p).unwrap().destination, Destination::Idle);
        assert!(g.deposit(p, 12, 3));
        let route = g.sorter(p).unwrap();
        assert_eq!(
            (route.setting, route.direction, route.destination),
            (0, (face + 1) % 4, Destination::Missing)
        );
        assert!(g.modify(side, CHEST));
        assert!(g.deposit(side, 12, 999));
        assert_eq!(g.sorter(p).unwrap().destination, Destination::Full);
        assert!(g.modify(front, CHEST));
        assert!(g.deposit(front, 13, 1));
        assert!(g.interact(p));
        let route = g.sorter(p).unwrap();
        assert_eq!(
            (route.setting, route.direction, route.destination),
            (12, face, Destination::Occupied(13))
        );
        g.consume(front, 1);
        let before = save::encode(&g, 1);
        assert_eq!(g.sorter(p).unwrap().destination, Destination::Ready(0));
        assert!(g.sorter(front).is_none());
        assert_eq!(before, save::encode(&g, 1));
        g.dynamics();
        assert_eq!(g.sorter(p).unwrap().destination, Destination::Ready(1));
    }
}
