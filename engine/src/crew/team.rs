//! Survival visitors arrive on foot. Prefer a nearby clear floor at the host's
//! elevation, then use the normal surface search when the host is airborne.
use super::{arrival, Game, Player};
use crate::{
    dynamics::{above, awake, below, chunk, valid},
    edit::Cell,
    fluid::liquid,
    simulation::Mode,
};

pub(super) fn relocate(g: &Game, v: &mut Game, id: usize, respawn: bool) {
    if g.bag.creative {
        v.player = arrival(g, id);
        v.player.switch(Mode::Fly);
    } else {
        let home = v.life.home;
        let camp =
            respawn && home != [0; 3] && awake(chunk(home), g.player.base) && g.clear_camp(home);
        let mut p =
            if camp { landing(g, above(home)) } else { None }.unwrap_or_else(|| nearby(g, id));
        p.sensitivity = v.player.sensitivity;
        v.player = p;
        v.panel = false;
        v.building = false;
        v.sprint.end_flight();
    }
    v.hit = None;
    v.mining = None;
}

fn landing(g: &Game, feet: Cell) -> Option<Player> {
    let floor = below(feet);
    if !valid(floor) {
        return None;
    }
    let m = g.block(floor);
    if m == 0
        || m == crate::motion::OPEN
        || liquid(m)
        || [feet, above(feet)]
            .into_iter()
            .any(|p| g.block(p) != 0 || g.occupied(p) || g.incoming_lava(p))
    {
        return None;
    }
    let [x, y, z] = feet;
    Some(Player::on_ground(
        chunk(feet),
        [
            x.rem_euclid(16) as f32 + 0.5,
            y as f32,
            z.rem_euclid(16) as f32 + 0.5,
        ],
    ))
}

fn nearby(g: &Game, id: usize) -> Player {
    let [x, y, z] = g.player.xyz();
    let offsets = [
        (2, 0),
        (-2, 0),
        (0, 2),
        (0, -2),
        (2, 2),
        (-2, 2),
        (2, -2),
        (-2, -2),
    ];
    for dy in [0, 1, -1, 2, -2] {
        for i in 0..offsets.len() {
            let (dx, dz) = offsets[(i + id) % offsets.len()];
            if let Some(p) = landing(g, [x + dx, y + dy, z + dz]) {
                return p;
            }
        }
    }
    // No room for the usual spacing. On a small deck, keep the
    // host's forward cell free if either side or the rear is usable.
    // Face away so the host does not fill the new player's view either.
    let (s, c) = libm::sincosf(g.player.yaw);
    let (fx, fz) = if s.abs() > c.abs() {
        (s.signum() as i32, 0)
    } else {
        (0, -c.signum() as i32)
    };
    for (dx, dz) in [(fz, -fx), (-fz, fx), (-fx, -fz), (fx, fz)] {
        if let Some(mut p) = landing(g, [x + dx, y, z + dz]) {
            p.yaw = libm::atan2f(dx as f32, -dz as f32);
            return p;
        }
    }
    let p = Player::spawn_avoiding(
        &crate::play::Local {
            terrain: g.terrain,
            tile: &g.tile,
            edits: &g.edits,
            origin: g.origin,
        },
        g.player.base,
        |feet| g.occupied(feet) || g.occupied(above(feet)),
    );
    let feet = p.xyz();
    if crate::fluid::hot(g.block(below(feet)))
        || g.incoming_lava(feet)
        || g.incoming_lava(above(feet))
    {
        if let Some(safe) = g.escape_lava(feet).filter(|p| awake(p.base, g.player.base)) {
            return safe;
        }
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        crew::{Client, Host, TIMEOUT},
        input::{Input, R, START},
        life::{CAMP, GRAIN, PICK, RATION},
        save,
        terrain::Terrain,
    };
    fn island() -> Game {
        let mut g = Game::new(Terrain::islands(7));
        g.bag.creative = false;
        g.player = Player::on_ground([-1, -1], [14.5, 81., 14.5]);
        for x in -5..=2 {
            for z in -5..=2 {
                assert!(g.modify([x, 80, z], 3));
            }
        }
        g
    }
    fn sync(h: &mut Host, g: &mut Game, c: &mut Client, view: &mut Game, id: usize, pad: u16) {
        for _ in 0..100 {
            let b = h
                .reply(
                    g,
                    id,
                    &c.request(Input {
                        keys: pad,
                        ..Input::default()
                    }),
                )
                .unwrap();
            if c.accept(view, &b).unwrap() {
                return;
            }
        }
        panic!("no complete team state");
    }

    #[test]
    fn visitors_arriving_before_the_next_tick_reserve_distinct_floors() {
        let mut g = island();
        // Block the first landing so two seats prefer the same alternate.
        assert!(g.modify([0, 80, -2], 0));
        let mut h = Host::team();
        let join = |h: &mut Host, g: &mut Game, id| {
            let mut c = Client::team();
            let mut view = Game::new(Terrain::classic(0));
            sync(h, g, &mut c, &mut view, id, 0);
            let feet = view.player.xyz();
            assert_eq!(h.seats[id].visitor.as_ref().unwrap().player.xyz(), feet);
            assert!(!view.other_at(feet));
            feet
        };
        let initial = g.ticks;
        let first = join(&mut h, &mut g, 0);
        let second = join(&mut h, &mut g, 1);
        let third = join(&mut h, &mut g, 2);
        assert_eq!(g.ticks, initial);
        assert_eq!(
            [first, second, third],
            [[-4, 81, -2], [-2, 81, 0], [-2, 81, -4]]
        );
        h.tick(&mut g, Input::default());
        assert_eq!(g.visitors, [first, second, third]);
        h.leave(1);
        assert_eq!(join(&mut h, &mut g, 1), second);
        h.tick(&mut g, Input::default());
        assert_eq!(g.visitors, [first, second, third]);
    }

    #[test]
    fn distinct_versions_and_snapshot_modes_survive_reconnect() {
        let mut g = island();
        let mut h = Host::team();
        let mut c = Client::team();
        let mut v = Game::new(Terrain::classic(42));
        let mut classic = Host::packed(false);
        let mut old = Client::packed();
        let pad = Input::default();
        assert!(h.reply(&mut g, 0, &old.request(pad)).is_none());
        assert!(h
            .reply(&mut g, 0, &Client::default().request(pad))
            .is_none());
        assert!(!h.active(0));
        g.bag.creative = true;
        assert!(classic.reply(&mut g, 0, &c.request(pad)).is_none());
        assert!(h.reply(&mut g, 0, &c.request(pad)).is_none());
        let mut reply = classic.reply(&mut g, 0, &old.request(pad)).unwrap();
        assert!(c.accept(&mut v, &reply).is_err());
        // Changing only the envelope must not let a creative save through.
        let mut forged = Client::team();
        forged.request(pad);
        forged.request(pad);
        loop {
            reply[..4].copy_from_slice(b"FCT1");
            match forged.accept(&mut v, &reply) {
                Err(_) => break,
                Ok(false) => {
                    let mut req = forged.request(pad);
                    req[..4].copy_from_slice(b"FCN1");
                    reply = classic.reply(&mut g, 0, &req).unwrap();
                }
                Ok(true) => panic!("accepted a creative save"),
            }
        }
        assert_eq!(v.terrain.seed, 42);
        g.bag.creative = false;
        c.reconnect_classic();
        sync(&mut h, &mut g, &mut c, &mut v, 0, 0);
        assert!(v.visitor && !v.bag.creative);
        assert_eq!(v.player.mode, Mode::Walk);
        assert_eq!(v.player.xyz(), [0, 81, -2]);
    }

    #[test]
    fn death_and_timeout_keep_host_stock_and_recovery_site() {
        for barrier in [true, false] {
            lava_and_timeout(barrier);
        }
    }
    fn lava_and_timeout(barrier: bool) {
        let mut g = island();
        let mut h = Host::team();
        let mut c = Client::team();
        let mut view = island();
        assert!(g.bag.add(6, 18));
        assert!(g.bag.add(PICK, 1));
        g.life.grave = [1, 81, 2];
        g.life.lost[6] = 14;
        let home = [-4, 80, -4];
        assert!(g.replace(home, CAMP, 0));
        sync(&mut h, &mut g, &mut c, &mut view, 0, 0);
        let v = h.seats[0].visitor.as_mut().unwrap();
        let feet = v.player.xyz();
        if barrier {
            assert!(g.modify([-1, 81, -2], 3));
        }
        assert!(g.modify(feet, crate::fluid::LAVA));
        v.life.home = home;
        v.life.hp = 1;
        v.bag.bar[0] = PICK;
        v.building = true;
        g.ticks = 5;
        sync(&mut h, &mut g, &mut c, &mut view, 0, R);
        h.tick(&mut g, Input::default());
        sync(&mut h, &mut g, &mut c, &mut view, 0, 0);
        assert_eq!(view.life.deaths, 1);
        assert_eq!(view.life.hp, 20);
        assert_eq!(view.life.wear, 0);
        assert_eq!(view.player.xyz(), above(home));
        assert_eq!(view.life.grave, g.life.grave);
        assert_eq!(view.life.lost[6], 14);
        assert_eq!(view.bag.counts, g.bag.counts);
        assert_eq!(g.life.deaths, 0);
        for _ in 0..=TIMEOUT {
            h.tick(&mut g, Input::default());
        }
        assert!(!h.active(0));
        // Without the barrier, the same stream reaches the host before timeout.
        assert_eq!(g.life.deaths, u32::from(!barrier));
        assert_eq!(g.bag.count(PICK), u16::from(barrier));
        assert_eq!(g.life.lost[PICK as usize], u16::from(!barrier));
        assert_eq!(g.bag.count(6), if barrier { 18 } else { 0 });
        assert_eq!(g.life.lost[6], if barrier { 14 } else { 32 });
        assert_eq!(g.life.grave, [1, 81, 2]);
    }

    #[test]
    fn guest_can_recover_host_pack_exactly_once_across_save_and_rejoin() {
        let mut g = island();
        let mut h = Host::team();
        let mut c = Client::team();
        let mut view = island();
        assert!(g.bag.add(6, 18));
        g.life.home = [-5, 80, -5];
        assert!(g.replace(g.life.home, CAMP, 0));
        sync(&mut h, &mut g, &mut c, &mut view, 0, 0);
        let old = g.player;
        g.life.hp = 0;
        g.ticks = 5;
        h.tick(&mut g, Input::default());
        sync(&mut h, &mut g, &mut c, &mut view, 0, 0);
        assert_eq!(g.life.deaths, 1);
        assert_eq!(view.life.deaths, 0);
        assert_eq!(view.life.grave, old.xyz());
        assert_eq!(view.bag.count(6), 0);
        h.seats[0].visitor.as_mut().unwrap().player = old;
        for _ in 0..6 {
            h.tick(&mut g, Input::default());
        }
        h.leave(0);
        assert_eq!(g.life.grave, [0; 3]);
        assert_eq!(g.bag.count(6), 18);
        let saved = save::encode(&g, 1);
        save::decode(&saved).unwrap().restore(&mut g);
        c.reconnect();
        sync(&mut h, &mut g, &mut c, &mut view, 0, 0);
        assert_eq!(view.bag.count(6), 18);
        assert_eq!(view.life.lost[6], 0);
    }

    #[test]
    fn simultaneous_actions_share_only_one_ration_and_one_clock() {
        let mut g = island();
        let mut h = Host::team();
        let mut view = island();
        let mut clients = [Client::team(), Client::team(), Client::team()];
        g.bag.add(GRAIN, 2);
        g.ticks = 1799;
        g.building = true;
        g.panel = true;
        for (id, c) in clients.iter_mut().enumerate() {
            sync(&mut h, &mut g, c, &mut view, id, START);
            let v = h.seats[id].visitor.as_mut().unwrap();
            v.building = true;
            v.panel = true;
            v.cursor = RATION as usize - 1;
            v.bag.bar[0] = RATION;
        }
        h.tick(&mut g, Input::default());
        assert_eq!(g.ticks, 1800);
        assert_eq!(g.life.food, 11);
        assert_eq!(g.bag.count(RATION), 1);
        assert_eq!(g.bag.count(GRAIN), 0);
        for (id, c) in clients.iter_mut().enumerate() {
            sync(&mut h, &mut g, c, &mut view, id, R);
            assert_eq!(view.life.food, 11);
            h.seats[id].visitor.as_mut().unwrap().panel = false;
        }
        h.tick(&mut g, Input::default());
        assert_eq!(g.bag.count(RATION), 0);
        for (id, c) in clients.iter_mut().enumerate() {
            sync(&mut h, &mut g, c, &mut view, id, 0);
            assert_eq!(view.life.food, if id == 0 { 17 } else { 11 });
            assert_eq!(view.bag.count(RATION), 0);
        }
        g.player.base = [8, 8];
        h.tick(&mut g, Input::default());
        for p in h.poses() {
            assert!(awake(p.base, g.player.base));
            assert_eq!(p.mode, Mode::Walk);
        }
    }

    fn miners(stock: u16) -> (Game, Host, Client, Game) {
        let mut g = island();
        let mut host = Host::team();
        let mut client = Client::team();
        let mut view = island();
        assert!(g.bag.add(12, stock));
        g.building = true;
        g.player.pitch = 0.;
        for x in [-2, 0] {
            assert!(g.modify([x, 82, -4], 12));
            assert!(g.modify([x, 82, -5], 3));
        }
        sync(&mut host, &mut g, &mut client, &mut view, 0, 0);
        let guest = host.seats[0].visitor.as_mut().unwrap();
        guest.building = true;
        guest.player.pitch = 0.;
        guest.bag.bar[guest.material] = 12;
        sync(&mut host, &mut g, &mut client, &mut view, 0, 0);
        assert_eq!(view.hit.unwrap().cell, [0, 82, -4]);
        host.tick(&mut g, Input::default());
        assert_eq!(g.hit.unwrap().cell, [-2, 82, -4]);
        (g, host, client, view)
    }

    #[test]
    fn last_space_taken_by_guest_cancels_host_progress_in_the_same_tick() {
        use crate::{input::L, inventory::MAX_STACK};
        let (mut g, mut host, mut client, mut view) = miners(MAX_STACK - 1);
        let mine = Input {
            keys: L,
            ..Default::default()
        };
        for t in 0..45 {
            sync(&mut host, &mut g, &mut client, &mut view, 0, L);
            host.tick(&mut g, if t >= 36 { mine } else { Input::default() });
            if (36..44).contains(&t) {
                assert_eq!(g.mining.unwrap().ticks, t - 35);
            }
        }
        assert_eq!(g.block([0, 82, -4]), 0);
        assert_eq!(g.block([-2, 82, -4]), 12);
        assert_eq!(g.bag.count(12), MAX_STACK);
        assert_eq!(g.mining, None);
        // Let the guest put the block back, then leave while L is still down.
        sync(&mut host, &mut g, &mut client, &mut view, 0, 0);
        assert_eq!(view.hit.unwrap().cell, [0, 82, -5]);
        sync(&mut host, &mut g, &mut client, &mut view, 0, R);
        host.tick(&mut g, mine);
        assert_eq!(g.block([0, 82, -4]), 12);
        assert_eq!(g.bag.count(12), MAX_STACK - 1);
        assert_eq!(g.mining, None);
        host.leave(0);
        for t in 1..45 {
            host.tick(&mut g, mine);
            assert_eq!(g.mining.unwrap().ticks, t);
        }
        host.tick(&mut g, mine);
        assert_eq!(g.block([-2, 82, -4]), 0);
        assert_eq!(g.bag.count(12), MAX_STACK);
        let saved = save::encode(&g, 2);
        assert_eq!(save::decode(&saved).unwrap().bag.count(12), MAX_STACK);
    }

    #[test]
    fn held_guest_dig_needs_the_revealed_wall_in_a_confirmed_view() {
        use crate::input::L;
        let (mut g, mut host, mut client, mut view) = miners(1);
        sync(&mut host, &mut g, &mut client, &mut view, 0, L);
        host.tick(&mut g, Input::default());
        let progress = |h: &Host| h.seats[0].visitor.as_ref().unwrap().mining;
        assert_eq!(progress(&host).unwrap().ticks, 1);
        assert!(g.modify([0, 82, -4], 0));
        for _ in 0..12 {
            host.tick(&mut g, Input::default());
            assert_eq!(progress(&host), None);
        }
        sync(&mut host, &mut g, &mut client, &mut view, 0, L);
        host.tick(&mut g, Input::default());
        assert_eq!(view.hit.unwrap().cell, [0, 82, -5]);
        assert_eq!(progress(&host), None);
        for t in 1..=45 {
            sync(&mut host, &mut g, &mut client, &mut view, 0, L);
            host.tick(&mut g, Input::default());
            if t < 45 {
                assert_eq!(progress(&host).unwrap().ticks, t);
                assert_eq!(g.block([0, 82, -5]), 3);
            }
        }
        assert_eq!(g.block([0, 82, -5]), 0);
        assert_eq!(g.bag.count(3), 1);
    }

    #[test]
    fn two_guests_replacing_the_same_material_cancel_the_hosts_swing() {
        use crate::input::L;
        let (mut g, mut host, mut client, mut view) = miners(1);
        let rock = [0, 82, -4];
        let mut other = Client::team();
        let mut last = island();
        assert!(g.modify(rock, 0));
        sync(&mut host, &mut g, &mut other, &mut last, 1, 0);
        let v = host.seats[1].visitor.as_mut().unwrap();
        v.player = Player::on_ground([0, -1], [1.5, 81., 14.5]);
        v.player.pitch = 0.;
        v.player.yaw = -0.36;
        v.building = true;
        v.bag.bar[v.material] = 12;
        sync(&mut host, &mut g, &mut other, &mut last, 1, 0);
        assert_eq!(last.hit.unwrap().adjacent, rock);
        // Seat 1 has not yet received the new wall. Its late placement
        // will be valid again after seat 0 removes the block.
        assert!(g.modify(rock, 12));
        g.player.yaw = 0.75;
        let mine = Input {
            keys: L,
            ..Default::default()
        };
        for t in 0..45 {
            sync(&mut host, &mut g, &mut client, &mut view, 0, L);
            if t == 44 {
                assert_eq!(g.mining.unwrap().ticks, 8);
                sync(&mut host, &mut g, &mut other, &mut last, 1, R);
            }
            host.tick(&mut g, if t >= 36 { mine } else { Input::default() });
            assert_eq!(g.hit.unwrap().cell, rock);
        }
        assert_eq!(host.building_counts(&g), [0, 1, 1, 0]);
        assert_eq!(g.bag.count(12), 1);
        assert_eq!(g.block(rock), 12);
        assert_eq!(g.mining, None);
        host.tick(&mut g, mine);
        assert_eq!(g.mining.unwrap().ticks, 1);
    }

    #[test]
    fn only_the_mining_layout_carries_a_bar_and_it_cannot_charge_a_dig() {
        use crate::input::L;
        let (mut g, mut h, mut c, mut v) = miners(998);
        c.reconnect_classic();
        c = c.with_mining();
        sync(&mut h, &mut g, &mut c, &mut v, 0, 0);
        assert!(!v.digging());
        assert_eq!(v.peer_bounds.len(), 1);
        for t in 1..45 {
            sync(&mut h, &mut g, &mut c, &mut v, 0, L);
            h.tick(&mut g, Input::default());
            sync(&mut h, &mut g, &mut c, &mut v, 0, L);
            assert!(v.digging());
            assert_eq!(u16::from(v.mining_percent()), t * 100 / 45);
            assert_eq!(v.mining, None);
        }
        h.tick(&mut g, Input::default());
        sync(&mut h, &mut g, &mut c, &mut v, 0, L);
        assert!(v.digging());
        assert_eq!(v.mining_percent(), 0);
        assert_eq!(v.bag.count(12), 999);
        assert_eq!(v.hit.unwrap().cell, [0, 82, -5]);
        let saved = save::encode(&v, 1);
        c.reconnect_classic();
        c = c.with_bounds();
        sync(&mut h, &mut g, &mut c, &mut v, 0, 0);
        assert!(!v.digging());
        assert_eq!(v.guest_mining, None);
        assert_eq!(save::encode(&v, 1), saved);
        assert_eq!(v.peer_bounds.len(), 1);
    }

    #[test]
    fn guest_keeps_previous_world_on_invalid_progress_or_changed_layout() {
        let (mut g, mut h, mut c, mut v) = miners(1);
        c.reconnect_classic();
        c = c.with_mining();
        sync(&mut h, &mut g, &mut c, &mut v, 0, 0);
        let original = save::encode(&v, 1);
        h.tick(&mut g, Input::default());
        for invalid in [101, 255] {
            let mut page = h.reply(&mut g, 0, &c.request(Input::default())).unwrap();
            assert!(page.starts_with(b"FCT3"));
            page[18 + 2] = invalid;
            let mut next = c.accept(&mut v, &page);
            while next == Ok(false) {
                let mut request = c.request(Input::default());
                request[..4].copy_from_slice(b"FCT2");
                assert!(h.reply(&mut g, 0, &request).is_none());
                let data = h.reply(&mut g, 0, &c.request(Input::default())).unwrap();
                next = c.accept(&mut v, &data);
            }
            assert_eq!(next, Err(save::Error::Invalid));
            assert_eq!(save::encode(&v, 1), original);
            assert_eq!(v.guest_mining, None);
        }
        sync(&mut h, &mut g, &mut c, &mut v, 0, 0);
        assert_eq!(v.ticks, g.ticks);
    }

    #[test]
    fn a_departing_wagon_does_not_turn_the_guests_held_pickup_into_track_mining() {
        use crate::{
            input::L,
            rail::{CARGO, CART, RAIL},
        };
        for vehicle in [CART, CARGO] {
            let mut g = island();
            let track = [0, 80, 0];
            for x in 0..12 {
                assert!(g.modify([x, 80, 0], RAIL));
            }
            g.bag.facing = 1;
            assert!(g.launch_cart(track, vehicle));
            let mut h = Host::team();
            let mut c = Client::team().with_mining();
            let mut v = island();
            sync(&mut h, &mut g, &mut c, &mut v, 0, 0);
            let guest = h.seats[0].visitor.as_mut().unwrap();
            guest.player = Player::on_ground([0, 0], [0.5, 81., 1.5]);
            guest.player.pitch = -1.14;
            guest.building = true;
            g.ticks = 4;
            h.tick(&mut g, Input::default());
            sync(&mut h, &mut g, &mut c, &mut v, 0, 0);
            assert_eq!(v.hit.unwrap().cell, track);
            assert!(v.cart_on(track).is_some());
            // At tick 6 the host moves the cart before consuming guest L.
            // New pages show the bare rail, but L still belongs to the cart.
            for _ in 0..48 {
                sync(&mut h, &mut g, &mut c, &mut v, 0, L);
                h.tick(&mut g, Input::default());
                assert!(g.cart_on(track).is_none());
                assert_eq!(v.mining_percent(), 0);
                assert_eq!(g.block(track), RAIL);
                assert_eq!(g.bag.count(RAIL), 0);
            }
            sync(&mut h, &mut g, &mut c, &mut v, 0, 0);
            assert_eq!(v.mining_percent(), 0);
            h.tick(&mut g, Input::default());
            for _ in 0..48 {
                sync(&mut h, &mut g, &mut c, &mut v, 0, L);
                h.tick(&mut g, Input::default());
                if g.block(track) == 0 {
                    break;
                }
            }
            assert_eq!(g.block(track), 0);
            assert_eq!(g.bag.count(RAIL), 1);
            assert_eq!(g.sim.bodies, 1);
            h.leave(0);
            let bytes = save::encode(&g, 2);
            save::decode(&bytes).unwrap().restore(&mut g);
            assert_eq!(g.bag.count(RAIL), 1);
            assert!(save::encode(&g, 2) == bytes);
        }
    }

    #[test]
    fn rejoining_after_a_lost_bucket_reply_neither_duplicates_nor_loses_the_water() {
        use crate::{
            fluid::WATER,
            inventory::{BUCKET, WATER_BUCKET},
        };
        let run = |lost: bool| {
            let mut g = island();
            let cell = [1, 81, 0];
            assert!(g.modify(cell, WATER));
            assert!(g.bag.add(BUCKET, 2));
            let mut h = Host::team();
            let mut c = Client::team().with_mining();
            let mut v = island();
            sync(&mut h, &mut g, &mut c, &mut v, 0, 0);
            let guest = h.seats[0].visitor.as_mut().unwrap();
            guest.player = Player::on_ground([0, 0], [1.5, 81., 1.5]);
            guest.player.pitch = -1.14;
            guest.building = true;
            guest.bag.bar[guest.material] = BUCKET;
            h.tick(&mut g, Input::default());
            sync(&mut h, &mut g, &mut c, &mut v, 0, 0);
            assert_eq!(v.hit.unwrap().cell, cell);
            sync(&mut h, &mut g, &mut c, &mut v, 0, R);
            h.tick(&mut g, Input::default());
            let counts = |w: &Game| [BUCKET, WATER_BUCKET, WATER].map(|item| w.bag.count(item));
            assert_eq!(counts(&v), [2, 0, 0]);
            assert_eq!(counts(&g), [1, 1, 0]);
            // The guest never receives the first page containing the fill.
            // Compare a timeout while holding R to an acknowledged departure.
            let delayed = h
                .reply(
                    &mut g,
                    0,
                    &c.request(Input {
                        keys: R,
                        ..Default::default()
                    }),
                )
                .unwrap();
            if !lost {
                if !c.accept(&mut v, &delayed).unwrap() {
                    sync(&mut h, &mut g, &mut c, &mut v, 0, 0);
                }
                assert_eq!(counts(&v), [1, 1, 0]);
                h.leave(0);
            }
            for age in 1..=TIMEOUT + 1 {
                h.tick(&mut g, Input::default());
                assert_eq!(h.active(0), lost && age <= TIMEOUT);
                assert_eq!(counts(&g), [1, 1, 0]);
                assert_eq!(g.block(cell), 0);
            }
            let data = save::encode(&g, 2);
            save::decode(&data).unwrap().restore(&mut g);
            c.reconnect();
            assert_eq!(c.accept(&mut v, &delayed), Ok(false));
            if lost {
                assert_eq!(counts(&v), [2, 0, 0]);
            }
            sync(&mut h, &mut g, &mut c, &mut v, 0, 0);
            assert_eq!(v.block(cell), 0);
            assert_eq!(counts(&v), [1, 1, 0]);
            h.leave(0);
            assert!(save::encode(&g, 2) == data);
            data
        };
        assert!(run(true) == run(false));
    }

    #[test]
    fn two_guests_cannot_fill_the_last_empty_bucket_twice() {
        use crate::{
            fluid::WATER,
            inventory::{pack_cursor, BUCKET, WATER_BUCKET},
        };
        let mut g = island();
        let mut host = Host::team();
        let mut clients = [Client::team(), Client::team()];
        let mut view = island();
        assert!(g.bag.add(BUCKET, 1));
        let cells = [[-4, 81, 0], [1, 81, 0]];
        for (id, c) in clients.iter_mut().enumerate() {
            assert!(g.modify(cells[id], WATER));
            sync(&mut host, &mut g, c, &mut view, id, 0);
            let v = host.seats[id].visitor.as_mut().unwrap();
            let x = cells[id][0];
            v.player = Player::on_ground(
                [x.div_euclid(16), 0],
                [x.rem_euclid(16) as f32 + 0.5, 81., 1.5],
            );
            v.player.pitch = -1.14;
            v.building = true;
            v.bag.bar[v.material] = BUCKET;
            v.cursor = pack_cursor(BUCKET);
            sync(&mut host, &mut g, c, &mut view, id, 0);
            assert_eq!(view.cursor, pack_cursor(BUCKET));
            sync(&mut host, &mut g, c, &mut view, id, R);
        }
        host.tick(&mut g, Input::default());
        assert_eq!(g.block(cells[0]), 0);
        assert_eq!(g.block(cells[1]), WATER);
        assert_eq!(g.bag.count(BUCKET), 0);
        assert_eq!(g.bag.count(WATER_BUCKET), 1);
        for (id, c) in clients.iter_mut().enumerate() {
            sync(&mut host, &mut g, c, &mut view, id, 0);
            assert_eq!(view.bag.count(WATER_BUCKET), 1);
            assert_eq!(view.bag.bar[view.material], [WATER_BUCKET, BUCKET][id]);
            host.leave(id);
        }
        assert_eq!(
            save::decode(&save::encode(&g, 2))
                .unwrap()
                .bag
                .count(WATER_BUCKET),
            1
        );
    }

    // At the coast on 8111 both builders can see the very same water cell.
    // R arrives on the last mining tick, followed by unacknowledged holds.
    #[test]
    fn two_builders_mine_and_fill_from_the_same_sea_cell() {
        use crate::{
            fluid::WATER,
            input::L,
            inventory::{BUCKET, WATER_BUCKET},
        };
        let target = [24, 22, 8];
        for host_fills in [false, true] {
            let mut g = Game::new(Terrain::islands(8111));
            g.bag.creative = false;
            assert_eq!(g.block(target), WATER);
            assert!(g.sim.node(target).is_none());
            assert!(g.bag.add(BUCKET, 1));
            for x in [22, 26] {
                assert!(g.modify([x, 23, 8], 3) || g.block([x, 23, 8]) == 3);
            }
            let builder = |v: &mut Game, x: f32, direction: f32| {
                v.player = Player::on_ground([1, 0], [x, 24., 8.5]);
                v.player.pitch = -0.91;
                v.player.yaw = direction * core::f32::consts::FRAC_PI_2;
                v.building = true;
                v.bag.bar[v.material] = BUCKET;
            };
            builder(&mut g, 6.5, 1.);
            let mut h = Host::team();
            let mut c = Client::team().with_mining();
            let mut v = island();
            sync(&mut h, &mut g, &mut c, &mut v, 0, 0);
            builder(h.seats[0].visitor.as_mut().unwrap(), 10.5, -1.);
            h.tick(&mut g, Input::default());
            sync(&mut h, &mut g, &mut c, &mut v, 0, 0);
            assert_eq!(g.hit.unwrap().cell, target);
            assert_eq!(v.hit.unwrap().cell, target);
            for t in 1..=24 {
                let fill = if t == 24 { R } else { 0 };
                let (host, guest) = if host_fills { (fill, L) } else { (L, fill) };
                sync(&mut h, &mut g, &mut c, &mut v, 0, guest);
                h.tick(
                    &mut g,
                    Input {
                        keys: host,
                        ..Default::default()
                    },
                );
                if t < 24 {
                    assert_eq!(g.block(target), WATER);
                    let miner = if host_fills {
                        h.seats[0].visitor.as_ref().unwrap()
                    } else {
                        &g
                    };
                    if cfg!(feature = "sea-pail") {
                        assert!(miner.mining.is_none());
                    } else {
                        assert_eq!(miner.mining.unwrap().ticks, t);
                    }
                }
            }
            // The host is processed first. The optional natural refill can leave
            // water at the same target for the guest to finish mining.
            let loose = u16::from(!host_fills || cfg!(feature = "sea-refill"));
            let counts = |world: &Game| [WATER, BUCKET, WATER_BUCKET].map(|id| world.bag.count(id));
            let (expected, block) = if cfg!(feature = "sea-pail") {
                // Either role can fill. A held L cannot earn a second drop.
                ([0, 0, 1], WATER)
            } else {
                ([loose, u16::from(!host_fills), u16::from(host_fills)], 0)
            };
            assert_eq!(g.block(target), block);
            assert_eq!(counts(&g), expected);
            for _ in 0..12 {
                h.tick(
                    &mut g,
                    Input {
                        keys: if host_fills { R } else { 0 },
                        ..Default::default()
                    },
                );
                assert_eq!(counts(&g), expected);
            }
            sync(&mut h, &mut g, &mut c, &mut v, 0, 0);
            assert_eq!(counts(&v), expected);
            assert_eq!(v.block(target), block);
            h.leave(0);
            let data = save::encode(&g, 1);
            save::decode(&data).unwrap().restore(&mut g);
            assert_eq!(counts(&g), expected);
            assert!(save::encode(&g, 1) == data);
        }
    }

    #[cfg(feature = "water-pail")]
    #[test]
    fn only_one_builder_can_stop_or_scoop_a_placed_source() {
        use crate::{
            fluid::WATER,
            inventory::{BUCKET, WATER_BUCKET},
        };
        const EARTH: u8 = 2;
        let cell = [0, 81, 0];
        let counts = |v: &Game| [EARTH, BUCKET, WATER_BUCKET, WATER].map(|id| v.bag.count(id));
        for (local, remote) in [
            (EARTH, EARTH),
            (EARTH, BUCKET),
            (BUCKET, EARTH),
            (BUCKET, BUCKET),
        ] {
            let mut g = island();
            assert!(g.modify(cell, WATER));
            // Give both builders enough stock to expose a second placement
            // as well as an accidental second bucket exchange.
            assert!(g.bag.add(EARTH, 3));
            assert!(g.bag.add(BUCKET, 2));
            let mut h = Host::team();
            let mut c = Client::team().with_mining();
            let mut v = island();
            g.player = Player::on_ground([0, 0], [0.5, 81., 1.5]);
            g.player.pitch = -1.14;
            g.building = true;
            g.bag.bar[g.material] = local;
            sync(&mut h, &mut g, &mut c, &mut v, 0, 0);
            let guest = h.seats[0].visitor.as_mut().unwrap();
            guest.player = Player::on_ground([0, -1], [0.5, 81., 15.5]);
            guest.player.pitch = -1.14;
            guest.player.yaw = core::f32::consts::PI;
            guest.building = true;
            guest.bag.bar[guest.material] = remote;
            h.tick(&mut g, Input::default());
            sync(&mut h, &mut g, &mut c, &mut v, 0, 0);
            assert_eq!(g.hit.unwrap().cell, cell);
            assert_eq!(v.hit.unwrap().cell, cell);
            assert_eq!(v.bag.bar[v.material], remote);
            let (block, expected) = if local == EARTH {
                (EARTH, [2, 2, 0, 0])
            } else {
                (0, [3, 1, 1, 0])
            };
            // The host acts first. Keep delivering R well past the normal
            // repeat interval, including after the changed aim is confirmed.
            for _ in 0..26 {
                sync(&mut h, &mut g, &mut c, &mut v, 0, R);
                h.tick(
                    &mut g,
                    Input {
                        keys: R,
                        ..Default::default()
                    },
                );
                assert_eq!(g.block(cell), block);
                assert_eq!(g.block(above(cell)), 0);
                assert_eq!(counts(&g), expected);
            }
            sync(&mut h, &mut g, &mut c, &mut v, 0, 0);
            assert_eq!(v.block(cell), block);
            assert_eq!(counts(&v), expected);
            h.leave(0);
            let bytes = save::encode(&g, 2);
            save::decode(&bytes).unwrap().restore(&mut g);
            assert_eq!(g.block(cell), block);
            assert_eq!(counts(&g), expected);
            assert!(save::encode(&g, 2) == bytes);
        }
    }

    #[test]
    fn guest_straddling_chunk_edge_blocks_rock_until_leaving() {
        let mut g = island();
        let mut h = Host::team();
        let mut c = Client::team();
        let mut view = island();
        sync(&mut h, &mut g, &mut c, &mut view, 0, 0);
        let v = h.seats[0].visitor.as_mut().unwrap();
        v.player.pos[0] = 0.05;
        assert_eq!(v.player.xyz(), [0, 81, -2]);
        let rock = [-1, 82, -2];
        assert!(v.player.overlaps(rock));
        assert!(g.replace(rock, crate::fluid::LAVA, 0));
        assert!(g.replace(above(rock), crate::fluid::WATER, 0));
        g.ticks = 5;
        h.tick(&mut g, Input::default());
        assert_eq!(g.block(rock), crate::fluid::LAVA);
        assert!(g.other_at(rock));
        assert!(!g.modify([-1, 81, -2], 3));
        sync(&mut h, &mut g, &mut c, &mut view, 0, 0);
        assert_eq!(view.block(rock), crate::fluid::LAVA);
        h.leave(0);
        for _ in 0..6 {
            h.tick(&mut g, Input::default());
        }
        assert_eq!(g.block(rock), 12);
        assert!(!g.other_at(rock));
        assert!(save::decode(&save::encode(&g, 1)).is_ok());
    }
}
