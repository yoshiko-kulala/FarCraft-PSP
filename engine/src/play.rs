use crate::{
    input::*,
    simulation::{Blocks, Mode, Player},
    terrain::{Terrain, Tile},
};
/// Short-lived collision cache. Full terrain queries remain the reference.
pub struct Local<'a> {
    pub terrain: Terrain,
    pub tile: &'a Tile,
    pub origin: [i32; 2],
}
impl Blocks for Local<'_> {
    fn block(&self, x: i32, y: i32, z: i32) -> u8 {
        let (a, b) = (x - self.origin[0], z - self.origin[1]);
        if (-1..=16).contains(&a) && (-1..=16).contains(&b) {
            self.tile.col(a, b).block(y)
        } else {
            self.terrain.block(x, y, z)
        }
    }
}
pub struct Game {
    pub terrain: Terrain,
    pub player: Player,
    pub paused: bool,
    pub debug: bool,
    pub quit: bool,
    pub ticks: u32,
    pub selected: usize,
    pub route_name: Option<&'static str>,
    pub old: u16,
    pub tile: Tile,
    pub origin: [i32; 2],
    acc: u32,
}
impl Game {
    pub fn new(t: Terrain) -> Self {
        let mut tile = Tile::default();
        tile.generate(t, 0, 0);
        let player = Player::spawn(
            &Local {
                terrain: t,
                tile: &tile,
                origin: [0; 2],
            },
            [0; 2],
        );
        Self {
            terrain: t,
            player,
            paused: false,
            debug: false,
            quit: false,
            ticks: 0,
            selected: 0,
            route_name: None,
            old: 0,
            tile,
            origin: [0; 2],
            acc: 0,
        }
    }
    pub fn route(&mut self, route: &'static str) {
        self.route_name = Some(route);
        self.player.launch_route(self.terrain, route);
        self.ticks = 0;
    }
    pub fn advance(&mut self, us: u32, mut input: impl FnMut(u32) -> Input) {
        self.acc += us.min(250_000) * 60;
        while self.acc >= 1_000_000 {
            self.acc -= 1_000_000;
            let pad = input(self.ticks);
            self.tick(pad);
        }
    }
    pub fn tick(&mut self, pad: Input) {
        let pressed = pad.keys & !self.old;
        self.old = pad.keys;
        if pressed & START != 0 {
            self.paused = !self.paused;
            self.selected = 0;
            return;
        }
        if self.paused {
            if pressed & UP != 0 {
                self.selected = (self.selected + 3) % 4;
            }
            if pressed & DOWN != 0 {
                self.selected = (self.selected + 1) % 4;
            }
            if self.selected == 2 {
                if pressed & LEFT != 0 {
                    self.player.sensitivity = (self.player.sensitivity - 1).max(1);
                }
                if pressed & RIGHT != 0 {
                    self.player.sensitivity = (self.player.sensitivity + 1).min(6);
                }
            }
            if pressed & CROSS != 0 {
                match self.selected {
                    0 => self.paused = false,
                    1 => {
                        self.player.switch(if self.player.mode == Mode::Walk {
                            Mode::Fly
                        } else {
                            Mode::Walk
                        });
                        self.paused = false;
                    }
                    2 => self.player.sensitivity = self.player.sensitivity % 6 + 1,
                    _ => self.quit = true,
                }
            }
            return;
        }
        if pressed & SELECT != 0 {
            self.debug = !self.debug;
        }
        let key = self.player.base.map(|v| v * 16);
        if key != self.origin {
            self.tile.generate(self.terrain, key[0], key[1]);
            self.origin = key;
        }
        let blocks = Local {
            terrain: self.terrain,
            tile: &self.tile,
            origin: key,
        };
        if let Some(name) = self.route_name {
            self.player.auto(&blocks, name, self.ticks);
        } else {
            if pressed & UP != 0 {
                if self.player.mode == Mode::Glide {
                    self.player.switch(Mode::Walk);
                } else {
                    self.player.glide();
                }
            }
            self.player.tick(&blocks, pad, pressed);
        }
        self.ticks = self.ticks.wrapping_add(1);
    }
}
#[test]
fn replay_at_multiple_frame_rates_and_pause() {
    let mut a = Game::new(Terrain(73));
    let mut b = Game::new(Terrain(73));
    for _ in 0..200 {
        a.advance(20_000, Input::demo);
    }
    for _ in 0..80 {
        b.advance(50_000, Input::demo);
    }
    assert_eq!(a.ticks, 240);
    assert_eq!(a.player, b.player);
    let click = |g: &mut Game, k| {
        g.tick(Input {
            keys: k,
            ..Input::default()
        });
        g.tick(Input::default())
    };
    let before = a.player;
    click(&mut a, START);
    for _ in 0..50 {
        a.tick(Input::demo(0));
    }
    assert_eq!(a.player, before);
    click(&mut a, DOWN);
    click(&mut a, CROSS);
    assert_eq!(a.player.mode, Mode::Fly);
    click(&mut a, START);
    click(&mut a, UP);
    click(&mut a, CROSS);
    assert!(a.quit);
}
