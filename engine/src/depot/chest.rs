//! The local player's transfer menu is transient. It never becomes part of
//! a save or a guest snapshot. Each confirmation moves one exact quantity.
use super::CHEST;
use crate::{edit::Cell, input::*, inventory::MAX_STACK, play::Game};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transfer {
    EmptyChest,
    EmptyBag,
    BagFull,
    ChestFull,
    DifferentItem,
    StockChanged,
    Changed,
}

#[derive(Clone, Copy)]
pub struct Chest {
    cell: Cell,
    pub stored: u8,
    pub count: u16,
    selected: u8,
    in_pack: u16,
    pub take: bool,
    pub amount: u16,
    moved: Option<(u8, u16)>,
}

impl Chest {
    pub fn moved(self) -> Option<(u8, u16)> {
        self.moved
    }

    // Taking the last item empties the chest. Keep its identity visible
    // beside the new pack count until the next input.
    pub fn display_item(self) -> u8 {
        self.moved.map_or_else(|| self.item(), |(item, _)| item)
    }

    pub fn item(self) -> u8 {
        if self.take && self.stored != 0 {
            self.stored
        } else {
            self.selected
        }
    }
    // Refreshing may follow a sale or delivery, never a different aim or slot.
    fn live(self, g: &Game) -> Option<(u8, u16)> {
        if !g.panel || g.visitor || !g.building || g.bag.bar[g.material] != self.selected {
            return None;
        }
        let node = g.sim.node(self.cell)?;
        (node.kind == CHEST && g.crosshair()?.cell == self.cell).then_some((node.item, node.count))
    }

    /// Show the current stock even when the requested amount is out of date.
    /// Only a new direction press may accept a revised pair of stacks.
    pub fn preview(self, g: &Game) -> (u8, u16, Result<u16, Transfer>) {
        let Some((item, count)) = self.live(g) else {
            return (0, 0, Err(Transfer::Changed));
        };
        let limit = if (item, count) != (self.stored, self.count)
            || g.bag.count(self.item()) != self.in_pack
        {
            Err(Transfer::StockChanged)
        } else {
            self.capacity(g)
        };
        (item, count, limit)
    }

    pub fn limit(self, g: &Game) -> Result<u16, Transfer> {
        self.preview(g).2
    }

    fn capacity(self, g: &Game) -> Result<u16, Transfer> {
        use Transfer::*;
        if self.take {
            if self.count == 0 {
                return Err(EmptyChest);
            }
            let room = MAX_STACK - g.bag.count(self.stored);
            if room == 0 {
                return Err(BagFull);
            }
            Ok(room.min(self.count))
        } else {
            if self.count != 0 && self.selected != self.stored {
                return Err(DifferentItem);
            }
            if self.count == MAX_STACK {
                return Err(ChestFull);
            }
            let stock = if g.bag.creative {
                MAX_STACK
            } else {
                g.bag.count(self.selected)
            };
            if stock == 0 {
                return Err(EmptyBag);
            }
            Ok(stock.min(MAX_STACK - self.count))
        }
    }
    fn move_stack(&mut self, g: &mut Game) {
        let n = self.amount;
        if n == 0 || !self.limit(g).is_ok_and(|limit| n <= limit) {
            return;
        }
        // Single-threaded simulation: no intervening tick between checking
        // the source and accepting the entire stack at the destination.
        if self.take {
            if !g.bag.add(self.stored, n) {
                return;
            }
            g.consume(self.cell, n);
        } else {
            if !g.deposit(self.cell, self.selected, n) {
                return;
            }
            if !g.bag.creative {
                let spent = g.bag.take(self.selected, n);
                debug_assert!(spent);
            }
        }
        // Record the item before the last withdrawal clears the chest's ID.
        self.moved = Some((self.item(), n));
        let node = g.sim.node(self.cell).unwrap();
        self.stored = node.item;
        self.count = node.count;
        self.in_pack = g.bag.count(self.item());
        self.amount = 1;
    }
}

impl Game {
    pub(crate) fn open_chest(&self) -> Option<Chest> {
        if self.visitor {
            return None;
        }
        let cell = self.hit?.cell;
        let node = self.sim.node(cell)?;
        if node.kind != CHEST || self.crosshair()?.cell != cell {
            return None;
        }
        Some(Chest {
            cell,
            stored: node.item,
            count: node.count,
            selected: self.bag.bar[self.material],
            in_pack: self.bag.count(if node.count > 0 {
                node.item
            } else {
                self.bag.bar[self.material]
            }),
            take: node.count > 0,
            amount: 1,
            moved: None,
        })
    }

    pub fn chest(&self) -> Option<Chest> {
        self.chest.filter(|_| self.panel && !self.visitor)
    }

    pub(crate) fn chest_input(&mut self, mut chest: Chest, pressed: u16) {
        if pressed & (SELECT | CIRCLE | SQUARE) != 0 {
            self.chest = None;
            self.panel = pressed & (SELECT | CIRCLE) == 0;
            return;
        }
        if pressed == 0 {
            return;
        }
        chest.moved = None;
        // Ignore chords; never change the preview and transfer on one press.
        match pressed {
            UP | DOWN => {
                let Some((item, count)) = chest.live(self) else {
                    return;
                };
                chest.stored = item;
                chest.count = count;
                chest.take = pressed == DOWN;
                chest.in_pack = self.bag.count(chest.item());
                chest.amount = 1;
            }
            CROSS => chest.move_stack(self),
            LEFT | RIGHT | L | R | TRIANGLE => {
                let limit = chest.limit(self).unwrap_or(1);
                chest.amount = match pressed {
                    LEFT => chest.amount.saturating_sub(1),
                    RIGHT => chest.amount + 1,
                    L => chest.amount.saturating_sub(10),
                    R => chest.amount + 10,
                    _ if chest.amount == limit => 1,
                    _ => limit,
                }
                .clamp(1, limit);
            }
            _ => (),
        }
        self.chest = Some(chest);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        inventory::MAX_STACK,
        life::{ALLOY, KILN},
        save,
        terrain::Terrain,
    };
    const P: Cell = [8, 80, 8];

    fn fixture() -> Game {
        let mut g = Game::new(Terrain::islands(7));
        g.player.pos = [8.5, 81., 8.5];
        g.player.pitch = -1.5;
        g.player.grounded = true;
        g.building = true;
        g.bag.creative = false;
        g.bag.bar[0] = 12;
        assert!(g.modify(P, CHEST));
        g.tick(Input::default());
        assert_eq!(g.hit.unwrap().cell, P);
        g
    }
    fn click(g: &mut Game, key: u16) {
        g.tick(Input {
            keys: key,
            ..Input::default()
        });
        g.tick(Input::default());
    }

    #[test]
    fn button_moves_are_atomic_and_preserve_survival_stock_and_signal() {
        let mut g = fixture();
        assert!(g.bag.add(12, MAX_STACK));
        let clock = g.ticks;
        click(&mut g, SELECT);
        click(&mut g, TRIANGLE);
        assert_eq!(g.chest().unwrap().amount, MAX_STACK);
        click(&mut g, L);
        click(&mut g, CROSS | RIGHT);
        assert_eq!(g.bag.count(12), MAX_STACK);
        for _ in 0..12 {
            g.tick(Input {
                keys: CROSS,
                ..Input::default()
            });
        }
        g.tick(Input::default());
        let n = g.sim.node(P).unwrap();
        assert_eq!((n.count, n.signal, g.bag.count(12)), (989, 15, 10));
        click(&mut g, TRIANGLE);
        click(&mut g, CROSS);
        let n = g.sim.node(P).unwrap();
        assert_eq!((n.count, n.signal, g.bag.count(12)), (999, 15, 0));
        assert_eq!(g.chest().unwrap().limit(&g), Err(Transfer::ChestFull));
        click(&mut g, DOWN);
        click(&mut g, R);
        click(&mut g, LEFT);
        click(&mut g, CROSS);
        assert_eq!((g.sim.node(P).unwrap().count, g.bag.count(12)), (989, 10));
        click(&mut g, TRIANGLE);
        click(&mut g, CROSS);
        let n = g.sim.node(P).unwrap();
        assert_eq!((n.item, n.count, n.signal, g.bag.count(12)), (0, 0, 0, 999));
        assert_eq!(g.chest().unwrap().limit(&g), Err(Transfer::EmptyChest));
        assert_eq!((g.total(12), g.ticks), (999, clock));
        click(&mut g, CIRCLE);
        assert!(!g.panel && g.chest().is_none());
    }

    #[test]
    fn taking_the_last_item_shows_what_moved_until_the_next_input() {
        let mut g = fixture();
        assert!(g.deposit(P, ALLOY, 3));
        click(&mut g, SELECT);
        click(&mut g, TRIANGLE);
        click(&mut g, CROSS);
        let chest = g.chest().unwrap();
        assert_eq!(chest.stored, 0);
        assert_eq!(chest.moved(), Some((ALLOY, 3)));
        assert_eq!(chest.display_item(), ALLOY);
        assert_eq!(g.bag.count(chest.display_item()), 3);
        let bytes = save::encode(&g, 1);
        click(&mut g, CROSS);
        let chest = g.chest().unwrap();
        assert_eq!(chest.moved(), None);
        assert_eq!(chest.limit(&g), Err(Transfer::EmptyChest));
        assert_eq!(save::encode(&g, 1), bytes);
        click(&mut g, UP);
        click(&mut g, SQUARE);
        assert!(g.panel && g.chest().is_none());
    }

    #[test]
    fn full_bag_partial_take_and_stale_aim_do_not_lose_items() {
        let mut g = fixture();
        assert!(g.bag.add(6, 995));
        assert!(g.deposit(P, 6, 40));
        click(&mut g, SELECT);
        click(&mut g, TRIANGLE);
        assert_eq!(g.chest().unwrap().amount, 4);
        click(&mut g, CROSS);
        assert_eq!(g.chest().unwrap().limit(&g), Err(Transfer::BagFull));
        assert_eq!(g.chest().unwrap().moved(), Some((6, 4)));
        let unchanged = save::encode(&g, 1);
        click(&mut g, CROSS);
        assert_eq!(g.chest().unwrap().moved(), None);
        click(&mut g, UP);
        assert_eq!(g.chest().unwrap().limit(&g), Err(Transfer::DifferentItem));
        click(&mut g, CROSS);
        assert!(save::encode(&g, 1) == unchanged);
        click(&mut g, DOWN);
        assert!(g.bag.take(6, 10));
        assert!(g.deposit(P, 6, 1));
        assert_eq!(g.chest().unwrap().limit(&g), Err(Transfer::StockChanged));
        click(&mut g, CROSS);
        assert_eq!(g.bag.count(6), 989);
        click(&mut g, SELECT);
        click(&mut g, SELECT);
        g.player.pitch = 0.;
        click(&mut g, CROSS);
        assert_eq!(g.chest().unwrap().limit(&g), Err(Transfer::Changed));
        assert_eq!((g.sim.node(P).unwrap().count, g.bag.count(6)), (37, 989));
    }

    #[test]
    fn a_delivery_updates_the_view_but_never_approves_a_stale_transfer() {
        let mut g = fixture();
        assert!(g.deposit(P, 6, 30));
        click(&mut g, SELECT);
        click(&mut g, R);
        assert_eq!(g.chest().unwrap().amount, 11);
        assert!(g.deposit(P, 6, 4));
        let changed = Err(Transfer::StockChanged);
        assert_eq!(g.chest().unwrap().preview(&g), (6, 34, changed));
        for key in [CROSS, DOWN | CROSS, TRIANGLE, CROSS] {
            click(&mut g, key);
            assert_eq!(g.chest().unwrap().preview(&g), (6, 34, changed));
            assert_eq!(g.bag.count(6), 0);
        }
        click(&mut g, DOWN);
        assert_eq!(g.chest().unwrap().amount, 1);
        click(&mut g, R);
        let confirm = Input {
            keys: CROSS,
            ..Input::default()
        };
        g.tick(confirm);
        assert!(g.deposit(P, 6, 3));
        for _ in 0..20 {
            g.tick(confirm);
        }
        let menu = g.chest().unwrap();
        assert_eq!(menu.preview(&g), (6, 26, changed));
        assert_eq!(menu.moved(), Some((6, 11)));
        assert_eq!(g.bag.count(6), 11);
        click(&mut g, DOWN);
        click(&mut g, CROSS);
        assert_eq!(g.chest().unwrap().preview(&g), (6, 25, Ok(25)));
        assert_eq!(g.bag.count(6), 12);
        g.consume(P, 25);
        assert!(g.deposit(P, 12, 5));
        click(&mut g, CROSS);
        assert_eq!(g.chest().unwrap().preview(&g), (12, 5, changed));
        assert_eq!(g.bag.count(12), 0);
        g.player.pitch = 0.;
        click(&mut g, DOWN);
        click(&mut g, CROSS);
        assert_eq!(
            g.chest().unwrap().preview(&g),
            (0, 0, Err(Transfer::Changed))
        );
        assert_eq!(g.chest().unwrap().stored, 6);
        assert_eq!(g.sim.node(P).unwrap().count, 5);
        g.player.pitch = -1.5;
        click(&mut g, DOWN);
        assert_eq!(g.chest().unwrap().preview(&g), (12, 5, Ok(5)));
    }

    #[test]
    fn visitor_gets_pack_and_host_keeps_quick_access_and_button_guards() {
        let mut g = fixture();
        g.bag.creative = true;
        g.visitor = true;
        click(&mut g, SELECT);
        assert!(g.panel && g.chest().is_none());
        click(&mut g, CIRCLE);
        g.visitor = false;
        click(&mut g, UP);
        assert_eq!(g.sim.node(P).unwrap().count, 1);
        click(&mut g, SELECT);
        click(&mut g, UP);
        click(&mut g, TRIANGLE);
        click(&mut g, CROSS);
        assert_eq!(
            (g.sim.node(P).unwrap().count, g.bag.count(12)),
            (MAX_STACK, 0)
        );
        click(&mut g, SQUARE);
        assert!(g.panel && g.chest().is_none());
        assert_eq!(g.sim.bodies, 0);
        click(&mut g, CIRCLE);
        click(&mut g, UP);
        assert_eq!(
            (g.sim.node(P).unwrap().count, g.bag.count(12)),
            (0, MAX_STACK)
        );
        click(&mut g, SELECT);
        g.tick(Input {
            keys: CIRCLE | R,
            ..Input::default()
        });
        for _ in 0..60 {
            g.tick(Input {
                keys: R,
                ..Input::default()
            });
        }
        assert_eq!(g.edit_count, 0);
    }

    #[test]
    fn loading_a_batch_wakes_a_sleeping_kiln_and_restores_mid_process() {
        let mut g = fixture();
        let output = [10, 80, 8];
        g.bag.facing = 1;
        assert!(g.modify([9, 80, 8], KILN));
        assert!(g.modify(output, CHEST));
        assert!(g.bag.add(12, 5));
        for _ in 0..12 {
            g.dynamics();
        }
        click(&mut g, SELECT);
        click(&mut g, TRIANGLE);
        click(&mut g, CROSS);
        click(&mut g, CIRCLE);
        for _ in 0..35 {
            g.dynamics();
        }
        assert_eq!(g.total(ALLOY), 1);
        let mut replay = fixture();
        save::decode(&save::encode(&g, 1))
            .unwrap()
            .restore(&mut replay);
        assert!(!replay.panel && replay.chest().is_none());
        for _ in 0..75 {
            g.dynamics();
            replay.dynamics();
            assert_eq!(g.total(12) + g.total(ALLOY), 5);
        }
        assert_eq!((g.sim.node(output).unwrap().count, g.total(12)), (5, 0));
        assert!(save::encode(&g, 2) == save::encode(&replay, 2));
    }
}
