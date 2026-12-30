//! Glider dynamics and scripted stress routes. Autopilot uses the same swept collision steps.
use crate::{
    codec::Value,
    input::*,
    simulation::{Blocks, Mode, Player, DT},
    stream::key,
    terrain::{Terrain, WATER},
};
pub const ROUTES: [&str; 7] = [
    "summit", "high", "forest", "dive", "turn", "coast", "frontier",
];
impl Player {
    pub fn glide(&mut self) {
        self.switch(Mode::Glide);
        let (s, c) = libm::sincosf(self.yaw);
        self.velocity = [s * 16., 12., -c * 16.];
    }
    pub fn airspeed(self) -> f32 {
        libm::sqrtf(self.velocity[0] * self.velocity[0] + self.velocity[2] * self.velocity[2])
    }
    pub fn steer(&mut self, w: &impl Blocks, pad: Input) {
        let [x, y] = pad.stick();
        self.yaw += x * 1.8 * DT;
        self.pitch = (self.pitch - y * 1.1 * DT).clamp(-1.25, 0.9);
        let speed = self.airspeed();
        let thrust = 4.
            + if pad.keys & R != 0 {
                15.
            } else if pad.keys & L != 0 {
                -15.
            } else {
                0.
            };
        let drag = 0.012 * speed * speed;
        let speed = (speed + (thrust - drag - self.pitch * 11.) * DT).clamp(6., 42.);
        let (s, c) = libm::sincosf(self.yaw);
        let lift = self.pitch * speed * 0.67 - 1.6;
        self.velocity = [
            s * speed,
            self.velocity[1] + (lift - self.velocity[1]) * DT * 2.3,
            -c * speed,
        ];
        self.fly_step(w);
    }
    fn fly_step(&mut self, w: &impl Blocks) {
        let old = self.impacts;
        self.integrate(w, false, [false; 3]);
        if self.grounded || old != self.impacts {
            self.switch(Mode::Walk);
        }
    }
    pub fn launch_route(&mut self, t: Terrain, name: &str) {
        let (mut x, mut z, mut altitude) = (8, 8, 82);
        match name {
            "summit" => {
                let mut peak = 0;
                for a in (-256..256).step_by(16) {
                    for b in (-256..256).step_by(16) {
                        let y = t.ground(a, b).surface();
                        if y > peak {
                            peak = y;
                            x = a;
                            z = b;
                        }
                    }
                }
                altitude = peak + 8;
            }
            "high" => altitude = 200,
            "turn" => altitude = 94,
            "dive" => altitude = 136,
            "frontier" => altitude = 100,
            "forest" | "coast" => {
                let mut best = -1;
                let forest = name == "forest";
                for a in (-160..160).step_by(16) {
                    let mut score = 0;
                    for b in (-128..0).step_by(4) {
                        let ok = if forest {
                            let c = t.column(a, b);
                            c.crown > c.ground
                        } else {
                            (t.ground(a - 12, b).visible() == WATER)
                                != (t.ground(a + 12, b).visible() == WATER)
                        };
                        score += ok as i32;
                    }
                    if score > best {
                        best = score;
                        x = a;
                    }
                }
                z = 0;
                altitude = (0..120).map(|i| t.column(x, -i).crest()).max().unwrap() + 11;
            }
            _ => {}
        }
        self.base = key(x, z);
        self.pos = [
            x.rem_euclid(16) as f32 + 0.5,
            altitude as f32,
            z.rem_euclid(16) as f32 + 0.5,
        ];
        self.yaw = 0.;
        self.pitch = if name == "high" { -0.78 } else { -0.42 };
        self.switch(Mode::Glide);
        self.velocity = [0., 0., -30.];
    }
    pub fn auto(&mut self, w: &impl Blocks, name: &str, tick: u32) {
        if self.mode != Mode::Glide {
            self.tick(w, Input::default(), 0);
            return;
        }
        let t = tick as f32 * DT;
        let (speed, vy) = match name {
            "summit" => (21., -5.),
            "turn" => {
                self.yaw = t * 1.6;
                (30., 0.)
            }
            "dive" => {
                self.pitch = -1.03;
                (20., -35.)
            }
            "frontier" => {
                self.yaw = 0.7853982;
                (46., 0.)
            }
            "coast" => (24., 0.),
            "forest" => (25., 0.),
            _ => (30., 0.),
        };
        let (s, c) = libm::sincosf(self.yaw);
        self.velocity = [speed * s, vy, -speed * c];
        self.fly_step(w);
    }
}
#[test]
fn challenge_and_impact() {
    let t = Terrain::classic(7);
    for route in ROUTES {
        let mut p = Player::spawn(&t, [0, 0]);
        p.launch_route(t, route);
        let start = p.xyz();
        for i in 0..600 {
            p.auto(&t, route, i);
            assert!(!p.blocked(&t, p.pos));
        }
        if route == "high" {
            assert_eq!(p.xyz(), [start[0], 200, start[2] - 300]);
        }
        if route == "dive" {
            assert_eq!(p.mode, Mode::Walk);
        }
    }
}
#[test]
fn drag_and_steering() {
    let t = Terrain::classic(73);
    let mut p = Player::spawn(&t, [0; 2]);
    p.launch_route(t, "high");
    p.pitch = 0.;
    for _ in 0..60 {
        p.steer(
            &t,
            Input {
                keys: R,
                x: 30,
                y: 0,
            },
        );
    }
    assert!(p.airspeed() > 30. && p.yaw > 0.);
    for _ in 0..60 {
        p.steer(
            &t,
            Input {
                keys: L,
                x: 0,
                y: -90,
            },
        );
    }
    assert!(p.airspeed() < 30. && p.velocity[1] > 0.);
}

// Keep the integer chunk and the local offset separate near the world limit.
#[derive(Debug, Copy, Clone, PartialEq)]
struct Launch {
    base: [i32; 2],
    offset: [f32; 2],
}

impl Launch {
    fn distance(self, p: Player) -> u32 {
        let x = (p.base[0] - self.base[0]) as f32 * 16. + p.pos[0] - self.offset[0];
        let z = (p.base[1] - self.base[1]) as f32 * 16. + p.pos[2] - self.offset[1];
        (libm::sqrtf(x * x + z * z) as u32).min(100)
    }
}

/// A standing-start sprint measured by horizontal displacement across chunk boundaries.
#[derive(Default, Debug, PartialEq)]
pub struct Sprint {
    start: Option<Launch>,
    pub elapsed: u32,
    pub metres: u32,
    pub best: u32,
    pub burn: u8,
}
impl Sprint {
    pub fn start(&mut self, p: Player) {
        self.start = Some(Launch {
            base: p.base,
            offset: [p.pos[0], p.pos[2]],
        });
        self.elapsed = 0;
        self.metres = 0;
        self.burn = 0;
    }
    pub(crate) fn end_flight(&mut self) {
        self.start = None;
        self.burn = 0;
        self.elapsed = 0;
        self.metres = 0;
    }
    pub fn advance(&mut self, p: Player) {
        if p.mode != Mode::Glide {
            self.end_flight();
            return;
        }
        let Some(a) = self.start else { return };
        self.elapsed = self.elapsed.saturating_add(1);
        self.metres = a.distance(p);
        if self.metres == 100 {
            if self.best == 0 || self.elapsed < self.best {
                self.best = self.elapsed;
            }
            self.start = None;
        }
    }

    // Derive distance from the same position used by normal flight. A best
    // time can outlive the flight, while the charge and timer cannot.
    pub(crate) fn resume(&mut self, p: Player, creative: bool) -> bool {
        if p.mode != Mode::Glide && (self.burn != 0 || self.elapsed != 0 || self.start.is_some()) {
            return false;
        }
        if self.burn >= 45 || (creative && self.burn != 0) {
            return false;
        }
        if let Some(launch) = self.start {
            self.metres = launch.distance(p);
            self.metres < 100 && (self.elapsed > 0 || self.metres == 0)
        } else if self.elapsed > 0 {
            self.metres = 100;
            self.best != 0 && self.best <= self.elapsed
        } else {
            true
        }
    }
}

impl Value for Sprint {
    fn put(&self, bytes: &mut alloc::vec::Vec<u8>) {
        self.best.put(bytes);
        self.elapsed.put(bytes);
        self.burn.put(bytes);
        self.start.is_some().put(bytes);
        if let Some(launch) = self.start {
            launch.base.put(bytes);
            launch.offset.put(bytes);
        }
    }
    fn read(data: &mut &[u8]) -> Result<Self, crate::save::Error> {
        let best = u32::read(data)?;
        let elapsed = u32::read(data)?;
        let burn = u8::read(data)?;
        let start = if bool::read(data)? {
            let base = <[i32; 2]>::read(data)?;
            let offset = <[f32; 2]>::read(data)?;
            if base
                .iter()
                .any(|v| v.unsigned_abs() > crate::terrain::LIMIT as u32 / 16)
                || offset.iter().any(|v| !(0.0..16.0).contains(v))
            {
                return Err(crate::save::Error::Invalid);
            }
            Some(Launch { base, offset })
        } else {
            None
        };
        Ok(Self {
            best,
            elapsed,
            burn,
            start,
            metres: 0,
        })
    }
}

#[test]
fn timed_sail_with_consumable_thrust() {
    use crate::{
        life::{BOOST, SAIL},
        play::Game,
    };
    let mut g = Game::new(Terrain::islands(7));
    g.bag.creative = false;
    g.tick(Input {
        keys: UP,
        ..Default::default()
    });
    assert_ne!(g.player.mode, Mode::Glide);
    g.player.pos[1] = 82.;
    g.bag.add(SAIL, 1);
    g.bag.add(BOOST, 2);
    g.paused = true;
    g.selected = 5;
    g.tick(Input {
        keys: TRIANGLE,
        ..Default::default()
    });
    assert_eq!(g.player.mode, Mode::Glide);
    for _ in 0..450 {
        g.tick(Input {
            keys: R,
            ..Default::default()
        });
    }
    assert_eq!(g.bag.count(BOOST), 1);
    assert_eq!(g.sprint.metres, 100);
    assert!((180..400).contains(&g.sprint.best));
    assert!(g.player.base[1] < -5);
    let [x, y, z] = g.player.xyz();
    for dy in -2..=2 {
        g.modify([x, y + dy, z - 2], 3);
    }
    for _ in 0..10 {
        g.tick(Input::default());
    }
    assert_eq!(g.player.mode, Mode::Walk);
    assert!(g.life.hp < 20);
}

#[test]
fn reload_mid_sprint_keeps_thrust_clock_and_exact_finish() {
    use crate::{
        life::{BOOST, SAIL},
        play::Game,
        save,
    };
    let mut g = Game::new(Terrain::islands(7));
    g.bag.creative = false;
    g.bag.add(SAIL, 1);
    g.bag.add(BOOST, 2);
    g.player.pos[1] = 130.;
    g.player.base = [-272, -204];
    g.paused = true;
    g.selected = 5;
    g.tick(Input {
        keys: TRIANGLE,
        ..Default::default()
    });
    for i in 0..18 {
        g.tick(Input {
            keys: if i == 0 { R } else { 0 },
            ..Default::default()
        });
    }
    assert_eq!(g.sprint.burn, 27);
    let mid = save::encode(&g, 1);
    let mut restored = Game::new(Terrain::classic(3));
    save::decode(&mid).unwrap().restore(&mut restored);
    assert_eq!(restored.sprint.burn, 27);
    assert_eq!(restored.sprint.elapsed, 18);
    assert_eq!(restored.sprint.metres, g.sprint.metres);
    restored.paused = false;
    for _ in 0..440 {
        g.tick(Input::default());
        restored.tick(Input::default());
        assert_eq!(restored.player, g.player);
        assert_eq!(restored.sprint.metres, g.sprint.metres);
        assert_eq!(restored.sprint.elapsed, g.sprint.elapsed);
    }
    assert_eq!(restored.sprint.metres, 100);
    assert!(restored.sprint.best > 0);
    assert_eq!(restored.bag.count(BOOST), 1);
    assert_eq!(save::encode(&restored, 2), save::encode(&g, 2));
    let best = g.sprint.best;
    save::decode(&save::encode(&g, 2))
        .unwrap()
        .restore(&mut restored);
    assert_eq!((restored.sprint.metres, restored.sprint.best), (100, best));
    restored.paused = false;
    restored.tick(Input {
        keys: UP,
        ..Default::default()
    });
    save::decode(&save::encode(&restored, 3))
        .unwrap()
        .restore(&mut restored);
    assert_eq!((restored.sprint.elapsed, restored.sprint.best), (0, best));
}

#[test]
fn malformed_race_state_falls_back_and_inactive_saves_remain_compatible() {
    use crate::{
        play::Game,
        save::{self, Error, LoadState},
    };
    let mut g = Game::new(Terrain::classic(7));
    assert_eq!(save::encode(&g, 1).len(), save::BASE);
    g.player.glide();
    let old = save::encode(&g, 1);
    assert_eq!(save::decode(&old).unwrap().sprint, Sprint::default());
    g.sprint.start(g.player);
    let valid = save::encode(&g, 1);
    assert_eq!(valid.len(), save::BASE + 31);
    assert_eq!(save::decode(&valid).unwrap().sprint, g.sprint);
    let check = |g: &Game| {
        let malformed = save::encode(g, 2);
        let (i, selected, state) = save::newest([Some(&valid), Some(&malformed)]).unwrap();
        assert_eq!(
            (i, selected.sequence, state),
            (0, 1, LoadState::Recovered(Error::Invalid))
        );
    };
    g.sprint.burn = 1; // Creative flight never consumes a boost.
    check(&g);
    g.bag.creative = false;
    g.sprint.burn = 45;
    check(&g);
    g.sprint.burn = 0;
    for value in [f32::NAN, f32::INFINITY, -1., 16.] {
        g.sprint.start(g.player);
        g.sprint.start.as_mut().unwrap().offset[1] = value;
        check(&g);
    }
    for x in [i32::MIN, i32::MAX, -8, 8] {
        g.sprint.start(g.player);
        g.sprint.start.as_mut().unwrap().base[0] = x;
        check(&g);
    }
    g.sprint.start(g.player);
    g.player.switch(Mode::Walk);
    check(&g);
    g.sprint.end_flight();
    g.player.glide();
    g.sprint.elapsed = 320;
    check(&g);
    g.sprint.best = 321;
    check(&g);
    g.sprint.best = 275;
    let completed = save::encode(&g, 3);
    assert_eq!(save::decode(&completed).unwrap().sprint.metres, 100);
}

#[test]
fn pause_and_style_change_cannot_reuse_remaining_boost() {
    use crate::{play::Game, save};
    let mut g = Game::new(Terrain::islands(7));
    g.player.pos[1] = 140.;
    g.player.glide();
    g.bag.creative = false;
    g.sprint.burn = 11;
    g.sprint.best = 291;
    let bytes = save::encode(&g, 5);
    save::decode(&bytes).unwrap().restore(&mut g);
    assert_eq!(g.sprint.burn, 11);
    g.selected = 1;
    g.tick(Input {
        keys: TRIANGLE,
        ..Input::default()
    });
    assert!(g.bag.creative);
    assert_eq!((g.sprint.burn, g.sprint.best), (0, 291));
    assert!(save::decode(&save::encode(&g, 6)).is_ok());
}
