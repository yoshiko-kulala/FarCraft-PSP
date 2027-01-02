mod bucket;
mod kiln;
use crate::{
    dynamics::*,
    edit::{Cell, Hit},
    inventory::MAX_STACK,
    play::Game,
};
pub use kiln::{Kiln, KilnState, KILN_STEPS};
pub const KILN: u8 = 45;
pub const FIELD: u8 = 46;
pub const SEED: u8 = 47;
pub const GRAIN: u8 = 48;
pub const RATION: u8 = 49;
pub const PICK: u8 = 50;
pub const GUARD: u8 = 51;
pub const SAIL: u8 = 52;
pub const BOOST: u8 = 53;
pub const CAMP: u8 = 54;
pub const DEN: u8 = 55;
pub const REAPER: u8 = 56;
pub const CUTTER: u8 = 57;
pub const ALLOY: u8 = 58;
pub const PLUME: u8 = 59;
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Life {
    pub hp: u8,
    pub breath: u8,
    pub food: u8,
    pub wear: u8,
    pub armor: u8,
    pub cooldown: u8,
    pub home: Cell,
    pub grave: Cell,
    pub lost: [u16; crate::inventory::ITEMS],
    pub deaths: u32,
}
impl Default for Life {
    fn default() -> Self {
        Self {
            hp: 20,
            breath: 100,
            food: 12,
            wear: 0,
            armor: 0,
            cooldown: 0,
            home: [0; 3],
            grave: [0; 3],
            lost: [0; crate::inventory::ITEMS],
            deaths: 0,
        }
    }
}
impl Life {
    /// An older save may retain a site even when the pack was empty.
    pub fn has_recovery(&self) -> bool {
        self.grave != [0; 3] && self.lost.iter().any(|&count| count != 0)
    }

    fn in_reach(&self, feet: Cell) -> bool {
        self.grave != [0; 3] && (0..3).all(|i| self.grave[i].abs_diff(feet[i]) <= 1)
    }

    /// Bearing relative to the player's view. Match the pickup box before
    /// suggesting a dive or climb. Subtract integer cells before converting
    /// to floats so nearby sites remain distinct at either edge of the world.
    pub fn recovery_bearing(&self, player: &crate::simulation::Player) -> Option<&'static str> {
        if !self.has_recovery() {
            return None;
        }
        let [x, y, z] = player.xyz();
        let [gx, gy, gz] = self.grave;
        if gx.abs_diff(x) <= 1 && gz.abs_diff(z) <= 1 {
            return Some(if gy.abs_diff(y) <= 1 {
                "HERE"
            } else if gy < y {
                "BELOW"
            } else {
                "ABOVE"
            });
        }
        let (dx, dz) = ((gx - x) as f32, (gz - z) as f32);
        let (sin, cos) = libm::sincosf(player.yaw);
        let forward = sin * dx - cos * dz;
        let right = cos * dx + sin * dz;
        // At a distance allow about 14 degrees of error. Up close, do not
        // turn away from a straight approach that already passes within
        // one cell of the site. Project the pickup box onto the right axis.
        let tolerance = (forward.abs() * 0.25).max(sin.abs() + cos.abs());
        Some(if right.abs() <= tolerance {
            if forward > 0. {
                "AHEAD"
            } else {
                "BEHIND"
            }
        } else if right > 0. {
            "RIGHT"
        } else {
            "LEFT"
        })
    }
    /// An equipped item has left the bag. Spare stock is independent.
    pub fn equipped(&self, item: u8) -> bool {
        match item {
            PICK => self.wear != 0,
            GUARD => self.armor != 0,
            _ => false,
        }
    }
    pub fn valid(&self) -> bool {
        self.hp <= 20
            && self.breath <= 100
            && self.food <= 20
            && self.wear <= 64
            && self.armor <= 80
            && self.lost[0] == 0
            && self.lost.iter().all(|&n| n <= MAX_STACK)
            && [self.home, self.grave]
                .into_iter()
                .all(|p| p == [0; 3] || valid(p))
    }
}
// Two ingredients per recipe. Zero means an unused second input.
pub fn recipe(item: u8) -> Option<[(u8, u16); 2]> {
    let costs = match item {
        crate::inventory::BUCKET => [(ALLOY, 3), (0, 0)],
        PICK => [(6, 2), (3, 2)],
        GUARD => [(ALLOY, 2), (6, 1)],
        SAIL => [(PLUME, 2), (6, 3)],
        BOOST => [(14, 1), (GRAIN, 1)],
        CAMP => [(6, 3), (3, 1)],
        KILN => [(3, 4), (6, 1)],
        RATION => [(GRAIN, 2), (0, 0)],
        SEED => [(1, 1), (0, 0)],
        FIELD => [(2, 1), (1, 1)],
        15 => [(14, 1), (3, 1)],
        18..=21 | crate::depot::CHEST => [(6, 1), (3, 1)],
        22..=39 | 41..=44 | DEN..=CUTTER => [(ALLOY, 1), (6, 1)],
        _ => return None,
    };
    Some(costs)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Craft {
    Ready,
    Missing,
    Full,
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Placement {
    Block(Cell),
    Vehicle(Cell),
    Bucket {
        cell: Cell,
        material: u8,
        output: u8,
    },
    NeedSource,
    BucketFull,
    PackFull,
    Personal,
    Equipped,
    HostOnly,
    Supply,
    Empty,
    NeedTrack,
    NeedField,
    Blocked,
    Capacity,
}
pub fn personal(item: u8) -> bool {
    matches!(item, PICK | GUARD | RATION)
}
impl Game {
    /// Minimum number to store elsewhere so that the dropped stack fits.
    /// Prefer the selected stack when several are full at the same site.
    pub fn recovery_storage(&self) -> Option<(u8, u16)> {
        if self.bag.creative || !self.life.in_reach(self.player.xyz()) {
            return None;
        }
        let extra = |item: u8| {
            let total = self.life.lost[item as usize] + self.bag.count(item);
            (total > MAX_STACK).then(|| (item, total - MAX_STACK))
        };
        extra(self.bag.bar[self.material])
            .or_else(|| (1..crate::inventory::ITEMS as u8).find_map(extra))
    }

    pub fn ingredients(&self, id: u8) -> Option<(Craft, [(u8, u16); 2])> {
        if self.bag.creative {
            return None;
        }
        let costs = recipe(id)?;
        let state = if self.bag.count(id) >= MAX_STACK {
            Craft::Full
        } else if costs.iter().any(|&(m, q)| self.bag.count(m) < q) {
            Craft::Missing
        } else {
            Craft::Ready
        };
        Some((state, costs))
    }
    pub fn craft(&mut self, id: u8) -> bool {
        let Some((Craft::Ready, costs)) = self.ingredients(id) else {
            return false;
        };
        for (m, q) in costs {
            if q > 0 {
                self.bag.take(m, q);
            }
        }
        self.bag.add(id, 1)
    }
    /// Check both stacks before the first swing and again at collection.
    /// Flowing liquids are transient world states and yield no item.
    pub fn full_drop(&self, m: u8) -> Option<u8> {
        if self.bag.creative || matches!(m, 0 | crate::fluid::STREAM | crate::fluid::MOLTEN) {
            return None;
        }
        if self.bag.count(m) >= MAX_STACK {
            Some(m)
        } else if m == GRAIN && self.bag.count(SEED) >= MAX_STACK {
            Some(SEED)
        } else {
            None
        }
    }
    pub fn mining_time(&self, m: u8) -> u8 {
        if self.bag.creative {
            return 1;
        }
        let base = match m {
            1 | 2 | 4 | 7 | 8 | 11 | SEED | GRAIN => 12,
            3 | 12..=15 => 45,
            _ => 24,
        };
        if self.life.wear > 0 {
            base / 3
        } else {
            base
        }
    }
    // Gear uses personal durability that a departing guest cannot return.
    pub fn host_gear(&self, id: u8) -> bool {
        self.visitor && !self.bag.creative && matches!(id, PICK | GUARD)
    }
    pub fn use_item(&mut self, id: u8) -> bool {
        if self.host_gear(id)
            || self.life.equipped(id)
            || (!self.bag.creative && self.bag.count(id) == 0)
        {
            return false;
        }
        match id {
            PICK => self.life.wear = 64,
            GUARD => self.life.armor = 80,
            RATION if self.life.food < 20 || self.life.hp < 20 => {
                self.life.food = (self.life.food + 6).min(20);
                self.life.hp = (self.life.hp + 3).min(20);
            }
            _ => return false,
        }
        if !self.bag.creative {
            self.bag.take(id, 1);
        }
        true
    }
    /// Predict R from the current snapshot only. The host repeats the
    /// check at the time of the action and never trusts the guest's HUD.
    pub fn placement(&self, hit: Hit, id: u8) -> Placement {
        use crate::rail::{track, CARGO, CART};
        if self.host_gear(id) {
            return Placement::HostOnly;
        }
        if self.life.equipped(id) {
            return Placement::Equipped;
        }
        if !self.bag.creative && self.bag.count(id) == 0 {
            return Placement::Empty;
        }
        if crate::inventory::bucket(id) {
            return self.bucket_action(hit, id);
        }
        if personal(id) {
            return Placement::Personal;
        }
        if matches!(id, 0 | BOOST | SAIL | PLUME | ALLOY | GRAIN)
            || id >= crate::inventory::NAMES.len() as u8
        {
            return Placement::Supply;
        }
        if matches!(id, CART | CARGO) {
            if !track(self.block(hit.cell)) {
                return Placement::NeedTrack;
            }
            let p = above(hit.cell);
            if !valid(p) || self.occupied(p) || self.block(p) != 0 {
                return Placement::Blocked;
            }
            if self.sim.bodies >= MAX_BODIES || self.sim.issued == u32::MAX {
                return Placement::Capacity;
            }
            return Placement::Vehicle(p);
        }
        if self.can_plug_water(id) && self.block(hit.cell) == crate::fluid::WATER {
            return self.block_placement(hit.cell, id, crate::fluid::WATER);
        }
        self.block_placement(hit.adjacent, id, 0)
    }
    fn block_placement(&self, p: Cell, id: u8, expected: u8) -> Placement {
        if !valid(p) || self.occupied(p) || self.block(p) != expected {
            return Placement::Blocked;
        }
        if id == SEED && self.block(below(p)) != FIELD {
            return Placement::NeedField;
        }
        if (dynamic(id) && self.sim.nodes >= MAX_NODES && self.sim.node(p).is_none())
            || (self.edits.0.len() >= crate::edit::MAX_EDITS && self.edits.get(p).is_none())
        {
            return Placement::Capacity;
        }
        Placement::Block(p)
    }
    pub fn build_action(&mut self, hit: Hit, id: u8) -> bool {
        if id == 0 {
            let cell = hit.cell;
            let m = self.block(cell);
            if matches!(m, 0 | crate::motion::HEAD | crate::motion::OPEN) {
                return false;
            }
            if self.requires_pail(cell, m) {
                return false;
            }
            let recovered = match m {
                crate::fluid::STREAM | crate::fluid::MOLTEN => 0,
                _ => m,
            };
            if self.full_drop(m).is_some() {
                return false;
            }
            if !self.modify(cell, 0) {
                return false;
            }
            if !self.bag.creative {
                if recovered != 0 {
                    self.bag.add(recovered, 1);
                    if m == GRAIN {
                        self.bag.add(SEED, 1);
                    }
                }
                self.life.wear = self.life.wear.saturating_sub(1);
            }
            return true;
        }
        let ok = match self.placement(hit, id) {
            Placement::Personal => return self.use_item(id),
            Placement::Block(p) => self.modify(p, id),
            Placement::Bucket {
                cell,
                material,
                output,
            } => {
                // The input and output were both checked by bucket_action.
                // Only commit inventory and hotbar after the world accepts it.
                #[cfg(feature = "sea-refill")]
                let refill = output == crate::inventory::WATER_BUCKET && self.replenished_sea(cell);
                #[cfg(not(feature = "sea-refill"))]
                let refill = false;
                if !refill && !self.modify(cell, material) {
                    return false;
                }
                if !self.bag.creative {
                    let exchanged = self.bag.take(id, 1) && self.bag.add(output, 1);
                    debug_assert!(exchanged);
                }
                if self.bag.bar[self.material] == id {
                    self.bag.bar[self.material] = output;
                }
                return true;
            }
            Placement::Vehicle(_) => self.launch_cart(hit.cell, id),
            Placement::Capacity => {
                self.sim.blocked = true;
                false
            }
            _ => false,
        };
        if ok && !self.bag.creative {
            self.bag.take(id, 1);
        }
        ok
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{depot::CHEST, terrain::Terrain};
    #[test]
    fn worn_gear_is_distinct_from_an_empty_slot_or_a_spare() {
        let mut g = Game::new(Terrain::islands(7));
        g.bag.creative = false;
        let hit = Hit {
            cell: [0, 60, 0],
            adjacent: [0, 61, 0],
        };
        for item in [PICK, GUARD] {
            assert_eq!(g.placement(hit, item), Placement::Empty);
            assert!(g.bag.add(item, 1));
            assert_eq!(g.placement(hit, item), Placement::Personal);
            assert!(g.use_item(item));
            assert_eq!(g.bag.count(item), 0);
            assert_eq!(g.placement(hit, item), Placement::Equipped);
            assert!(g.bag.add(item, 1));
            assert_eq!(g.placement(hit, item), Placement::Equipped);
            assert!(!g.use_item(item));
            assert!(!g.build_action(hit, item));
            assert_eq!(g.bag.count(item), 1);
            if item == PICK {
                g.life.wear = 0;
            } else {
                g.life.armor = 0;
            }
            assert_eq!(g.placement(hit, item), Placement::Personal);
            assert!(g.use_item(item));
        }
        assert_eq!(g.placement(hit, RATION), Placement::Empty);
    }
    #[test]
    fn placement_matches_the_cell_used_by_the_action() {
        use crate::rail::{CARGO, CART, RAIL};
        let mut g = Game::new(Terrain::islands(7));
        let hit = Hit {
            cell: [15, 80, -1],
            adjacent: [16, 80, -1],
        };
        assert!(g.modify(hit.cell, 3));
        let before = crate::save::encode(&g, 1);
        for id in [PICK, GUARD, RATION] {
            assert_eq!(g.placement(hit, id), Placement::Personal);
        }
        for id in [BOOST, SAIL, PLUME, ALLOY, GRAIN] {
            assert_eq!(g.placement(hit, id), Placement::Supply);
            assert!(!g.build_action(hit, id));
        }
        assert_eq!(g.placement(hit, SEED), Placement::NeedField);
        assert_eq!(g.placement(hit, CART), Placement::NeedTrack);
        assert_eq!(g.placement(hit, 3), Placement::Block(hit.adjacent));
        assert_eq!(crate::save::encode(&g, 1), before);
        assert!(g.build_action(hit, 3));
        assert_eq!(g.block(hit.adjacent), 3);
        assert_eq!(g.placement(hit, 3), Placement::Blocked);
        assert!(g.modify(hit.cell, RAIL));
        let p = above(hit.cell);
        for id in [CART, CARGO] {
            assert_eq!(g.placement(hit, id), Placement::Vehicle(p));
        }
        assert!(g.build_action(hit, CARGO));
        assert_eq!(g.cart_on(hit.cell).unwrap().cell, p);
        assert_eq!(g.placement(hit, CART), Placement::Blocked);
        assert!(!g.build_action(hit, CART));
    }

    #[test]
    fn placement_respects_stock_field_ownership_and_capacity() {
        use crate::rail::{CART, RAIL};
        let mut g = Game::new(Terrain::islands(7));
        let p = [-16, 80, 15];
        let hit = Hit {
            cell: p,
            adjacent: above(p),
        };
        assert!(g.modify(p, FIELD));
        g.bag.creative = false;
        assert_eq!(g.placement(hit, SEED), Placement::Empty);
        assert!(g.bag.add(SEED, 1));
        g.visitors.push(hit.adjacent);
        assert_eq!(g.placement(hit, SEED), Placement::Blocked);
        assert!(!g.build_action(hit, SEED));
        g.visitors.clear();
        assert_eq!(g.placement(hit, SEED), Placement::Block(hit.adjacent));
        assert!(g.build_action(hit, SEED));
        assert_eq!(g.bag.count(SEED), 0);
        assert_eq!(g.placement(hit, SEED), Placement::Empty);
        g.bag.creative = true;
        assert!(g.modify(above(p), 0));
        assert!(g.modify(p, RAIL));
        g.sim.issued = u32::MAX;
        assert_eq!(g.placement(hit, CART), Placement::Capacity);
        assert!(!g.sim.blocked);
        assert!(!g.build_action(hit, CART));
        assert!(g.sim.blocked);
        let ceiling = Hit {
            cell: [0, 95, 3],
            adjacent: [0, 96, 3],
        };
        assert_eq!(g.placement(ceiling, 3), Placement::Blocked);
    }

    #[test]
    fn pack_only_spends_supplies_on_a_ready_survival_recipe() {
        use crate::input::{Input, START};
        let mut g = Game::new(Terrain::islands(7));
        g.panel = true;
        g.cursor = PICK as usize - 1;
        let make = Input {
            keys: START,
            ..Input::default()
        };
        assert!(g.bag.add(6, 2));
        assert!(g.bag.add(3, 2));
        let before = g.bag.clone();
        g.tick(make);
        assert_eq!(g.bag, before);
        assert_eq!(g.ingredients(PICK), None);
        g.bag.creative = false;
        assert_eq!(g.ingredients(PICK).unwrap().0, Craft::Ready);
        g.tick(Input::default());
        g.tick(make);
        assert_eq!(g.bag.count(PICK), 1);
        assert_eq!(g.crafted, Some(PICK));
        g.tick(make);
        g.tick(Input::default());
        assert_eq!(g.crafted, Some(PICK));
        let after = crate::save::encode(&g, 1);
        g.tick(make);
        assert_eq!(g.crafted, None);
        assert_eq!(crate::save::encode(&g, 1), after);
        assert_eq!(g.ingredients(PICK).unwrap().0, Craft::Missing);
        assert!(g.bag.add(PICK, MAX_STACK - 1));
        assert!(g.bag.add(6, 2));
        assert!(g.bag.add(3, 2));
        let before = g.bag.clone();
        assert_eq!(g.ingredients(PICK).unwrap().0, Craft::Full);
        assert!(!g.craft(PICK));
        assert_eq!(g.bag, before);
    }
    #[test]
    fn gear_and_food_do_not_require_a_target_or_repeat() {
        use crate::input::{Input, R};
        let mut g = Game::new(Terrain::islands(7));
        g.player.pos = [8.5, 81., 8.5];
        g.modify([8, 80, 8], 3);
        g.player.pitch = 1.3;
        g.building = true;
        g.life.food = 1;
        g.bag.creative = false;
        let edits = g.edit_count;
        for id in [PICK, GUARD, RATION] {
            g.bag.bar[g.material] = id;
            assert!(g.bag.add(id, 2));
            for _ in 0..32 {
                g.tick(Input {
                    keys: R,
                    ..Input::default()
                });
                assert!(g.hit.is_none());
            }
            g.tick(Input::default());
            assert_eq!(g.bag.count(id), 1);
        }
        assert_eq!((g.life.wear, g.life.armor, g.life.food), (64, 80, 7));
        assert_eq!(g.edit_count, edits);
        g.player.pitch = -1.35;
        g.tick(Input {
            keys: R,
            ..Input::default()
        });
        assert!(g.hit.is_some());
        assert_eq!(g.life.food, 13);
        assert_eq!(g.edit_count, edits);
    }
    #[test]
    fn mine_craft_equip_store_and_refine() {
        let mut g = Game::new(Terrain::islands(7));
        g.bag.creative = false;
        assert!(!g.craft(PICK));
        for (x, m) in [6, 6, 3, 3, 12].into_iter().enumerate() {
            let cell = [x as i32, 90, 2];
            g.modify(cell, m);
            assert!(g.build_action(
                Hit {
                    cell,
                    adjacent: above(cell)
                },
                0
            ));
        }
        assert!(g.craft(PICK));
        assert!(g.use_item(PICK));
        assert_eq!(g.mining_time(3), 15);
        assert!(!g.use_item(PICK));
        g.bag.facing = 1;
        for (x, id) in [(2, CHEST), (3, KILN), (4, CHEST)] {
            g.modify([x, 90, 3], id);
        }
        g.bag.bar[0] = 12;
        assert!(g.stow([2, 90, 3]));
        for _ in 0..23 {
            g.dynamics();
        }
        assert_eq!(g.total(12), 0);
        assert!(g.stow([4, 90, 3]));
        assert_eq!(g.bag.count(ALLOY), 1);
        assert!(g.bag.add(6, 1));
        assert!(g.craft(crate::depot::INTAKE));
        assert_eq!(g.bag.count(ALLOY), 0);
    }
}

impl Game {
    pub fn hurt(&mut self, amount: u8) {
        self.take_damage(amount, true);
    }
    fn take_damage(&mut self, mut amount: u8, use_armor: bool) {
        if self.bag.creative || self.life.cooldown > 0 {
            return;
        }
        if use_armor && self.life.armor > 0 {
            self.life.armor = self.life.armor.saturating_sub(amount);
            amount = amount.div_ceil(2);
        }
        self.life.hp = self.life.hp.saturating_sub(amount);
        self.life.cooldown = 5;
    }
    pub(crate) fn clear_camp(&self, [x, y, z]: Cell) -> bool {
        let site = [x, y, z];
        if self.edits.get(site) != Some(CAMP) {
            return false;
        }
        // This check also runs while aiming at CAMP. Reuse the collision
        // tile and skip empty sky above both terrain and the highest edit.
        // Edits in a chunk are sorted by height first.
        let (a, b) = (x - self.origin[0], z - self.origin[1]);
        let column = if (-1..=16).contains(&a) && (-1..=16).contains(&b) {
            self.tile.col(a, b)
        } else {
            self.terrain.column(x, z)
        };
        let natural = column.crest().max(i32::from(column.trunk));
        let top = self
            .edits
            .region(chunk(site))
            .last()
            .map_or(natural, |c| natural.max(c.cell[1]));
        // A falling stream may still be several updates above the camp.
        // Match fluid_update: only air transmits the fall. A solid roof
        // protects the camp even if there is lava further up the column.
        for h in y + 1..=top {
            let m = self.edits.get([x, h, z]).unwrap_or_else(|| column.block(h));
            if m != 0 {
                return h > y + 2 && !crate::fluid::hot(m);
            }
        }
        true
    }

    // Used when the local fallback is hot or about to flood.
    // Lava and its flow are dynamic nodes. Even at capacity there are
    // more columns in this square than there can be lava cells.
    #[inline(never)]
    pub(crate) fn escape_lava(&self, [cx, _, cz]: Cell) -> Option<crate::simulation::Player> {
        use crate::terrain::{HEIGHT, LIMIT};
        const WIDTH: usize = 65;
        const WORDS: usize = (WIDTH * WIDTH).div_ceil(32);
        const { assert!(WIDTH * WIDTH > MAX_NODES) }
        let low = |v: i32| (v - WIDTH as i32 / 2).clamp(-LIMIT, LIMIT + 1 - WIDTH as i32);
        let (left, top) = (low(cx), low(cz));
        let bit = |x: i32, z: i32| {
            let i = z as usize * WIDTH + x as usize;
            (i / 32, 1u32 << (i % 32))
        };
        let mut hot = [0u32; WORDS];
        let mut near = [0u32; WORDS];
        let last = WIDTH as i32 - 1;
        // Include sources just outside the search square. Prefer a buffer
        // beyond the three horizontal steps of a strength-four source.
        for change in &self.edits.0 {
            if !crate::fluid::hot(change.material) {
                continue;
            }
            let [x, _, z] = change.cell;
            let (u, v) = (x - left, z - top);
            if (0..=last).contains(&u) && (0..=last).contains(&v) {
                let (word, mask) = bit(u, v);
                hot[word] |= mask;
            }
            for row in (v - 3).max(0)..=(v + 3).min(last) {
                for col in (u - 3).max(0)..=(u + 3).min(last) {
                    let (word, mask) = bit(col, row);
                    near[word] |= mask;
                }
            }
        }
        let mut best = None;
        for v in 0..=last {
            for u in 0..=last {
                let (word, mask) = bit(u, v);
                if hot[word] & mask != 0 {
                    continue;
                }
                let (x, z) = (left + u, top + v);
                let rank = (
                    near[word] & mask != 0,
                    x.abs_diff(cx) + z.abs_diff(cz),
                    z,
                    x,
                );
                if best.is_none_or(|previous| rank < previous) {
                    best = Some(rank);
                }
            }
        }
        let (_, _, z, x) = best?;
        let column = self.terrain.column(x, z);
        let y = (0..HEIGHT).rev().find(|&y| {
            let m = self.edits.get([x, y, z]).unwrap_or_else(|| column.block(y));
            m != 0 && m != crate::motion::OPEN
        })?;
        Some(crate::simulation::Player::on_ground(
            chunk([x, y, z]),
            [
                x.rem_euclid(16) as f32 + 0.5,
                y as f32 + 1.,
                z.rem_euclid(16) as f32 + 0.5,
            ],
        ))
    }
    fn die(&mut self) {
        // The host owns the pack. Crew handles landing a visitor in the active area.
        if !self.visitor {
            self.drop_and_respawn();
        }
        self.sprint.end_flight();
        self.life.hp = 20;
        self.life.breath = 100;
        self.life.food = 10;
        self.life.cooldown = 25;
        self.life.deaths = self.life.deaths.saturating_add(1);
        self.hit = None;
        self.building = false;
        self.mining = None;
        self.panel = false;
        self.chest = None;
    }
    fn drop_and_respawn(&mut self) {
        if let Some(b) = self.rider() {
            self.board(b.cell);
        }
        if self.life.lost.iter().all(|&q| q == 0) {
            self.life.grave = if self.bag.counts.iter().any(|&q| q != 0) {
                let mut p = self.player.xyz();
                p[1] = p[1].clamp(1, crate::terrain::HEIGHT - 1);
                p
            } else {
                [0; 3]
            };
        }
        for (count, lost) in self.bag.counts.iter_mut().zip(&mut self.life.lost) {
            let take = (*count).min(MAX_STACK - *lost);
            *count -= take;
            *lost += take;
        }
        let home = self.life.home;
        let mut p = if self.clear_camp(home) {
            crate::simulation::Player::on_ground(
                chunk(home),
                [
                    home[0].rem_euclid(16) as f32 + 0.5,
                    home[1] as f32 + 1.,
                    home[2].rem_euclid(16) as f32 + 0.5,
                ],
            )
        } else {
            let base = chunk(home);
            let origin = base.map(|c| c * 16);
            if self.origin != origin {
                self.tile.generate(self.terrain, origin[0], origin[1]);
                self.origin = origin;
            }
            crate::simulation::Player::spawn(
                &crate::play::Local {
                    terrain: self.terrain,
                    origin: self.origin,
                    tile: &self.tile,
                    edits: &self.edits,
                },
                base,
            )
        };
        let feet = p.xyz();
        if crate::fluid::hot(self.block(below(feet)))
            || self.incoming_lava(feet)
            || self.incoming_lava(above(feet))
        {
            if let Some(safe) = self.escape_lava(feet) {
                p = safe;
            }
        }
        p.sensitivity = self.player.sensitivity;
        self.player = p;
    }
    /// True on the tick that requires a fresh spawn, even at the death counter limit.
    pub(crate) fn vitals(&mut self) -> bool {
        if self.bag.creative {
            return false;
        }
        self.life.cooldown = self.life.cooldown.saturating_sub(1);
        let p = self.player.xyz();
        let mut head = p;
        head[1] = libm::floorf(self.player.eye()[1]) as i32;
        let m = self.block(head);
        if crate::fluid::hot(m) || crate::fluid::hot(self.block(p)) {
            self.hurt(5);
        }
        if matches!(m, crate::fluid::WATER | crate::fluid::STREAM) {
            self.life.breath = self.life.breath.saturating_sub(1);
            if self.life.breath == 0 {
                // Running out of air shares the hit timer but cannot wear out a guard.
                self.take_damage(2, false);
            }
        } else {
            self.life.breath = (self.life.breath + 6).min(100);
        }
        if self.life.hp == 0 {
            self.die();
            return true;
        }
        if self.ticks % 1800 == 0 {
            self.life.food = self.life.food.saturating_sub(1);
        }
        if self.ticks % 180 == 0
            && self.life.food >= 8
            && self.life.cooldown == 0
            && self.life.hp < 20
        {
            self.life.hp += 1;
            self.life.food -= 1;
        }
        if self.life.in_reach(p) {
            for (count, lost) in self.bag.counts.iter_mut().zip(&mut self.life.lost) {
                let take = (*lost).min(MAX_STACK - *count);
                *count += take;
                *lost -= take;
            }
            if self.life.lost.iter().all(|&n| n == 0) {
                self.life.grave = [0; 3];
            }
        }
        false
    }
}
#[cfg(test)]
mod damage {
    use super::*;
    use crate::{input::Input, save, terrain::Terrain};
    #[test]
    fn recovery_uses_view_yaw_across_negative_chunks_and_world_edges() {
        use crate::{simulation::Player, terrain::LIMIT};
        use core::f32::consts::FRAC_PI_2;
        let mut life = Life::default();
        let mut p = Player::on_ground([0, 0], [0.5, 31., 0.5]);
        assert_eq!(life.recovery_bearing(&p), None);
        life.lost[6] = 1;
        for x in [-LIMIT + 4, -16, 0, LIMIT - 4] {
            p.base[0] = x.div_euclid(16);
            p.pos[0] = x.rem_euclid(16) as f32 + 0.5;
            p.pitch = -1.3;
            life.grave = [x + 3, 26, 0];
            for (quarter, word) in [(0, "RIGHT"), (1, "AHEAD"), (2, "LEFT"), (-1, "BEHIND")] {
                p.yaw = quarter as f32 * FRAC_PI_2;
                assert_eq!(life.recovery_bearing(&p), Some(word));
            }
            p.yaw = 0.;
            for (dx, y, z, word) in [
                (1, 30, 1, "HERE"),
                (0, 33, 0, "ABOVE"),
                (-1, 29, -1, "BELOW"),
                (-2, 29, -1, "LEFT"),
                (-1, 32, -8, "AHEAD"),
                (-1, 32, -2, "AHEAD"),
                (1, 32, -2, "AHEAD"),
                (-2, 32, -2, "LEFT"),
                (2, 32, -2, "RIGHT"),
                (0, 30, 2, "BEHIND"),
            ] {
                life.grave = [x + dx, y, z];
                assert_eq!(life.recovery_bearing(&p), Some(word));
            }
        }
    }
    #[test]
    fn drowning_ignores_armor_and_keeps_the_hit_interval_across_a_save() {
        use crate::fluid::{STREAM, WATER};
        for water in [WATER, STREAM] {
            for armor in [0, 1, 40, 80] {
                let mut g = Game::new(Terrain::islands(73));
                g.bag.creative = false;
                g.ticks = 60;
                g.player.pos = [3.5, 84., 4.5];
                let head = [3, 85, 4];
                assert!(g.replace(head, water, 0));
                if water == STREAM {
                    g.sim.change(head, |n| n.level = 6);
                }
                g.life.armor = armor;
                g.life.breath = 2;
                g.vitals();
                assert_eq!((g.life.breath, g.life.hp), (1, 20));
                g.vitals();
                assert_eq!((g.life.breath, g.life.hp, g.life.armor), (0, 18, armor));
                let data = save::encode(&g, 1);
                let mut loaded = Game::new(Terrain::islands(7));
                save::decode(&data).unwrap().restore(&mut loaded);
                assert!(save::encode(&loaded, 1) == data);
                for game in [&mut g, &mut loaded] {
                    for _ in 0..4 {
                        game.vitals();
                        assert_eq!(game.life.hp, 18);
                    }
                    game.vitals();
                    assert_eq!((game.life.hp, game.life.armor), (16, armor));
                    assert!(game.replace(head, 0, 0));
                    for _ in 0..5 {
                        game.vitals();
                    }
                    assert_eq!((game.life.hp, game.life.breath), (16, 30));
                    game.hurt(3);
                    assert_eq!(game.life.hp, if armor == 0 { 13 } else { 14 });
                    assert_eq!(game.life.armor, armor.saturating_sub(3));
                }
                assert!(save::encode(&g, 2) == save::encode(&loaded, 2));
            }
        }
    }
    #[test]
    fn environment_gear_and_rescue() {
        let mut g = Game::new(Terrain::islands(73));
        g.bag.creative = false;
        g.modify([1, 80, 4], CAMP);
        assert!(g.interact([1, 80, 4]));
        g.player.pos = [3.5, 84., 4.5];
        g.bag.add(6, 18);
        g.bag.add(GUARD, 1);
        g.use_item(GUARD);
        g.hurt(9);
        assert_eq!(g.life.hp, 15);
        g.bag.add(RATION, 1);
        g.use_item(RATION);
        assert_eq!(g.life.hp, 18);
        g.replace([3, 85, 4], 5, 0);
        g.ticks = 60;
        for _ in 0..106 {
            g.vitals();
        }
        assert!(g.life.hp < 18 && g.life.breath == 0);
        g.replace([3, 85, 4], 17, 0);
        for _ in 0..50 {
            g.vitals();
            if g.life.deaths > 0 {
                break;
            }
        }
        assert_eq!(g.player.xyz(), [1, 81, 4]);
        assert_eq!(g.bag.count(6), 0);
        let data = save::encode(&g, 2);
        save::decode(&data).unwrap().restore(&mut g);
        assert_eq!(g.life.lost[6], 18);
        g.player.pos = [3.5, 84., 4.5];
        g.vitals();
        assert_eq!(g.bag.count(6), 18);
        assert_eq!(g.life.lost[6], 0);
    }
    #[test]
    fn repeated_death_keeps_first_recovery_and_never_loses_overflow() {
        let mut g = Game::new(Terrain::islands(73));
        g.bag.creative = false;
        g.player.pos = [4.5, 80., 3.5];
        assert!(g.bag.add(6, MAX_STACK - 5));
        g.die();
        assert_eq!(g.life.grave, [4, 80, 3]);
        g.player.pos = [10.5, 80., 13.5];
        assert!(g.bag.add(6, 19));
        g.die();
        assert_eq!(g.life.deaths, 2);
        assert_eq!(g.bag.count(6), 14);
        assert_eq!(g.life.lost[6], MAX_STACK);
        assert_eq!(g.life.grave, [4, 80, 3]);
        let data = save::encode(&g, 2);
        save::decode(&data).unwrap().restore(&mut g);
        assert_eq!(g.total(6), MAX_STACK as usize + 14);
        g.player.pos = [4.5, 80., 3.5];
        g.vitals();
        assert_eq!(g.bag.count(6), MAX_STACK);
        assert_eq!(g.life.lost[6], 14);
        assert_eq!(g.life.recovery_bearing(&g.player), Some("HERE"));
        assert_eq!(g.life.grave, [4, 80, 3]);
        assert!(g.bag.take(6, 14));
        g.vitals();
        assert_eq!(g.bag.count(6), MAX_STACK);
        assert_eq!(g.life.grave, [0; 3]);
        assert_eq!(g.life.recovery_bearing(&g.player), None);
        assert_eq!(g.total(6), MAX_STACK as usize);
    }
    #[test]
    fn camp_column_matches_full_scan_in_and_beyond_the_cached_tile() {
        use crate::{
            fluid::LAVA,
            terrain::{HEIGHT, LIMIT},
        };
        use alloc::vec;
        let mut g = Game::new(Terrain::islands(8111));
        g.bag.creative = false;
        let protected = [-4, 83, 4];
        for [x, z] in [
            [0, 0],
            [-1, -1],
            [16, 16],
            [17, 16],
            [-17, -16],
            [LIMIT, -LIMIT],
        ] {
            for y in [1, 8, 23, 45, 80, 93, 95] {
                let cell = [x, y, z];
                for edits in [
                    vec![],
                    vec![(1, 2)],
                    vec![(2, 3)],
                    vec![(1, 0), (2, 0)],
                    vec![(1, 0), (2, 0), (14, LAVA)],
                    vec![(1, 0), (2, 0), (3, 6), (14, LAVA)],
                ] {
                    g.edits = Default::default();
                    g.life.home = protected;
                    assert!(g.edits.set(g.terrain, cell, CAMP));
                    for (dy, m) in edits {
                        if y + dy < HEIGHT {
                            g.edits.set(g.terrain, [x, y + dy, z], m);
                        }
                    }
                    let expected = (y + 1..HEIGHT)
                        .find_map(|h| {
                            let m = g.block([x, h, z]);
                            (m != 0).then_some(h > y + 2 && !crate::fluid::hot(m))
                        })
                        .unwrap_or(true);
                    assert_eq!(g.clear_camp(cell), expected, "site {cell:?}");
                    assert_eq!(g.interact(cell), expected);
                    assert_eq!(g.life.home, if expected { cell } else { protected });
                }
            }
        }
    }

    #[test]
    fn recovery_storage_counts_only_the_excess_at_the_site() {
        use crate::inventory::WATER_BUCKET;
        let mut g = Game::new(Terrain::islands(7));
        g.bag.creative = false;
        g.life.grave = [4, 80, 3];
        g.player.pos = [4.5, 82., 3.5];
        g.life.lost[6] = 14;
        assert!(g.bag.add(6, 995));
        assert_eq!(g.recovery_storage(), None);
        g.player.pos[1] = 81.;
        assert_eq!(g.recovery_storage(), Some((6, 10)));
        g.vitals();
        assert_eq!(g.recovery_storage(), Some((6, 10)));
        g.life.lost[WATER_BUCKET as usize] = MAX_STACK;
        assert!(g.bag.add(WATER_BUCKET, MAX_STACK));
        assert_eq!(g.recovery_storage(), Some((6, 10)));
        g.bag.bar[0] = WATER_BUCKET;
        assert_eq!(g.recovery_storage(), Some((WATER_BUCKET, MAX_STACK)));
        assert!(g.bag.take(WATER_BUCKET, MAX_STACK));
        assert_eq!(g.recovery_storage(), Some((6, 10)));
        assert!(g.bag.take(6, 10));
        assert_eq!(g.recovery_storage(), None);
        g.vitals();
        assert!(!g.life.has_recovery());
        assert_eq!(g.bag.count(6), MAX_STACK);
        assert_eq!(g.bag.count(WATER_BUCKET), MAX_STACK);
    }

    #[test]
    fn legacy_empty_recovery_sites_round_trip_without_misleading_the_player() {
        let mut g = Game::new(Terrain::islands(7));
        g.bag.creative = false;
        g.life.deaths = 1;
        // Early worlds recorded the position even when nothing was dropped.
        let old_site = [-19, 82, 31];
        g.life.grave = old_site;
        let original = save::encode(&g, 3);
        assert_eq!(original[4], 2);
        save::decode(&original).unwrap().restore(&mut g);
        assert_eq!(save::encode(&g, 3), original);
        assert_eq!(g.life.grave, old_site);
        assert_eq!(g.life.recovery_bearing(&g.player), None);
        // A subsequent death with stock must still choose the new position.
        g.player.pos = [4.5, 80., 3.5];
        g.player.base = [0, 0];
        assert!(g.bag.add(6, 1));
        g.die();
        assert_eq!(g.life.grave, [4, 80, 3]);
        assert_eq!(g.life.lost[6], 1);
        assert!(g.life.recovery_bearing(&g.player).is_some());
    }

    #[test]
    fn empty_bag_does_not_leave_an_empty_recovery_site() {
        let mut g = Game::new(Terrain::islands(7));
        g.bag.creative = false;
        g.player.pos = [2.5, 84., 10.5];
        g.die();
        assert_eq!(g.life.grave, [0; 3]);
    }
    #[test]
    fn lava_escape_finds_a_valid_column_even_at_capacity_and_map_edges() {
        use crate::{fluid::LAVA, terrain::LIMIT};
        for sign in [-1, 1] {
            let edge = sign * LIMIT;
            let mut g = Game::new(Terrain::islands(7));
            // Cover 64 x 64 columns in the corner. None of the remaining
            // columns can have a three-block margin from the pool.
            for z in 0..64 {
                for x in 0..64 {
                    let cell = [edge - sign * x, 80, edge - sign * z];
                    assert!(g.replace(cell, LAVA, 0));
                }
            }
            assert_eq!(g.sim.nodes, MAX_NODES);
            let p = g.escape_lava([edge, 81, edge]).unwrap();
            let [x, _, z] = p.xyz();
            assert!(x.abs() <= LIMIT && z.abs() <= LIMIT);
            assert_eq!((x - edge).abs() + (z - edge).abs(), 64);
            assert_eq!(p.base, chunk(p.xyz()));
            assert!(!crate::fluid::hot(g.block(below(p.xyz()))));
            assert_eq!(g.block(p.xyz()), 0);
            assert_eq!(g.block(above(p.xyz())), 0);
        }
    }

    #[test]
    fn lava_escape_checks_flows_at_negative_coordinates_and_open_gates() {
        let mut g = Game::new(Terrain::islands(7));
        // A source on the negative side must exclude candidate columns
        // even in a different chunk. An open gate cannot support the feet.
        assert!(g.replace([-1, 80, -2], crate::fluid::MOLTEN, 0));
        assert!(g.modify([-1, 76, -6], 3));
        assert!(g.edits.set(g.terrain, [-1, 84, -6], crate::motion::OPEN));
        let p = g.escape_lava([-1, 81, -2]).unwrap();
        assert_eq!(p.xyz(), [-1, 77, -6]);
        assert_eq!(p.base, [-1, -1]);
    }

    #[test]
    fn water_brakes_a_fall_after_loading_midair() {
        use crate::fluid::{STREAM, WATER};
        // One dry control, a source, a deeper pool and a real horizontal
        // stream. A layer of water is currently a full block everywhere.
        for (depth, flow) in [(0, false), (1, false), (3, false), (1, true)] {
            let mut g = Game::new(Terrain::islands(7));
            g.bag.creative = false;
            g.player.pos = [8.5, 93., 8.5];
            g.player.grounded = false;
            for x in 6..=9 {
                for z in 7..=9 {
                    assert!(g.modify([x, 80, z], 3));
                    let open = z == 8 && (x == 8 || flow && x == 7);
                    if !open {
                        for h in 1..=depth {
                            assert!(g.modify([x, 80 + h, z], 3));
                        }
                    }
                }
            }
            for h in 1..=depth {
                assert!(g.modify([if flow { 7 } else { 8 }, 80 + h, 8], WATER));
            }
            for _ in 0..45 {
                g.tick(Input::default());
            }
            assert!(!g.player.grounded && g.player.velocity[1] < -14.);
            let expected = if flow {
                STREAM
            } else if depth > 0 {
                WATER
            } else {
                0
            };
            assert_eq!(g.block([8, 81, 8]), expected);
            let mut loaded = Game::new(g.terrain);
            save::decode(&save::encode(&g, 1))
                .unwrap()
                .restore(&mut loaded);
            loaded.paused = false;
            for _ in 45..150 {
                g.tick(Input::default());
                loaded.tick(Input::default());
            }
            assert_eq!(save::encode(&g, 2), save::encode(&loaded, 2));
            assert_eq!(g.player.xyz(), [8, 81, 8]);
            assert!(g.player.grounded && g.life.deaths == 0);
            assert_eq!(g.life.hp == 20, depth > 0);
        }
    }

    #[test]
    fn landing_costs_health() {
        let mut g = Game::new(Terrain::islands(7));
        g.bag.creative = false;
        g.player.pos = [8.5, 93., 8.5];
        g.player.grounded = false;
        g.modify([8, 80, 8], 3);
        for _ in 0..90 {
            g.tick(Input::default());
        }
        assert!(g.life.hp < 20 && g.life.deaths == 0 && g.player.grounded);
    }
}
