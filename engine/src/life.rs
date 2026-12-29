use crate::{
    dynamics::*,
    edit::{Cell, Hit},
    inventory::MAX_STACK,
    play::Game,
    pulse::{ahead, behind},
};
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
    pub lost: [u16; 64],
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
            lost: [0; 64],
            deaths: 0,
        }
    }
}
impl Life {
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
impl Game {
    pub fn craft(&mut self, id: u8) -> bool {
        let Some(costs) = recipe(id) else {
            return false;
        };
        if self.bag.count(id) >= MAX_STACK || costs.iter().any(|&(m, q)| self.bag.count(m) < q) {
            return false;
        }
        for (m, q) in costs {
            if q > 0 {
                self.bag.take(m, q);
            }
        }
        self.bag.add(id, 1)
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
    pub fn use_item(&mut self, id: u8) -> bool {
        if !self.bag.creative && self.bag.count(id) == 0 {
            return false;
        }
        match id {
            PICK if self.life.wear == 0 => self.life.wear = 64,
            GUARD if self.life.armor == 0 => self.life.armor = 80,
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
    pub fn build_action(&mut self, hit: Hit, id: u8) -> bool {
        let cell = if id == 0 { hit.cell } else { hit.adjacent };
        if id == 0 {
            let m = self.block(cell);
            if matches!(m, 0 | crate::motion::HEAD | crate::motion::OPEN) {
                return false;
            }
            let recovered = match m {
                62 | 63 => 0,
                _ => m,
            };
            if !self.bag.creative && recovered != 0 && self.bag.count(recovered) >= MAX_STACK {
                return false;
            }
            if !self.modify(cell, 0) {
                return false;
            }
            if !self.bag.creative {
                if recovered != 0 {
                    self.bag.add(recovered, 1);
                }
                self.life.wear = self.life.wear.saturating_sub(1);
            }
            return true;
        }
        if !self.bag.creative && self.bag.count(id) == 0 {
            return false;
        }
        let ok = match id {
            PICK | GUARD | RATION => return self.use_item(id),
            BOOST | SAIL | PLUME | ALLOY => false,
            crate::rail::CART | crate::rail::CARGO => self.launch_cart(hit.cell, id),
            _ => self.block(cell) == 0 && self.modify(cell, id),
        };
        if ok && !self.bag.creative {
            self.bag.take(id, 1);
        }
        ok
    }
    pub fn cook(&mut self, p: Cell, n: Node) {
        let src = behind(p, n.face);
        let Some(a) = self.sim.node(src) else {
            return;
        };
        if a.kind != crate::depot::CHEST || a.count == 0 {
            return;
        }
        let output = match a.item {
            13 | 12 => ALLOY,
            14 => 15,
            GRAIN => RATION,
            _ => return,
        };
        if n.age < 19 {
            self.sim.change(p, |k| k.age += 1);
        } else if self.deposit(ahead(p, n.face), output, 1) {
            self.consume(src, 1);
            self.sim.change(p, |k| k.age = 0);
        }
        self.sim.schedule(p, 1);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{depot::CHEST, terrain::Terrain};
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
