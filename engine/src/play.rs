use crate::{
    edit::{self, Edits, Hit, MATERIALS},
    input::*,
    inventory::{pack_cursor, pack_item, PACK_LEN},
    simulation::{Blocks, Mode, Player},
    stream::Key,
    terrain::{Terrain, Tile},
};
use alloc::vec::Vec;
/// Short-lived collision cache. Full terrain queries remain the reference.
pub struct Local<'a> {
    pub terrain: Terrain,
    pub tile: &'a Tile,
    pub edits: &'a Edits,
    pub origin: [i32; 2],
}
impl Blocks for Local<'_> {
    fn block(&self, x: i32, y: i32, z: i32) -> u8 {
        if y >= crate::terrain::HEIGHT {
            return 0;
        }
        if let Some(m) = self.edits.get([x, y, z]) {
            return m;
        }
        let (a, b) = (x - self.origin[0], z - self.origin[1]);
        if (-1..=16).contains(&a) && (-1..=16).contains(&b) {
            self.tile.col(a, b).block(y)
        } else {
            self.terrain.block(x, y, z)
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CampStatus {
    Available,
    Registered,
    Blocked,
    HomeBlocked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Save,
    Load(Option<crate::save::Choice>),
    Create,
    Benchmark,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    ConfirmLoad,
    ConfirmSave(crate::save::Revision),
    ConfirmCreate,
    Created,
    Trial(crate::trial::Result),
    Stopped,
    Power,
    Memory,
    Saved,
    Loaded,
    Recovered,
    ProtectedBackup,
    Choose([crate::save::Revision; 2]),
    Conflict(crate::save::Branch),
    Failed(crate::save::Error),
}
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum TargetState {
    Block,
    Vehicle(u32),
    Stock(u8, u16),
}
/// The host derives these targets from its own world snapshots. An empty
/// view cannot authorize an action on a newly appeared surface.
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) enum BuildView {
    #[default]
    Local,
    Remote(Option<(Hit, u8, TargetState)>),
}
impl BuildView {
    pub(crate) fn at(game: &Game, hit: Option<Hit>) -> Self {
        Self::Remote(hit.map(|h| {
            let m = game.block(h.cell);
            let state = if crate::rail::track(m) {
                game.cart_on(h.cell)
                    .map(|cart| TargetState::Vehicle(cart.id))
            } else if crate::depot::container(m) {
                game.sim
                    .node(h.cell)
                    .map(|n| TargetState::Stock(n.item, n.count))
            } else {
                None
            };
            (h, m, state.unwrap_or(TargetState::Block))
        }))
    }
    fn matches(self, g: &Game) -> bool {
        // Placing next to a working pipe does not depend on its contents.
        if let Self::Remote(Some((hit, kind, TargetState::Stock(..)))) = self {
            return g.hit == Some(hit) && g.block(hit.cell) == kind;
        }
        self == Self::Local || self == Self::at(g, g.hit)
    }
    fn can_use(self, g: &Game) -> bool {
        // UP means supply on an empty container and withdraw on a full
        // one. A filter always sets its rule regardless of the current stack.
        if matches!(self, Self::Remote(Some((_, crate::depot::FILTER, _)))) {
            return self.matches(g);
        }
        self == Self::Local || self == Self::at(g, g.hit)
    }
    fn stocked(self) -> bool {
        matches!(self, Self::Remote(Some((_, _, TargetState::Stock(_, 1..)))))
    }
}
/// Transient progress belongs to one block, never to its replacement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mining {
    pub cell: edit::Cell,
    pub material: u8,
    pub ticks: u8,
}
const MENU: usize = 7;
pub struct Game {
    pub(crate) ride_motion: Option<crate::rail::Motion>,
    pub visitors: Vec<edit::Cell>,
    // Host-side bounds, refreshed once per seat. Wire positions remain integral.
    pub(crate) peer_bounds: Vec<(edit::Cell, edit::Cell)>,
    pub visitor: bool,
    pub sprint: crate::flight::Sprint,
    pub life: crate::life::Life,
    pub mining: Option<Mining>,
    // A received bar is visual only. It can never advance a local dig.
    pub(crate) guest_mining: Option<u8>,
    aim_dirty: bool,
    pub sim: crate::dynamics::Sim,
    pub world: usize,
    pub save_target: usize,
    pub target: usize,
    pub seed_choice: usize,
    pub action: Option<Action>,
    pub notice: Option<Notice>,
    pub terrain: Terrain,
    pub player: Player,
    pub paused: bool,
    pub debug: bool,
    // A local display choice. Never encoded in world saves or room state.
    #[cfg(feature = "play-water")]
    pub water_effects: bool,
    pub quit: bool,
    pub sun_offset: u32,
    pub ticks: u32,
    pub selected: usize,
    pub route_name: Option<&'static str>,
    pub old: u16,
    pub tile: Tile,
    pub origin: [i32; 2],
    pub edits: Edits,
    pub building: bool,
    pub hit: Option<Hit>,
    pub material: usize,
    pub bag: crate::inventory::Bag,
    pub panel: bool,
    // Feedback belongs to this menu interaction, never to a save.
    pub crafted: Option<u8>,
    pub(crate) chest: Option<crate::depot::Chest>,
    pub cursor: usize,
    pub pending: Vec<(Key, u8)>,
    pub edit_count: u32,
    consumed_buttons: u16,
    build_jump_held: bool,
    repeat: u8,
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
                edits: &Edits::default(),
                origin: [0; 2],
            },
            [0; 2],
        );
        Self {
            terrain: t,
            visitors: Vec::new(),
            peer_bounds: Vec::new(),
            ride_motion: None,
            visitor: false,
            sim: Default::default(),
            life: Default::default(),
            sprint: Default::default(),
            mining: None,
            guest_mining: None,
            aim_dirty: false,
            world: 0,
            save_target: 0,
            target: 0,
            seed_choice: 0,
            action: None,
            notice: None,
            player,
            paused: false,
            debug: false,
            #[cfg(feature = "play-water")]
            water_effects: false,
            quit: false,
            sun_offset: 0,
            ticks: 0,
            selected: 0,
            route_name: None,
            old: 0,
            tile,
            origin: [0; 2],
            acc: 0,
            edits: Edits::default(),
            building: false,
            hit: None,
            material: 0,
            bag: Default::default(),
            panel: false,
            crafted: None,
            chest: None,
            cursor: 0,
            pending: Vec::new(),
            edit_count: 0,
            consumed_buttons: 0,
            build_jump_held: false,
            repeat: 0,
        }
    }
    pub fn has_glider(&self) -> bool {
        self.bag.creative || self.bag.count(crate::life::SAIL) > 0
    }
    /// Use the same foot cell as the walk controller, including edits
    /// and the first tick after leaving the cached collision tile.
    pub fn can_swim(&self) -> bool {
        if self.player.mode != Mode::Walk || self.rider().is_some() {
            return false;
        }
        let [x, y, z] = self.player.xyz();
        let blocks = Local {
            terrain: self.terrain,
            tile: &self.tile,
            edits: &self.edits,
            origin: self.origin,
        };
        matches!(
            blocks.block(x, y, z),
            crate::fluid::WATER | crate::fluid::STREAM
        )
    }
    pub fn seed(&self) -> u32 {
        [7, 73, 971, 3419, 8111, 54321][self.seed_choice]
    }
    pub fn bind(&mut self, id: usize) {
        self.world = id;
        self.save_target = id;
        self.target = id;
    }
    pub fn sun(&self) -> u32 {
        self.ticks.wrapping_add(self.sun_offset)
    }
    pub fn block(&self, [x, y, z]: edit::Cell) -> u8 {
        self.edits
            .get([x, y, z])
            .unwrap_or_else(|| self.terrain.block(x, y, z))
    }
    fn dirty(&mut self, key: Key, mask: u8) {
        if let Some((_, v)) = self.pending.iter_mut().find(|(k, _)| *k == key) {
            *v |= mask;
        } else {
            self.pending.push((key, mask));
        }
    }
    pub fn modify(&mut self, cell: edit::Cell, m: u8) -> bool {
        if crate::rail::track(self.block(cell)) && self.occupied(crate::dynamics::above(cell)) {
            return false;
        }
        if self.edits.get(cell) == Some(crate::motion::HEAD)
            || self.sim.node(cell).is_some_and(|n| {
                matches!(n.kind, crate::motion::GRIP | crate::motion::RAM) && n.flags & 1 != 0
            })
        {
            return false;
        }
        if self.player.overlaps(cell) || self.other_at(cell) {
            return false;
        }
        if self.sim.active(self.player.base).any(|b| b.cell == cell) {
            return false;
        }
        self.replace(cell, m, self.bag.facing)
    }
    fn sky_below(&self, [x, y, z]: edit::Cell) -> u8 {
        let below = (1 << (y / 16)) - 1;
        // A guest can receive several changes to the same column at once.
        // Only rely on a stable lower block for local, single-cell changes.
        if !cfg!(feature = "lamp-floor") || self.visitor || below == 0 {
            return below;
        }
        let column = self.edits.region(crate::stream::key(x, z));
        let end = column.partition_point(|c| c.cell[1] < y);
        let Some(base) = column[..end]
            .iter()
            .rev()
            .find(|c| c.cell[0] == x && c.cell[2] == z && c.material != 0)
        else {
            return below;
        };
        // The highest vertex of section n is 16*(n+1). Both ceilings
        // exceed vertex_y + 1 below this base, even at a four-way corner.
        let clean = (base.cell[1] - 2).max(0) / 16;
        below & !((1 << clean) - 1)
    }
    pub fn changed(&mut self, cell: edit::Cell, old: Option<u8>) {
        self.aim_dirty = true;
        if self.mining.is_some_and(|m| m.cell == cell) {
            self.mining = None;
        }
        let [x, y, z] = cell;
        let mut mask = edit::sections(y);
        if self.terrain.islands && cfg!(feature = "lamp-reach") {
            // A solid override higher in this column prevents a change
            // in direct sky illumination below the current block.
            let k = crate::stream::key(x, z);
            let covered = self
                .edits
                .region(k)
                .iter()
                .rev()
                .take_while(|c| c.cell[1] > y)
                .any(|c| c.cell[0] == x && c.cell[2] == z && c.material != 0);
            if !covered {
                mask |= self.sky_below(cell);
            }
            // Light can take at most seven axial steps. Every changed
            // path passes through this cell, consuming at least the
            // Manhattan distance to the closest source. Include the
            // previous source when removing a lamp.
            let mut distance = if old.is_some_and(|v| self.terrain.emits(v)) {
                0
            } else {
                8
            };
            crate::light::lamps(self.terrain, &self.edits, k, |p| {
                let d = (x - p[0]).abs() + (y - p[1]).abs() + (z - p[2]).abs();
                distance = distance.min(d);
            });
            if distance <= 7 {
                crate::light::affected(cell, 7 - distance, |k, lit| self.dirty(k, lit));
            }
        } else if self.terrain.islands {
            mask |= self.sky_below(cell);
            let mut near = old.is_some_and(|v| self.terrain.emits(v));
            crate::light::lamps(self.terrain, &self.edits, crate::stream::key(x, z), |p| {
                near |= (0..3).map(|i| (cell[i] - p[i]).abs()).sum::<i32>() <= 7;
            });
            if near {
                for h in y - 8..=y + 8 {
                    mask |= edit::sections(h);
                }
                for a in (x - 8).div_euclid(16)..=(x + 8).div_euclid(16) {
                    for b in (z - 8).div_euclid(16)..=(z + 8).div_euclid(16) {
                        self.dirty([a, b], mask);
                    }
                }
            }
        }
        edit::affected(cell, |k| self.dirty(k, mask));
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
    pub(crate) fn crosshair(&self) -> Option<Hit> {
        if !self.building {
            return None;
        }
        edit::ray(&self.local_blocks(), self.player)
    }
    // A nearer block can appear in front of the current target. Recast
    // once after a batch of changes, including when the old ray missed.
    pub(crate) fn refresh_aim(&mut self) {
        self.aim_dirty = false;
        self.hit = self.crosshair();
        if let Some(m) = self.mining {
            if self.hit.map(|h| h.cell) != Some(m.cell) || self.block(m.cell) != m.material {
                self.mining = None;
            }
        }
    }
    fn local_blocks(&self) -> Local<'_> {
        Local {
            terrain: self.terrain,
            tile: &self.tile,
            edits: &self.edits,
            origin: self.origin,
        }
    }
    /// What the yellow outline encloses and how much is already in the pack.
    /// Machines have their own panels. Flowing cells do not yield an item.
    pub fn gathering(&self) -> Option<(u8, u16)> {
        if !self.building || self.bag.creative {
            return None;
        }
        let [x, y, z] = self.hit?.cell;
        let item = self.local_blocks().block(x, y, z);
        (1..=crate::fluid::LAVA)
            .contains(&item)
            .then(|| (item, self.bag.count(item)))
    }
    /// Registration only. Respawn checks the surroundings again on death.
    pub fn camp_registered(&self) -> Option<bool> {
        if !self.building || self.bag.creative {
            return None;
        }
        let cell = self.hit?.cell;
        (self.edits.get(cell) == Some(crate::life::CAMP)).then_some(self.life.home == cell)
    }

    /// Describe the current column, including a falling stream above it.
    /// Respawn still checks incoming lava and visitor landing rules.
    pub fn camp_status(&self) -> Option<CampStatus> {
        let registered = self.camp_registered()?;
        let open = self.clear_camp(self.hit?.cell);
        Some(match (registered, open) {
            (false, true) => CampStatus::Available,
            (true, true) => CampStatus::Registered,
            (false, false) => CampStatus::Blocked,
            (true, false) => CampStatus::HomeBlocked,
        })
    }

    /// Keep placement hints off during a held dig, including the tick
    /// when the target changed and there is no progress bar to draw.
    pub fn digging(&self) -> bool {
        self.building
            && !self.bag.creative
            && !self.panel
            && !self.paused
            && (self.guest_mining.is_some() || self.old & !self.consumed_buttons & (L | R) == L)
    }
    pub fn mining_percent(&self) -> u8 {
        self.guest_mining.unwrap_or_else(|| {
            self.mining.map_or(0, |m| {
                (100 * u16::from(m.ticks) / u16::from(self.mining_time(m.material))) as u8
            })
        })
    }
    fn dig(&mut self, cell: edit::Cell) -> bool {
        let material = self.block(cell);
        if self.requires_pail(cell, material) || self.full_drop(material).is_some() {
            self.mining = None;
            return false;
        }
        let needed = self.mining_time(material);
        let ticks = self
            .mining
            .filter(|m| m.cell == cell && m.material == material)
            .map_or(1, |m| m.ticks + 1);
        self.mining = (ticks < needed).then_some(Mining {
            cell,
            material,
            ticks,
        });
        ticks >= needed
    }
    pub fn tick(&mut self, pad: Input) {
        self.tick_with_view(pad, BuildView::Local);
    }
    pub(crate) fn tick_with_view(&mut self, pad: Input, view: BuildView) {
        // The previous chord can continue only through uninterrupted play.
        // A menu transition or releasing either shoulder cancels the hold.
        let holding_jump = self.build_jump_held && pad.keys & (L | R) == (L | R);
        self.build_jump_held = false;
        let pressed = pad.keys & !self.old;
        self.old = pad.keys;
        // A press that closes the pack or pause menu belongs to that UI
        // until released. Keep unrelated controls responsive meanwhile.
        if self.panel || self.paused || pressed & (START | SELECT) != 0 {
            self.mining = None;
        }
        if self.panel || self.paused {
            self.consumed_buttons = pad.keys;
        } else {
            self.consumed_buttons &= pad.keys;
        }
        if !self.panel || pressed != 0 {
            self.crafted = None;
        }
        if self.panel {
            if let Some(chest) = self.chest() {
                self.chest_input(chest, pressed);
                return;
            }
            if pressed & START != 0 {
                let item = pack_item(self.cursor);
                if self.craft(item) {
                    self.crafted = Some(item);
                }
                return;
            }
            if pressed & (SELECT | CIRCLE) != 0 {
                self.panel = false;
                return;
            }
            let n = PACK_LEN;
            if pressed & L != 0 {
                self.cursor = self.cursor.saturating_sub(15);
            }
            if pressed & R != 0 {
                self.cursor = (self.cursor + 15).min(n - 1);
            }
            let delta = match pressed & (UP | DOWN | RIGHT | LEFT) {
                UP => -3,
                DOWN => 3,
                LEFT => -1,
                RIGHT => 1,
                _ => 0,
            };
            self.cursor = (self.cursor as i32 + delta).rem_euclid(n as i32) as usize;
            if pressed & TRIANGLE != 0 {
                self.bag.facing = (self.bag.facing + 1) % 4;
            }
            if pressed & SQUARE != 0 {
                let m = pack_item(self.cursor);
                let p = crate::pulse::ahead(self.player.xyz(), self.bag.facing);
                if self.block(p) == 0
                    && (self.bag.creative || self.bag.count(m) > 0)
                    && self.drop_stack(p, m, 1)
                    && !self.bag.creative
                {
                    self.bag.take(m, 1);
                }
            }
            if pressed & CROSS != 0 {
                self.bag.bar[self.material] = pack_item(self.cursor);
                self.panel = false;
            }
            return;
        }
        if pressed & START != 0 {
            self.paused = !self.paused;
            self.target = self.world;
            self.save_target = self.world;
            self.selected = 0;
            self.notice = None;
            return;
        }
        if self.paused {
            if let Some(Notice::Choose(records)) = self.notice {
                if pressed & (UP | DOWN | LEFT | RIGHT) != 0 {
                    // Discard the pending choice before moving between slots.
                    self.notice = None;
                    return;
                }
                let branch = match pressed {
                    CROSS => crate::save::Branch::First,
                    R => crate::save::Branch::Second,
                    _ => return,
                };
                self.action = Some(Action::Load(Some(crate::save::Choice { records, branch })));
                return;
            }
            if pressed & (UP | DOWN | LEFT | RIGHT) != 0 {
                self.notice = None;
            }
            if pressed & UP != 0 {
                self.selected = (self.selected + MENU - 1) % MENU;
            }
            if pressed & DOWN != 0 {
                self.selected = (self.selected + 1) % MENU;
            }
            if self.selected == 5
                && pressed & TRIANGLE != 0
                && self.rider().is_none()
                && (self.bag.creative || self.bag.count(crate::life::SAIL) > 0)
            {
                self.building = false;
                self.paused = false;
                self.player.glide();
                self.sprint.start(self.player);
                return;
            }
            if self.selected == 1 && pressed & TRIANGLE != 0 && self.rider().is_none() {
                self.bag.creative = !self.bag.creative;
                self.sprint.end_flight();
                if !self.bag.creative {
                    self.player.switch(Mode::Walk);
                }
            }
            if self.selected == 3 {
                if pressed & LEFT != 0 {
                    self.save_target = (self.save_target + 2) % 3;
                }
                if pressed & RIGHT != 0 {
                    self.save_target = (self.save_target + 1) % 3;
                }
            } else {
                self.save_target = self.world;
            }
            if self.selected == 4 {
                if pressed & LEFT != 0 {
                    self.target = (self.target + 2) % 3;
                }
                if pressed & RIGHT != 0 {
                    self.target = (self.target + 1) % 3;
                }
                if pressed & TRIANGLE != 0 {
                    self.seed_choice = (self.seed_choice + 1) % 6;
                    self.notice = None;
                }
                if pressed & SQUARE != 0 {
                    if self.notice == Some(Notice::ConfirmCreate) {
                        self.action = Some(Action::Create);
                    } else {
                        self.notice = Some(Notice::ConfirmCreate);
                    }
                    return;
                }
            }
            if self.selected == 2 && pressed & R != 0 && self.bag.creative {
                self.sun_offset = (self.sun_offset + crate::light::DAY / 2) % crate::light::DAY;
            }
            if self.selected == 2 {
                #[cfg(feature = "play-water")]
                if pressed == SELECT && pad.keys == SELECT {
                    self.water_effects = !self.water_effects;
                }
                if pressed & TRIANGLE != 0 {
                    self.bag.invert = !self.bag.invert;
                }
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
                        if self.rider().is_some() {
                            self.board([0; 3]);
                            self.paused = false;
                            return;
                        }
                        if !self.bag.creative {
                            self.paused = false;
                            return;
                        }
                        self.sprint.end_flight();
                        self.player.switch(if self.player.mode == Mode::Walk {
                            Mode::Fly
                        } else {
                            Mode::Walk
                        });
                        self.paused = false;
                    }
                    2 => self.player.sensitivity = self.player.sensitivity % 6 + 1,
                    3 => self.action = Some(Action::Save),
                    4 => {
                        if self.notice == Some(Notice::ConfirmLoad) {
                            self.action = Some(Action::Load(None))
                        } else {
                            self.notice = Some(Notice::ConfirmLoad);
                        }
                    }
                    5 => self.action = Some(Action::Benchmark),
                    _ => self.quit = true,
                }
            }
            return;
        }
        if pressed & SELECT != 0 {
            if self.building {
                self.panel = true;
                self.chest = if view.matches(self) {
                    self.open_chest()
                } else {
                    None
                };
                self.cursor = pack_cursor(self.bag.bar[self.material]);
                return;
            }
            self.debug = !self.debug;
        }
        let mut pad = pad;
        pad.keys &= !self.consumed_buttons;
        if self.bag.invert {
            pad.keys = (pad.keys & !(TRIANGLE | CROSS))
                | ((pad.keys & TRIANGLE) << 2)
                | ((pad.keys & CROSS) >> 2);
        }
        if self.rider().is_some() {
            self.player.look(pad);
            if pressed & UP != 0 {
                self.board([0; 3]);
            }
            self.ticks = self.ticks.wrapping_add(1);
            if self.ticks % 6 == 0 {
                self.dynamics();
                self.vitals();
            }
            return;
        }
        if !self.building && pressed & LEFT != 0 {
            self.swing();
        }
        let impacts = self.player.impacts;
        let speed = if self.player.mode == Mode::Glide {
            self.player.airspeed()
        } else {
            0.
        };
        let falling_speed = -self.player.velocity[1];
        let key = self.player.base.map(|v| v * 16);
        if key != self.origin && self.player.pos[1] < (crate::terrain::HEIGHT + 10) as f32 {
            #[cfg(feature = "slide-tile")]
            self.tile.slide(self.terrain, self.origin, key);
            #[cfg(not(feature = "slide-tile"))]
            self.tile.generate(self.terrain, key[0], key[1]);
            self.origin = key;
        }
        let blocks = Local {
            terrain: self.terrain,
            tile: &self.tile,
            edits: &self.edits,
            origin: self.origin,
        };
        if let Some(name) = self.route_name {
            self.player.auto(&blocks, name, self.ticks);
        } else {
            if pressed & DOWN != 0 && self.player.mode != Mode::Glide {
                self.building = !self.building;
                self.repeat = 0;
            }
            let using = self.building
                && self
                    .hit
                    .and_then(|h| self.sim.node(h.cell))
                    .is_some_and(|n| n.kind >= 18)
                || (self.building
                    && self
                        .hit
                        .is_some_and(|h| self.block(h.cell) == crate::life::CAMP));
            if !using && pressed & UP != 0 {
                self.building = false;
                if self.player.mode == Mode::Glide {
                    self.player.switch(Mode::Walk);
                } else if self.has_glider() {
                    self.player.glide();
                }
            }
            if self.building {
                let n = MATERIALS.len();
                if pressed & LEFT != 0 {
                    self.material = (self.material + n - 1) % n;
                }
                if pressed & RIGHT != 0 {
                    self.material = (self.material + 1) % n;
                }
                // Jump in build mode with the normal walk impulse. Neither
                // shoulder may start an edit as the chord is released.
                let mask = !(L | R);
                let jump = self.player.mode == Mode::Walk
                    && pad.keys & (L | R) == L | R
                    && pressed & (L | R) != 0;
                self.build_jump_held = jump || (holding_jump && self.player.mode == Mode::Walk);
                if self.build_jump_held {
                    self.consumed_buttons |= L | R;
                    pad.keys &= mask;
                }
                self.player.tick_with_flow(
                    &blocks,
                    Input {
                        // Swimming uses held R. A jump on land uses the edge below.
                        keys: (pad.keys & mask) | if self.build_jump_held { R } else { 0 },
                        ..pad
                    },
                    (pressed & mask) | if jump { R } else { 0 },
                    |p| self.sim.water_push(p, &blocks),
                );
                self.hit = edit::ray(&blocks, self.player);
                self.aim_dirty = false;
                if pressed & UP != 0 && view.can_use(self) {
                    if let Some(h) = self.hit {
                        self.interact(h.cell);
                    }
                }
                self.repeat = self.repeat.saturating_sub(1);
                let keys = pad.keys & (L | R);
                // The host advances vehicles before applying visitor input.
                // Consume L even if the acknowledged cart has just left.
                let cart = keys == L
                    && (matches!(
                        view,
                        BuildView::Remote(Some((_, _, TargetState::Vehicle(_))))
                    ) || self.hit.is_some_and(|h| self.cart_on(h.cell).is_some()));
                let ready = if keys == L && view.stocked() {
                    // A machine or another player may empty the container
                    // while L is held. Require a fresh press after seeing it empty.
                    self.consumed_buttons |= L;
                    self.mining = None;
                    false
                } else if cart {
                    // The same L press must not mine the rail when the cart
                    // leaves, is collected, or is currently full.
                    self.consumed_buttons |= L;
                    self.mining = None;
                    if pressed & (L | UP) == L && view.matches(self) {
                        self.take_cart(self.hit.unwrap().cell);
                    }
                    false
                } else if keys == L && !self.bag.creative {
                    // Don't charge a newly exposed surface before the
                    // builder has seen it, even if L stays down.
                    if let Some(hit) = self.hit.filter(|_| view.matches(self)) {
                        self.dig(hit.cell)
                    } else {
                        self.mining = None;
                        false
                    }
                } else {
                    self.mining = None;
                    matches!(keys, L | R) && (pressed & keys != 0 || self.repeat == 0)
                };
                let selected = self.bag.bar[self.material];
                let single_press = keys == R
                    && (crate::inventory::bucket(selected)
                        || self.can_plug_water(selected)
                            && (matches!(
                                view,
                                BuildView::Remote(Some((_, crate::fluid::WATER, _)))
                            ) || self
                                .hit
                                .is_some_and(|h| self.block(h.cell) == crate::fluid::WATER)));
                if single_press {
                    // A held R must not undo a bucket exchange or build
                    // a second block above a newly stopped water source.
                    self.consumed_buttons |= R;
                }
                if keys == R && crate::life::personal(selected) {
                    // Never auto-repeat food on a held shoulder button.
                    if pressed & R != 0 {
                        self.use_item(selected);
                    }
                } else if ready && (!single_press || pressed & R != 0) {
                    self.repeat = 11;
                    // Consume the press even when another builder has
                    // changed the target. Never retarget it through the wall.
                    if let Some(hit) = self.hit.filter(|_| view.matches(self)) {
                        let m = if keys == L { 0 } else { selected };
                        if self.build_action(hit, m) {
                            self.edit_count += 1;
                            self.refresh_aim();
                        }
                    }
                }
            } else {
                self.hit = None;
                self.mining = None;
                if self.player.mode == Mode::Glide && !self.bag.creative {
                    pad.keys &= !R;
                    if pressed & R != 0
                        && self.sprint.burn == 0
                        && self.bag.take(crate::life::BOOST, 1)
                    {
                        self.sprint.burn = 45;
                    }
                    if self.sprint.burn > 0 {
                        self.sprint.burn -= 1;
                        pad.keys |= R;
                    }
                }
                self.player
                    .tick_with_flow(&blocks, pad, pressed, |p| self.sim.water_push(p, &blocks));
                self.sprint.advance(self.player);
            }
        }
        if self.player.impacts != impacts && speed > 12. {
            self.hurt(((speed - 10.) * 0.5) as u8);
        } else if (self.player.grounded
            || (speed > 0. && self.player.mode == Mode::Walk && pressed & UP == 0))
            && falling_speed > 14.
            && !crate::fluid::liquid(self.block(self.player.xyz()))
        {
            self.hurt((falling_speed - 13.) as u8);
        }
        if !self.visitor {
            self.advance_world();
        }
    }
    pub(crate) fn advance_world(&mut self) {
        self.ticks = self.ticks.wrapping_add(1);
        if self.ticks % 6 == 0 {
            self.dynamics();
            self.vitals();
        }
        if self.building && self.aim_dirty {
            self.refresh_aim();
        }
    }
}
#[cfg(feature = "lamp-floor")]
#[test]
fn a_column_floor_must_clear_the_top_vertex_and_its_sky_sample() {
    let mut game = Game::new(Terrain::islands(7));
    let cell = [-1, 82, 15];
    assert_eq!(game.sky_below(cell), 0b11111);
    assert!(game.modify([-1, 65, 15], 3));
    assert_eq!(game.sky_below(cell), 0b11000);
    assert!(game.modify([-1, 66, 15], 3));
    assert_eq!(game.sky_below(cell), 0b10000);
    assert_eq!(game.sky_below([0, 82, 15]), 0b11111);
    game.visitor = true;
    assert_eq!(game.sky_below(cell), 0b11111);
    game.visitor = false;
    assert!(game.modify([-1, 66, 15], 0));
    assert_eq!(game.sky_below(cell), 0b11000);
}

#[test]
fn replay_at_multiple_frame_rates_and_pause() {
    let mut a = Game::new(Terrain::classic(73));
    let mut b = Game::new(Terrain::classic(73));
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

#[test]
fn editing_replays_and_respects_player() {
    for seed in [7, 73, 971] {
        let mut g = Game::new(Terrain::classic(seed));
        g.player.pitch = -0.72;
        for i in 0..120 {
            g.tick(Input::build(i));
            let world = Local {
                terrain: g.terrain,
                tile: &g.tile,
                origin: g.origin,
                edits: &g.edits,
            };
            assert!(!g.player.blocked(&world, g.player.pos));
        }
        assert!(g.building && g.edit_count >= 4 && g.hit.is_some());
        assert!(!g.pending.is_empty() && g.pending.len() <= 4);
        assert_eq!(g.material, 1);
        assert!(g.edits.0.iter().any(|c| c.material == 1));
        g.tick(Input {
            keys: UP,
            ..Input::default()
        });
        assert!(!g.building && g.hit.is_none());
    }
}

#[test]
fn load_needs_a_second_press_and_navigation_cancels_it() {
    let mut g = Game::new(Terrain::classic(7));
    for k in [START, UP, UP, UP, CROSS, UP, CROSS] {
        g.tick(Input {
            keys: k,
            ..Input::default()
        });
        g.tick(Input::default());
    }
    assert_eq!(g.action.take(), Some(Action::Save));
    assert_eq!(g.notice, None);
    for k in [DOWN, CROSS, CROSS] {
        g.tick(Input {
            keys: k,
            ..Input::default()
        });
        g.tick(Input::default());
    }
    assert_eq!(g.action, Some(Action::Load(None)));
}

#[test]
fn fork_selection_requires_a_fresh_press_and_can_be_cancelled() {
    use crate::save::{self, Branch, Choice, LoadState};
    let mut g = Game::new(Terrain::islands(7));
    let a = save::encode(&g, 1);
    g.ticks += 1;
    let b = save::encode(&g, 1);
    let (_, _, LoadState::Conflict(records)) = save::newest([Some(&a), Some(&b)]).unwrap() else {
        panic!("expected a fork");
    };
    g.paused = true;
    g.selected = 4;
    let press = |game: &mut Game, keys| {
        game.tick(Input {
            keys,
            ..Input::default()
        });
        game.tick(Input::default());
    };
    for (key, branch) in [(CROSS, Branch::First), (R, Branch::Second)] {
        g.notice = Some(Notice::Choose(records));
        g.old = key;
        press(&mut g, key);
        press(&mut g, CROSS | R);
        press(&mut g, SQUARE);
        assert!(g.action.is_none());
        press(&mut g, key);
        assert_eq!(
            g.action.take(),
            Some(Action::Load(Some(Choice { records, branch })))
        );
    }
    for key in [LEFT, RIGHT, UP, DOWN, RIGHT | CROSS] {
        g.notice = Some(Notice::Choose(records));
        press(&mut g, key);
        press(&mut g, R);
        assert_eq!(g.notice, None);
        assert_eq!(g.target, 0);
        assert!(g.action.is_none());
    }
    g.notice = Some(Notice::Choose(records));
    press(&mut g, START);
    assert!(!g.paused && g.notice.is_none() && g.action.is_none());
}

#[test]
fn walking_hints_follow_feet_and_glider_access() {
    let mut g = Game::new(Terrain::islands(7));
    g.player.base = [2, -2];
    g.player.pos = [3.5, 22., 15.5];
    assert!(g.has_glider());
    assert!(g.can_swim());
    g.bag.creative = false;
    assert!(!g.has_glider());
    assert!(g.bag.add(crate::life::SAIL, 1));
    assert!(g.has_glider());
    g.player.switch(Mode::Fly);
    assert!(!g.can_swim());
    g.player.switch(Mode::Glide);
    assert!(!g.can_swim());
    g.player.switch(Mode::Walk);
    g.player.pos[1] = 23.;
    assert!(!g.can_swim());
    let p = g.player.xyz();
    assert!(g.replace(p, crate::fluid::LAVA, 0));
    assert!(!g.can_swim());
    assert!(g.replace(p, crate::fluid::STREAM, 0));
    assert!(g.can_swim());
}

// A submerged builder must be able to surface without using the selected
// item, mining the pool wall or leaving build mode.
#[test]
fn swim_up_in_build_mode_and_release_either_shoulder_safely() {
    for tail in [L, R] {
        let mut g = Game::new(Terrain::islands(7));
        g.bag.creative = false;
        g.building = true;
        g.player.switch(Mode::Walk);
        for y in 81..=85 {
            for [x, z] in [[8, 7], [8, 9], [7, 8], [9, 8]] {
                assert!(g.modify([x, y, z], 3));
            }
            assert!(g.modify([8, y, 8], crate::fluid::WATER));
        }
        assert!(g.modify([8, 80, 8], 3));
        g.player.pos = [8.5, 81., 8.5];
        let start = g.edits.clone();
        let at = g.edit_count;
        let press = |keys| Input {
            keys,
            ..Input::default()
        };
        g.life.breath = 35;
        for _ in 0..72 {
            g.tick(press(L | R));
        }
        assert!(g.player.eye()[1] >= 86., "eye {:?}", g.player.eye());
        assert!(g.life.breath > 35);
        for _ in 0..16 {
            g.tick(press(tail));
        }
        assert!(g.building && g.mining.is_none());
        assert_eq!(g.edit_count, at);
        assert_eq!(g.edits, start);
        assert_eq!((g.life.hp, g.life.deaths), (20, 0));
    }
}

#[test]
fn build_jump_consumes_both_shoulders_and_uses_normal_walk_physics() {
    let input = |keys| Input {
        keys,
        ..Input::default()
    };
    for tail in [L, R] {
        let mut g = Game::new(Terrain::islands(8111));
        g.player.pitch = -1.5;
        g.tick(input(DOWN));
        g.tick(input(0));
        let mut walker = Game::new(g.terrain);
        walker.player = g.player;
        let start = g.player.xyz();
        for i in 0..60 {
            walker.tick(input(if i == 0 { R } else { 0 }));
            g.tick(input(if i < 6 { L | R } else { tail }));
            assert_eq!(g.player, walker.player);
            assert!(g.building && g.hit.is_some());
            assert_eq!(g.edit_count, 0);
            if i == 20 {
                assert_eq!(g.player.xyz()[1], start[1] + 1);
            }
        }
        assert!(g.player.grounded);
        assert_eq!(g.player.xyz(), start);
        g.tick(input(0));
        g.tick(input(L));
        assert_eq!(g.edit_count, 1);
    }
}

#[test]
fn build_jump_cancels_mining_and_does_not_equip_or_repeat() {
    let mut g = Game::new(Terrain::islands(8111));
    let input = |keys| Input {
        keys,
        ..Input::default()
    };
    g.player.pitch = -1.5;
    g.bag.creative = false;
    g.bag.bar[0] = crate::life::PICK;
    assert!(g.bag.add(crate::life::PICK, 1));
    g.tick(input(DOWN));
    g.tick(input(L));
    assert!(g.mining.is_some());
    for _ in 0..65 {
        g.tick(input(L | R));
        assert!(g.mining.is_none());
        assert!(!g.digging());
    }
    assert!(g.player.grounded);
    assert_eq!(g.edit_count, 0);
    assert_eq!(g.life.wear, 0);
    g.tick(input(0));
    g.tick(input(R));
    assert_eq!(g.life.wear, 64);
}

#[test]
fn a_full_stack_does_not_bank_mining_progress_or_spend_a_tool() {
    use crate::{
        inventory::MAX_STACK,
        life::{GRAIN, SEED},
    };
    let mut g = Game::new(Terrain::classic(7));
    g.bag.creative = false;
    g.player.switch(Mode::Fly);
    g.player.pos = [6.5, 80., 9.5];
    g.player.yaw = 0.;
    g.player.pitch = 0.;
    let wall = [6, 81, 5];
    assert!(g.modify(wall, 12));
    assert!(g.bag.add(12, MAX_STACK));
    g.building = true;
    g.life.wear = 2;
    let mine = Input {
        keys: L,
        ..Default::default()
    };
    for _ in 0..44 {
        g.tick(mine);
        assert!(g.digging() && g.mining.is_none());
        assert_eq!(g.full_drop(12), Some(12));
    }
    assert_eq!(g.life.wear, 2);
    assert_eq!(g.block(wall), 12);
    // A shared bag can free space while the shoulder button is down.
    assert!(g.bag.take(12, 1));
    for i in 1..15 {
        g.tick(mine);
        assert_eq!(g.mining.unwrap().ticks, i);
    }
    g.tick(mine);
    assert_eq!(g.block(wall), 0);
    assert_eq!(g.bag.count(12), MAX_STACK);
    assert_eq!(g.life.wear, 1);
    g.tick(Input::default());
    assert!(!g.digging());
    assert!(g.bag.add(SEED, MAX_STACK));
    assert_eq!(g.full_drop(GRAIN), Some(SEED));
    assert_eq!(g.full_drop(crate::fluid::STREAM), None);
    assert_eq!(g.full_drop(crate::fluid::MOLTEN), None);
    g.bag.creative = true;
    assert_eq!(g.full_drop(12), None);
}

#[test]
fn mining_restarts_on_replacement_but_ignores_unrelated_edits() {
    let mut g = Game::new(Terrain::classic(7));
    g.bag.creative = false;
    g.player.switch(Mode::Fly);
    g.player.pos = [6.5, 80., 9.5];
    g.player.yaw = 0.;
    g.player.pitch = 0.;
    let wall = [6, 81, 5];
    assert!(g.modify(wall, 3));
    g.building = true;
    let mine = Input {
        keys: L,
        ..Default::default()
    };
    for _ in 0..14 {
        g.tick(mine);
    }
    assert!(g.modify([7, 81, 5], 1));
    g.tick(mine);
    assert_eq!(g.mining.unwrap().ticks, 15);
    // Recreating even the same material is a new job.
    assert!(g.modify(wall, 0));
    assert!(g.modify(wall, 3));
    g.tick(mine);
    assert_eq!(g.mining.unwrap().ticks, 1);
    for _ in 0..14 {
        g.tick(mine);
    }
    assert!(g.modify(wall, 2));
    for i in 1..12 {
        g.tick(mine);
        assert_eq!(g.mining.unwrap().ticks, i);
        assert_eq!(g.block(wall), 2);
    }
    g.tick(mine);
    assert_eq!(g.block(wall), 0);
    assert_eq!(g.edit_count, 1);
    assert_eq!(g.bag.count(2), 1);
}

#[test]
fn leaving_build_or_opening_a_menu_clears_the_progress_bar() {
    for key in [DOWN, START, SELECT] {
        let mut g = Game::new(Terrain::islands(8111));
        g.bag.creative = false;
        g.player.pitch = -1.5;
        g.building = true;
        g.tick(Input {
            keys: L,
            ..Default::default()
        });
        assert!(g.mining.is_some());
        g.tick(Input {
            keys: key | L,
            ..Default::default()
        });
        assert!(g.mining.is_none());
    }
}

#[test]
fn gathering_tracks_the_outlined_cell_instead_of_the_selected_slot() {
    let mut g = Game::new(Terrain::islands(8111));
    g.player.pitch = -1.5;
    g.tick(Input {
        keys: DOWN,
        ..Input::default()
    });
    assert_eq!(g.gathering(), None);
    g.bag.creative = false;
    assert_eq!(g.gathering(), Some((1, 0)));
    let cell = g.hit.unwrap().cell;
    assert!(g.modify(cell, 12));
    assert!(g.bag.add(12, crate::inventory::MAX_STACK));
    assert_eq!(g.gathering(), Some((12, 999)));
    assert!(g.modify(cell, 0));
    assert_eq!(g.gathering(), None);
    g.tick(Input::default());
    assert_eq!(g.gathering(), Some((2, 0)));
    for _ in 0..12 {
        g.tick(Input {
            keys: L,
            ..Input::default()
        });
    }
    assert_eq!(g.gathering(), Some((2, 1)));
    assert!(g.modify(g.hit.unwrap().cell, crate::depot::CHEST));
    assert_eq!(g.gathering(), None);
    g.tick(Input {
        keys: DOWN,
        ..Input::default()
    });
    assert_eq!(g.gathering(), None);
}
#[test]
fn camp_status_follows_the_aim_and_survives_a_reload() {
    let mut g = Game::new(Terrain::islands(8111));
    g.player.pitch = -1.5;
    g.bag.creative = false;
    let press = |g: &mut Game, keys| {
        g.tick(Input {
            keys,
            ..Input::default()
        });
        g.tick(Input::default());
    };
    press(&mut g, DOWN);
    let cell = g.hit.unwrap().cell;
    assert_eq!(g.camp_registered(), None);
    assert!(g.modify(cell, crate::life::CAMP));
    assert_eq!(g.camp_registered(), Some(false));
    press(&mut g, UP);
    assert_eq!(g.camp_registered(), Some(true));
    let saved = crate::save::encode(&g, 1);
    let mut g = Game::new(Terrain::islands(7));
    crate::save::decode(&saved).unwrap().restore(&mut g);
    press(&mut g, START);
    assert_eq!(g.camp_registered(), Some(true));
    // Replacing the block leaves the saved coordinates but removes the hint.
    assert!(g.modify(cell, 3));
    assert_eq!(g.camp_registered(), None);
    assert!(g.modify(cell, crate::life::CAMP));
    assert_eq!(g.camp_registered(), Some(true));
    g.bag.creative = true;
    assert_eq!(g.camp_registered(), None);
    g.bag.creative = false;
    press(&mut g, DOWN);
    assert_eq!(g.camp_registered(), None);
}

#[test]
fn assign_hotbar_with_buttons() {
    let mut g = Game::new(Terrain::classic(7));
    for keys in [DOWN, SELECT, LEFT, TRIANGLE, CROSS] {
        g.tick(Input {
            keys,
            ..Default::default()
        });
        g.tick(Input::default());
    }
    assert_eq!(g.bag.bar[0], 9);
    assert_eq!(g.bag.facing, 1);
    assert!(!g.panel);
}

#[test]
fn creation_is_confirmed_and_save_is_bound() {
    let mut g = Game::new(Terrain::islands(7));
    fn press(g: &mut Game, k: u16) {
        g.tick(Input {
            keys: k,
            ..Default::default()
        });
        g.tick(Input::default());
    }
    for k in [START, DOWN, DOWN, DOWN, DOWN, RIGHT, TRIANGLE, SQUARE] {
        press(&mut g, k);
    }
    assert_eq!((g.target, g.seed(), g.world, g.action), (1, 73, 0, None));
    press(&mut g, RIGHT);
    press(&mut g, SQUARE);
    assert_eq!(g.action, None);
    press(&mut g, SQUARE);
    assert_eq!(g.action.take(), Some(Action::Create));
    press(&mut g, UP);
    press(&mut g, CROSS);
    assert_eq!((g.action, g.world), (Some(Action::Save), 0));
}

#[test]
fn leaving_menus_does_not_steer_or_repeat_held_actions() {
    for key in [CROSS, CIRCLE, CROSS | R, CIRCLE | L] {
        let mut g = Game::new(Terrain::islands(7));
        g.building = true;
        g.panel = true;
        g.player.pitch = -1.;
        let aim = (g.player.pitch, g.player.yaw);
        for _ in 0..15 {
            g.tick(Input {
                keys: key,
                ..Input::default()
            });
        }
        assert!(!g.panel);
        assert_eq!((g.player.pitch, g.player.yaw), aim);
        assert_eq!(g.edit_count, 0);
        g.tick(Input::default());
        g.tick(Input {
            keys: key & (CROSS | CIRCLE),
            ..Input::default()
        });
        assert_ne!((g.player.pitch, g.player.yaw), aim);
    }
    let mut g = Game::new(Terrain::classic(7));
    g.paused = true;
    let aim = g.player.pitch;
    for _ in 0..5 {
        g.tick(Input {
            keys: CROSS,
            ..Input::default()
        });
    }
    assert!(!g.paused);
    assert_eq!(g.player.pitch, aim);
}

#[cfg(feature = "play-water")]
#[test]
fn water_choice_is_local_and_edge_triggered_in_the_camera_menu() {
    let mut g = Game::new(Terrain::islands(7));
    let before = crate::save::encode(&g, 1);
    let pad = |keys| Input {
        keys,
        ..Input::default()
    };
    for key in [START, 0, SELECT, 0, DOWN, 0, DOWN, 0, SELECT | L, 0] {
        g.tick(pad(key));
        assert!(!g.water_effects);
    }
    assert_eq!(g.selected, 2);
    g.advance(250_000, |_| pad(SELECT));
    assert!(g.water_effects && g.paused && !g.panel);
    assert_eq!(crate::save::encode(&g, 1), before);
    assert!(g.action.is_none());
    g.tick(pad(0));
    g.tick(pad(SELECT));
    assert!(!g.water_effects);
    g.tick(pad(0));
    g.tick(pad(START));
    assert!(!g.paused && !g.debug);
    g.tick(pad(0));
    g.tick(pad(SELECT));
    assert!(g.debug && !g.water_effects);
}

#[test]
fn copy_selection_does_not_rebind_or_reuse_confirmation() {
    let mut g = Game::new(Terrain::islands(7));
    g.bind(2);
    g.paused = true;
    g.selected = 3;
    let data = crate::save::encode(&g, 1);
    let stamp = crate::save::Revision::from_verified(&data).unwrap();
    g.notice = Some(Notice::ConfirmSave(stamp));
    let press = |game: &mut Game, keys| {
        game.tick(Input {
            keys,
            ..Input::default()
        });
        game.tick(Input::default());
    };
    press(&mut g, RIGHT);
    assert_eq!(
        (g.world, g.save_target, g.target, g.notice),
        (2, 0, 2, None)
    );
    press(&mut g, DOWN);
    assert_eq!((g.world, g.save_target, g.target), (2, 2, 2));
    press(&mut g, LEFT);
    assert_eq!((g.world, g.save_target, g.target), (2, 2, 1));
    press(&mut g, UP);
    press(&mut g, LEFT);
    press(&mut g, CROSS);
    assert_eq!(g.action.take(), Some(Action::Save));
    assert_eq!((g.world, g.save_target), (2, 1));
    press(&mut g, START);
    assert_eq!(g.save_target, g.world);
}

#[test]
fn use_requires_the_same_stack_but_placement_and_filter_settings_do_not() {
    use crate::depot::{CHEST, EJECT, FILTER, INTAKE, PIPE};
    let mut g = Game::new(Terrain::classic(7));
    g.player.switch(Mode::Fly);
    g.player.pos = [8.5, 82., 9.5];
    g.player.yaw = 0.;
    g.player.pitch = 0.;
    g.building = true;
    let cell = [8, 83, 4];
    for kind in [CHEST, INTAKE, PIPE, EJECT, FILTER] {
        assert!(g.modify(cell, kind));
        g.hit = g.crosshair();
        assert_eq!(g.hit.unwrap().cell, cell);
        let empty = BuildView::at(&g, g.hit);
        assert!(g.deposit(cell, 6, 2));
        let wood = BuildView::at(&g, g.hit);
        assert!(wood.can_use(&g));
        assert_eq!(empty.can_use(&g), kind == FILTER);
        assert!(empty.matches(&g));
        assert!(g.deposit(cell, 6, 1));
        assert_eq!(wood.can_use(&g), kind == FILTER);
        g.consume(cell, 3);
        assert!(g.deposit(cell, 10, 2));
        assert_eq!(wood.can_use(&g), kind == FILTER);
        assert!(wood.matches(&g));
        assert!(BuildView::Local.can_use(&g));
        g.consume(cell, 2);
        assert!(g.modify(cell, 0));
    }
}
