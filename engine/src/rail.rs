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
impl Game {
    fn vehicle(&self, p: Cell) -> Option<Body> {
        self.sim
            .regions
            .get(&chunk(p))?
            .bodies
            .values()
            .find(|b| b.cell == p && matches!(b.kind, RIDE | HAUL))
            .copied()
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
        if here.is_none() {
            self.player = seated(self.player, cart.cell);
            self.building = false;
            self.hit = None;
        }
        true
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
        let mut options = [f, (f + 1) % 4, (f + 3) % 4, (f + 2) % 4];
        if rail == SWITCH && self.power(p) > 0 {
            if let Some(n) = self.sim.node(p) {
                let index = options.iter().position(|&i| i == n.face).unwrap();
                options.swap(0, index);
            }
        }
        let rider = b.kind == RIDE && b.flags & 1 != 0;
        for d in options {
            let front = ahead(p, d);
            for rail in [front, above(front), below(front)] {
                if !valid(rail) || !track(self.block(rail)) {
                    continue;
                }
                let q = above(rail);
                if !valid(q)
                    || self.block(q) != 0
                    || self.vehicle(q).is_some()
                    || self.other_at(q)
                    || (!rider && self.player.overlaps(q))
                    || (rider && (self.block(above(q)) != 0 || self.other_at(above(q))))
                {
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
                b.cell = q;
                if rider {
                    self.player = seated(self.player, q);
                }
                return;
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{pulse::LEVER, save, terrain::Terrain};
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
