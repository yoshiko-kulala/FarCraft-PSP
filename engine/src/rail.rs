pub mod model;
use crate::{
    dynamics::*,
    edit::Cell,
    play::Game,
    pulse::ahead,
    simulation::{Mode, Player},
};
pub const RAIL: u8 = 34;
pub const RUSH: u8 = 35;
pub const DETECT: u8 = 36;
pub const SWITCH: u8 = 37;
pub const CART: u8 = 38;
pub const CARGO: u8 = 39;
pub const RIDE: u8 = 2;
pub const HAUL: u8 = 3;
pub const CARGO_CAPACITY: u16 = 64;
/// Track layout for builders and passengers, with north at the top.
/// Heights are relative to the currently selected rail.
#[derive(Debug, PartialEq, Eq)]
pub struct Junction {
    pub exits: [Option<i8>; 4],
    pub chosen: Option<u8>,
    pub blocked: bool,
    pub power: u8,
}

pub fn track(m: u8) -> bool {
    matches!(m, RAIL..=SWITCH)
}
pub(crate) fn seated(mut player: Player, [x, y, z]: Cell) -> Player {
    player.switch(Mode::Walk);
    player.base = chunk([x, y, z]);
    player.pos = [
        x.rem_euclid(16) as f32 + 0.5,
        y as f32,
        z.rem_euclid(16) as f32 + 0.5,
    ];
    player
}
/// Presentation only. The simulator, network and save always use the
/// destination cell. This short path never predicts an unconfirmed move.
#[derive(Clone, Copy)]
pub(crate) struct Motion {
    start: u32,
    from: Cell,
    to: Cell,
    duration: u32,
}

impl Game {
    /// Position for the local rider in the destination chunk's coordinates.
    /// Keep even a negative local position until the interpolation finishes.
    pub fn rider_view(&mut self) -> Player {
        let mut view = self.player;
        let Some(m) = self.ride_motion else {
            return view;
        };
        let elapsed = self.ticks.wrapping_sub(m.start);
        if elapsed >= m.duration || self.visitor || view.xyz() != m.to {
            self.ride_motion = None;
            return view;
        }
        let t = elapsed as f32 / m.duration as f32;
        let y = match m.to[1] - m.from[1] {
            1 => (t * 5.).min(1.),
            -1 => (t * 5. - 4.).max(0.),
            _ => t,
        };
        for (axis, progress) in [t, y, t].into_iter().enumerate() {
            view.pos[axis] += (m.from[axis] - m.to[axis]) as f32 * (1. - progress);
        }
        // A gate, guest edit or machine may have filled the previous cell.
        let map = crate::play::Local {
            terrain: self.terrain,
            edits: &self.edits,
            tile: &self.tile,
            origin: self.origin,
        };
        if view.blocked(&map, view.pos) {
            // Never move the camera backwards if this cell reopens.
            self.ride_motion = None;
            self.player
        } else {
            view
        }
    }

    fn vehicle(&self, p: Cell) -> Option<Body> {
        self.sim
            .regions
            .get(&chunk(p))?
            .bodies
            .values()
            .find(|b| b.cell == p && matches!(b.kind, RIDE | HAUL))
            .copied()
    }
    pub fn cart_on(&self, rail: Cell) -> Option<Body> {
        if self.sim.bodies == 0 || !track(self.block(rail)) {
            return None;
        }
        self.vehicle(above(rail))
    }

    // Guests have transient inventories. Only the owner may take cargo or
    // collect a vehicle, and a failed transfer must leave the world intact.
    pub(crate) fn unload_cart(&mut self, rail: Cell) -> bool {
        let Some(cart) = self.cart_on(rail) else {
            return false;
        };
        if self.visitor || cart.kind != HAUL || cart.count == 0 {
            return false;
        }
        let body = self
            .sim
            .regions
            .get_mut(&chunk(cart.cell))
            .unwrap()
            .bodies
            .get_mut(&cart.id)
            .unwrap();
        if !self.bag.add(body.item, body.count) {
            return false;
        }
        body.item = 0;
        body.count = 0;
        true
    }
    pub(crate) fn take_cart(&mut self, rail: Cell) -> bool {
        let Some(cart) = self.cart_on(rail) else {
            return false;
        };
        if self.visitor || cart.count != 0 || cart.flags & 1 != 0 {
            return false;
        }
        let item = if cart.kind == RIDE { CART } else { CARGO };
        if !self.bag.creative && !self.bag.add(item, 1) {
            return false;
        }
        self.sim
            .regions
            .get_mut(&chunk(cart.cell))
            .unwrap()
            .bodies
            .remove(&cart.id);
        self.sim.bodies -= 1;
        true
    }
    pub fn launch_cart(&mut self, rail: Cell, kind: u8) -> bool {
        let p = above(rail);
        if !track(self.block(rail))
            || self.occupied(p)
            || self.block(p) != 0
            || !matches!(kind, CART | CARGO)
        {
            return false;
        }
        self.sim.spawn(Body {
            cell: p,
            kind: if kind == CART { RIDE } else { HAUL },
            face: self.bag.facing,
            ..Default::default()
        })
    }
    pub fn rider(&self) -> Option<Body> {
        if self.visitor || self.sim.bodies == 0 {
            return None;
        }
        self.sim
            .regions
            .get(&self.player.base)?
            .bodies
            .values()
            .find(|b| b.kind == RIDE && b.flags & 1 != 0)
            .copied()
    }
    pub fn board(&mut self, p: Cell) -> bool {
        if self.visitor {
            return false;
        }
        let here = self.rider();
        let Some(cart) = here.or_else(|| self.vehicle(above(p))) else {
            return false;
        };
        if cart.kind != RIDE
            || (here.is_none()
                && (self.block(above(cart.cell)) != 0
                    || self.other_at(cart.cell)
                    || self.other_at(above(cart.cell))))
        {
            return false;
        }
        let Some(b) = self
            .sim
            .regions
            .get_mut(&chunk(cart.cell))
            .and_then(|r| r.bodies.get_mut(&cart.id))
        else {
            return false;
        };
        b.flags ^= 1;
        self.ride_motion = None;
        if here.is_none() {
            self.player = seated(self.player, cart.cell);
            self.building = false;
            self.hit = None;
        }
        true
    }
    fn next_rail(&self, p: Cell, face: u8) -> Option<Cell> {
        let front = ahead(p, face);
        [front, above(front), below(front)]
            .into_iter()
            .find(|&r| valid(r) && track(self.block(r)))
    }

    fn priorities(&self, p: Cell, f: u8, switched: bool) -> [u8; 4] {
        let mut options = [f, (f + 1) % 4, (f + 3) % 4, (f + 2) % 4];
        if switched {
            if let Some(n) = self.sim.node(p) {
                let index = options.iter().position(|&i| i == n.face).unwrap();
                options.swap(0, index);
            }
        }
        options
    }

    fn blocked_exit(&self, q: Cell, rider: bool) -> bool {
        !valid(q)
            || self.block(q) != 0
            || self.vehicle(q).is_some()
            || self.other_at(q)
            || (!rider && self.player.overlaps(q))
            || (rider && (self.block(above(q)) != 0 || self.other_at(above(q))))
    }

    /// Follow the confirmed seat, even while the camera crosses a chunk
    /// boundary or looks backwards. Visitors never occupy the host's cart.
    pub fn rider_junction(&self) -> Option<Junction> {
        let cart = self.rider()?;
        self.route_at(below(cart.cell), Some(cart))
    }

    pub fn junction(&self, p: Cell) -> Option<Junction> {
        self.route_at(p, self.vehicle(above(p)))
    }

    fn route_at(&self, p: Cell, car: Option<Body>) -> Option<Junction> {
        let rail = self.block(p);
        if !track(rail) {
            return None;
        }
        let heading = car.map_or(self.bag.facing, |b| b.face);
        let rider = car.is_some_and(|b| b.kind == RIDE && b.flags & 1 != 0);
        let power = self.power(p);
        let options = self.priorities(p, heading, rail == SWITCH && power > 0);
        let tracks: [Option<Cell>; 4] = core::array::from_fn(|i| self.next_rail(p, i as u8));
        let chosen = options.into_iter().find(|&d| tracks[d as usize].is_some());
        Some(Junction {
            exits: tracks.map(|r| r.map(|q| (q[1] - p[1]) as i8)),
            chosen,
            blocked: chosen
                .and_then(|d| tracks[d as usize])
                .is_some_and(|r| self.blocked_exit(above(r), rider)),
            power,
        })
    }

    pub(crate) fn trolley(&mut self, b: &mut Body) {
        if b.wait != 0 {
            b.wait -= 1;
            return;
        }
        let p = below(b.cell);
        let rail = self.block(p);
        if !track(rail) {
            return;
        }
        let f = b.face;
        let rider = b.kind == RIDE && b.flags & 1 != 0;
        for d in self.priorities(p, f, rail == SWITCH && self.power(p) > 0) {
            let Some(rail) = self.next_rail(p, d) else {
                continue;
            };
            let q = above(rail);
            if self.blocked_exit(q, rider) {
                return;
            }
            let back = (d + 2) % 4 == f;
            b.wait = if back {
                4
            } else if self.block(rail) == RUSH && self.power(rail) > 0 {
                0
            } else {
                1
            };
            b.face = d;
            let from = b.cell;
            b.cell = q;
            if rider {
                self.ride_motion = Some(Motion {
                    start: self.ticks,
                    from,
                    to: q,
                    duration: if b.wait == 0 { 6 } else { 12 },
                });
                self.player = seated(self.player, q);
            }
            return;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{pulse::LEVER, save, terrain::Terrain};
    #[test]
    fn only_an_empty_seat_returns_a_cart_and_releases_the_detector() {
        let rail = [-1, 80, 4];
        let mut g = Game::new(Terrain::islands(7));
        g.player.base = [-1, 0];
        g.player.pos = [15.5, 81., 6.5];
        g.bag.creative = false;
        assert!(g.modify(rail, DETECT));
        assert!(g.launch_cart(rail, CART));
        g.dynamics();
        assert_eq!(g.sim.node(rail).unwrap().signal, 15);
        assert!(g.board(rail));
        assert!(!g.take_cart(rail));
        assert_eq!(g.bag.count(CART), 0);
        assert_eq!(g.sim.bodies, 1);
        assert!(g.board(rail));
        g.player.pos[2] = 6.5;
        assert!(g.take_cart(rail));
        assert!(!g.take_cart(rail));
        assert_eq!(g.bag.count(CART), 1);
        assert_eq!(g.sim.bodies, 0);
        assert_eq!(g.block(rail), DETECT);
        g.dynamics();
        assert_eq!(g.sim.node(rail).unwrap().signal, 0);
        assert!(save::decode(&save::encode(&g, 1)).is_ok());

        g.bag.creative = true;
        assert!(g.launch_cart(rail, CART));
        assert!(g.take_cart(rail));
        assert_eq!(g.bag.count(CART), 1);
    }

    #[test]
    fn ride_view_tracks_the_confirmed_step_across_boundaries() {
        use crate::input::Input;
        for x in [-17, -1, 15, 99_999_983] {
            for slope in [-1, 0, 1] {
                let mut g = Game::new(Terrain::islands(7));
                let start = [x, 80, 4];
                let end = [x + 1, 80 + slope, 4];
                for k in [start, end, [x + 2, 80 + slope, 4]] {
                    assert!(g.modify(k, RAIL));
                }
                g.bag.facing = 1;
                assert!(g.launch_cart(start, CART) && g.board(start));
                for _ in 0..6 {
                    g.tick(Input::default());
                }
                let mut last_y = 81.;
                for i in 0..12 {
                    let view = g.rider_view();
                    assert_eq!(g.player.xyz(), above(end));
                    assert_eq!(g.rider().unwrap().cell, above(end));
                    assert_eq!(view.base, g.player.base);
                    assert!((view.pos[0] - (i as f32 / 12. - 0.5)).abs() < 0.0001);
                    assert!((view.pos[1] - last_y) * slope as f32 >= 0.);
                    last_y = view.pos[1];
                    if i == 6 {
                        let bytes = save::encode(&g, 1);
                        let mut copy = Game::new(g.terrain);
                        save::decode(&bytes).unwrap().restore(&mut copy);
                        assert_eq!(copy.rider_view(), g.player);
                        assert_eq!(save::encode(&copy, 1), bytes);
                    }
                    g.tick(Input::default());
                }
                assert_eq!(g.rider_view().pos, [0.5, (81 + slope) as f32, 4.5]);
                assert!(g.board(start));
                assert_eq!(g.rider_view(), g.player);
            }
        }
    }

    #[test]
    fn occupied_previous_cell_and_dismount_cancel_the_view_offset() {
        let mut g = Game::new(Terrain::islands(7));
        let start = [15, 80, 4];
        for k in [start, [16, 80, 4]] {
            assert!(g.modify(k, RAIL));
        }
        g.bag.facing = 1;
        assert!(g.launch_cart(start, CART) && g.board(start));
        g.dynamics();
        assert_ne!(g.rider_view(), g.player);
        assert!(g.modify(above(above(start)), 3));
        assert_eq!(g.rider_view(), g.player);
        assert!(g.modify(above(above(start)), 0));
        assert_eq!(g.rider_view(), g.player);
        assert!(g.board(start));
        assert_eq!(g.rider_view(), g.player);
    }

    #[test]
    fn powered_approach_finishes_before_the_next_cell() {
        use crate::input::Input;
        let mut g = Game::new(Terrain::islands(7));
        let start = [4, 80, 0];
        let rush = [4, 80, -1];
        let lever = [5, 80, -1];
        for (p, m) in [
            (start, RAIL),
            (rush, RUSH),
            ([4, 80, -2], RAIL),
            (lever, LEVER),
        ] {
            assert!(g.modify(p, m));
        }
        assert!(g.interact(lever));
        for _ in 0..5 {
            g.dynamics();
        }
        assert!(g.power(rush) > 0);
        g.bag.facing = 0;
        assert!(g.launch_cart(start, CART) && g.board(start));
        for _ in 0..6 {
            g.tick(Input::default());
        }
        for t in 0..6 {
            let v = g.rider_view();
            assert_eq!(v.base, [0, -1]);
            assert!((v.pos[2] - (16.5 - t as f32 / 6.)).abs() < 0.00001);
            g.tick(Input::default());
        }
        assert_eq!(g.player.xyz(), [4, 81, -2]);
        assert_eq!(g.rider_view().pos[2], 15.5);
    }

    #[test]
    fn carts_wait_for_guests_at_chunk_boundaries() {
        for kind in [CART, CARGO] {
            let mut g = Game::new(Terrain::islands(7));
            let rail = [15, 80, 4];
            let next = [16, 80, 4];
            for p in [rail, next] {
                assert!(g.modify(p, RAIL));
            }
            g.bag.facing = 1;
            assert!(g.launch_cart(rail, kind));
            if kind == CART {
                assert!(g.board(rail));
                g.visitors.push(above(above(next)));
            } else {
                g.visitors.push(above(next));
            }
            for _ in 0..5 {
                g.dynamics();
                assert!(g.vehicle(above(rail)).is_some());
            }
            assert_eq!(g.sim.bodies, 1);
            g.visitors.clear();
            g.dynamics();
            assert!(g.vehicle(above(next)).is_some());
            assert_eq!(g.sim.bodies, 1);
        }
    }

    #[test]
    fn riders_can_look_without_walking_and_can_dismount() {
        use crate::input::{Input, CIRCLE, TRIANGLE, UP};
        let mut g = Game::new(Terrain::islands(7));
        let rail = [8, 80, 4];
        assert!(g.modify(rail, RAIL));
        assert!(g.launch_cart(rail, CART));
        assert!(g.interact(rail));
        let start = g.player;
        let pad = Input {
            keys: CIRCLE | TRIANGLE,
            x: 127,
            y: -127,
        };
        for _ in 0..12 {
            g.tick(pad);
        }
        assert!(g.player.yaw > start.yaw && g.player.pitch > start.pitch);
        assert_eq!(g.player.pos, start.pos);
        assert_eq!(g.player.velocity, [0.; 3]);
        let data = save::encode(&g, 1);
        save::decode(&data).unwrap().restore(&mut g);
        assert_eq!(data, save::encode(&g, 1));
        assert!(g.rider().is_some());
        g.paused = false;
        g.bag.invert = true;
        let pitch = g.player.pitch;
        g.tick(pad);
        assert!(g.player.pitch < pitch);
        g.tick(Input {
            keys: UP,
            ..Default::default()
        });
        assert!(g.rider().is_none());
    }

    #[test]
    fn guests_prevent_boarding_but_never_trap_a_rider() {
        let mut g = Game::new(Terrain::islands(7));
        let rail = [3, 80, 4];
        assert!(g.modify(rail, RAIL));
        assert!(g.launch_cart(rail, CART));
        g.visitors.push(above(above(rail)));
        assert!(!g.interact(rail));
        assert!(g.rider().is_none());
        g.visitors.clear();
        assert!(g.interact(rail));
        g.visitors.push(above(rail));
        assert!(g.board(rail));
        assert!(g.rider().is_none());
    }

    #[test]
    fn menu_dismount_does_not_switch_modes_or_survival() {
        use crate::input::{Input, CROSS, DOWN, START, TRIANGLE};
        let mut g = Game::new(Terrain::islands(7));
        let rail = [12, 80, 1];
        assert!(g.modify(rail, RAIL));
        assert!(g.launch_cart(rail, CART));
        assert!(g.board(rail));
        for keys in [START, 0, DOWN, 0, TRIANGLE, 0] {
            g.tick(Input {
                keys,
                ..Default::default()
            });
        }
        assert!(g.bag.creative && g.rider().is_some());
        g.tick(Input {
            keys: CROSS,
            ..Default::default()
        });
        assert!(g.rider().is_none() && !g.paused);
        assert_eq!(g.player.mode, Mode::Walk);
    }

    #[test]
    fn passenger_guide_follows_the_seat_and_checks_headroom_across_chunks() {
        let mut g = Game::new(Terrain::islands(7));
        let start = [-1, 80, 4];
        let hill = [0, 81, 4];
        let turn = [0, 81, 3];
        for p in [start, hill, turn] {
            assert!(g.modify(p, RAIL));
        }
        g.bag.facing = 1;
        assert!(g.launch_cart(start, CART));
        assert!(g.rider_junction().is_none());
        assert!(g.board(start));
        g.player.yaw = -core::f32::consts::FRAC_PI_2;
        g.bag.facing = 3;
        let clear = g.rider_junction().unwrap();
        assert_eq!(clear.chosen, Some(1));
        assert_eq!(clear.exits[1], Some(1));
        assert!(!clear.blocked);
        g.visitors.push(above(above(hill)));
        assert!(g.rider_junction().unwrap().blocked);
        g.dynamics();
        assert_eq!(g.rider().unwrap().cell, above(start));
        g.visitors.clear();
        g.dynamics();
        assert_eq!(g.rider().unwrap().cell, above(hill));
        assert_eq!(g.rider_view().xyz(), above(start));
        let before = save::encode(&g, 1);
        let route = g.rider_junction().unwrap();
        assert_eq!(route.chosen, Some(0));
        assert_eq!(route.exits, [Some(0), None, None, Some(-1)]);
        assert_eq!(save::encode(&g, 1), before);
        save::decode(&before).unwrap().restore(&mut g);
        assert_eq!(g.rider_junction(), Some(route));
        g.visitor = true;
        assert!(g.rider_junction().is_none());
        g.visitor = false;
        assert!(g.board(hill));
        assert!(g.rider_junction().is_none());
    }

    #[test]
    fn construction_guide_follows_power_blocking_slopes_and_loaded_carts() {
        let mut g = Game::new(Terrain::islands(7));
        let fork = [-1, 81, 0];
        let up = [0, 82, 0];
        let down = [-1, 80, -1];
        let lever = [-1, 81, 1];
        assert!(g.junction(fork).is_none());
        g.bag.facing = 1;
        assert!(g.modify(fork, SWITCH));
        assert_eq!(g.junction(fork).unwrap().chosen, None);
        assert!(g.modify(up, RAIL));
        assert!(g.modify(down, RAIL));
        assert!(g.modify(lever, LEVER));
        g.bag.facing = 0;
        let off = g.junction(fork).unwrap();
        assert_eq!(off.exits, [Some(-1), Some(1), None, None]);
        assert_eq!((off.chosen, off.power, off.blocked), (Some(0), 0, false));
        assert!(g.launch_cart(fork, CARGO));
        g.bag.facing = 1;
        assert_eq!(g.junction(fork).unwrap(), off);
        assert!(g.interact(lever));
        assert_eq!(g.junction(fork).unwrap(), off);
        g.visitors.extend([above(up), above(down)]);
        g.dynamics();
        g.visitors.clear();
        let on = g.junction(fork).unwrap();
        assert_eq!((on.chosen, on.power), (Some(1), 15));
        g.visitors.push(above(up));
        assert!(g.junction(fork).unwrap().blocked);
        g.dynamics();
        assert!(g.cart_on(fork).is_some());
        g.visitors.clear();
        assert_eq!(g.junction(fork).unwrap(), on);
        g.dynamics();
        assert!(g.cart_on(up).is_some());
    }

    #[test]
    fn turns_slopes_and_fork() {
        let mut g = Game::new(Terrain::islands(7));
        for p in [
            [14, 81, 1],
            [15, 82, 1],
            [16, 82, 1],
            [17, 82, 1],
            [16, 82, 0],
            [16, 81, -1],
        ] {
            g.modify(
                p,
                if p[0] == 16 && p[2] == 1 {
                    SWITCH
                } else {
                    RAIL
                },
            );
        }
        g.modify([16, 82, 2], LEVER);
        g.interact([16, 82, 2]);
        g.bag.facing = 1;
        assert!(g.launch_cart([14, 81, 1], CARGO));
        for _ in 0..7 {
            g.dynamics();
        }
        assert_eq!(g.sim.active([0, 0]).next().unwrap().cell, [16, 82, -1]);
    }
    #[test]
    fn long_ride_reverses_and_loads() {
        let mut g = Game::new(Terrain::islands(7));
        for x in 0..=320 {
            assert!(g.modify([x, 91, 1], if x == 17 { DETECT } else { RAIL }));
        }
        g.bag.facing = 1;
        g.launch_cart([0, 91, 1], CART);
        assert!(g.board([0, 91, 1]));
        let mut detected = false;
        let mut far = 0;
        for i in 0..1290 {
            g.dynamics();
            far = far.max(g.player.xyz()[0]);
            detected |= g.power([17, 91, 2]) > 0;
            if i == 326 {
                let bytes = save::encode(&g, 1);
                save::decode(&bytes).unwrap().restore(&mut g);
            }
        }
        assert!(detected);
        assert_eq!(far, 320);
        assert!(g.player.xyz()[0] < 4);
        assert!(g.board([0; 3]));
        assert!(g.rider().is_none());
    }
}
