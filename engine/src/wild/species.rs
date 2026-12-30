//! Shared, immutable rules. Only the numeric kind and live body state
//! belong in the save and on the wire. Artwork has its own identity.
use super::{DEN_LIGHT_LIMIT, KEEL, TUFT};
use crate::life::{DEN, PLUME};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reaction {
    Flee,
    Pursue { damage: u8, recovery: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Tuft,
    Keel,
}

pub struct Species {
    pub id: u8,
    pub hp: u8,
    /// Number of idle world updates after taking a step.
    pub rest: u8,
    pub reaction: Reaction,
    pub range: i32,
    /// Number of cells a player can target vertically. Movement still
    /// occupies the single foot cell, including in one-cell flumes.
    pub hit_height: u8,
    pub drop: (u8, u16),
    pub model: Model,
    floors: &'static [u8],
    light: (u8, u8),
}

const MARSH: Species = Species {
    id: TUFT,
    hp: 6,
    rest: 4,
    reaction: Reaction::Flee,
    range: 5,
    hit_height: 2,
    drop: (PLUME, 1),
    model: Model::Tuft,
    floors: &[1, 8],
    light: (10, 15),
};
const NIGHT: Species = Species {
    id: KEEL,
    hp: 10,
    rest: 2,
    reaction: Reaction::Pursue {
        damage: 3,
        recovery: 8,
    },
    range: 12,
    hit_height: 2,
    drop: (PLUME, 1),
    model: Model::Keel,
    floors: &[1, 2, 3, 4, 8, 12, DEN],
    light: (0, DEN_LIGHT_LIMIT),
};

// Keep the common body dispatch constant-time and separate from the
// priority used to select a natural spawn. No per-creature allocation.
#[inline]
pub fn species(id: u8) -> Option<&'static Species> {
    match id {
        TUFT => Some(&MARSH),
        KEEL => Some(&NIGHT),
        _ => None,
    }
}

pub(super) fn natural(floor: u8, light: impl FnOnce() -> u8) -> Option<u8> {
    // Avoid filling a light field for a column rejected by both species.
    let rules = [&NIGHT, &MARSH];
    let mut candidates = rules
        .into_iter()
        .filter(|s| s.floors.contains(&floor))
        .peekable();
    candidates.peek()?;
    let amount = light();
    candidates
        .find(|s| (s.light.0..=s.light.1).contains(&amount))
        .map(|s| s.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn definitions_preserve_every_floor_and_light_choice() {
        for floor in 0..=63 {
            for light in 0..=15 {
                let expected = match (floor, light) {
                    (1..=4 | 8 | 12 | DEN, 0..=4) => Some(KEEL),
                    (1 | 8, 10..=15) => Some(TUFT),
                    _ => None,
                };
                assert_eq!(natural(floor, || light), expected);
            }
        }
        assert!(natural(0, || panic!("air should skip lighting")).is_none());
        for id in 0..=255 {
            assert_eq!(species(id).is_some(), matches!(id, TUFT | KEEL));
            if let Some(s) = species(id) {
                assert_eq!(s.id, id);
                assert!(s.hp > 0 && s.hp <= 10 && s.hit_height > 0);
                assert_eq!(s.drop, (PLUME, 1));
            }
        }
    }
}
