//! FarCraft development saves. All integers and IEEE-754 fields are little endian.
use crate::{
    codec::{self, Value},
    flight::Sprint,
    inventory::{Bag, BLOCK_IDS, ITEMS},
};
use crate::{
    edit::{order, Change, Edits, MATERIALS, MAX_EDITS},
    play::Game,
    simulation::{Blocks, Mode, Player},
    terrain::{Terrain, HEIGHT, LIMIT},
};
use alloc::vec::Vec;
const TAG: &[u8; 8] = b"FCPS\x01\0\0\0";
pub const BASE: usize = 72;
const EXT: &[u8; 8] = b"FCPS\x02\0\0\0";
const WIDE: &[u8; 8] = b"FCPS\x03\0\0\0";
pub const MAX_BYTES: usize = BASE + 10 * MAX_EDITS + 512 * 1024;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Error {
    Empty,
    Version,
    Invalid,
    Io,
    Protected,
}
#[derive(Debug)]
pub struct Snapshot {
    pub sequence: u32,
    pub life: crate::life::Life,
    pub sprint: Sprint,
    pub sim: crate::dynamics::Sim,
    pub bag: Bag,
    pub terrain: Terrain,
    pub player: Player,
    pub edits: Edits,
    pub sun_offset: u32,
    pub ticks: u32,
    pub material: usize,
    pub building: bool,
    pub debug: bool,
}
impl Snapshot {
    pub fn restore(self, g: &mut Game) {
        *g = Game::new(self.terrain);
        g.bag = self.bag;
        g.sim = self.sim;
        g.life = self.life;
        g.sprint = self.sprint;
        g.player = self.player;
        g.edits = self.edits;
        g.material = self.material;
        g.debug = self.debug;
        g.building = self.building;
        g.ticks = self.ticks;
        g.sun_offset = self.sun_offset;
        g.origin = g.player.base.map(|x| x * 16);
        g.tile.generate(g.terrain, g.origin[0], g.origin[1]);
        g.paused = true;
        g.selected = 4;
    }
}
pub(crate) fn crc(bytes: &[u8]) -> u32 {
    const TABLE: [u32; 16] = {
        let mut table = [0; 16];
        let mut i = 0;
        while i < 16 {
            let mut n = i as u32;
            let mut j = 0;
            while j < 4 {
                n = (n >> 1) ^ if n & 1 == 1 { 0xedb88320 } else { 0 };
                j += 1;
            }
            table[i] = n;
            i += 1;
        }
        table
    };
    let mut c = !0u32;
    for &v in bytes {
        c ^= v as u32;
        for _ in 0..2 {
            c = (c >> 4) ^ TABLE[(c & 15) as usize];
        }
    }
    !c
}
// Old builds must recognize a newer world as protected even when the only
// remaining bucket is in a wagon or the routing rule of an empty filter.
fn wide_items(bag: &Bag, life: &crate::life::Life, sim: &crate::dynamics::Sim) -> bool {
    bag.bar.iter().any(|&id| id as usize >= BLOCK_IDS)
        || bag.counts[BLOCK_IDS..]
            .iter()
            .chain(&life.lost[BLOCK_IDS..])
            .any(|&n| n != 0)
        || sim.regions.values().any(|r| {
            r.nodes.values().any(|n| {
                n.item as usize >= BLOCK_IDS
                    || (n.kind == crate::depot::FILTER && crate::inventory::bucket(n.setting))
            }) || r.bodies.values().any(|b| b.item as usize >= BLOCK_IDS)
        })
}
pub fn encode(g: &Game, sequence: u32) -> Vec<u8> {
    let mut v = Vec::with_capacity(BASE + 10 * g.edits.0.len());
    let p = g.player;
    v.extend_from_slice(TAG);
    v.extend(sequence.to_le_bytes());
    v.extend(g.terrain.seed.to_le_bytes());
    for a in p.base {
        v.extend(a.to_le_bytes());
    }
    for f in p.pos.into_iter().chain(p.velocity).chain([p.yaw, p.pitch]) {
        v.extend(f.to_le_bytes());
    }
    let mode = match p.mode {
        Mode::Walk => 0,
        Mode::Fly => 1,
        Mode::Glide => 2,
    };
    v.extend([
        mode,
        p.sensitivity,
        g.material as u8,
        g.debug as u8 | (g.building as u8) << 1 | (p.grounded as u8) << 2,
    ]);
    v.extend(g.ticks.to_le_bytes());
    v.extend((g.edits.0.len() as u32).to_le_bytes());
    let mut extended_material = false;
    for change in &g.edits.0 {
        extended_material |= change.material > 15;
        let [x, y, z] = change.cell;
        v.extend(x.to_le_bytes());
        v.extend(z.to_le_bytes());
        v.extend([y as u8, change.material]);
    }
    let base = v.len();
    let wide = wide_items(&g.bag, &g.life, &g.sim);
    let width = if wide { ITEMS } else { BLOCK_IDS };
    if g.bag != Bag::default() {
        g.bag.put_stacks(&mut v, 1, width);
    }
    if g.terrain.islands {
        codec::field(&mut v, 2, &1u8);
    }
    if g.sun_offset != 0 {
        codec::field(&mut v, 3, &g.sun_offset);
    }
    if g.sim != Default::default() {
        codec::field(&mut v, 5, &g.sim);
    }
    if g.life != Default::default() {
        g.life.put_stacks(&mut v, 6, width);
    }
    if g.sprint != Sprint::default() {
        codec::field(&mut v, 7, &g.sprint);
    }
    // Even with the original hotbar and no running devices, a static
    // post-v1 block (e.g. CAMP) requires a v2 record.
    if extended_material && v.len() == base {
        g.bag.put_stacks(&mut v, 1, width);
    }
    if v.len() != base {
        v[..8].copy_from_slice(if wide { WIDE } else { EXT });
    }
    v.extend(crc(&v).to_le_bytes());
    v
}
pub fn decode(v: &[u8]) -> Result<Snapshot, Error> {
    decode_for(v, None)
}

// A visitor receives their own camera and the host's world. Only the host
// may occupy a car. A disk save always belongs to the local player.
pub(crate) fn decode_for(v: &[u8], peers: Option<&[crate::edit::Cell]>) -> Result<Snapshot, Error> {
    use Error::Invalid;
    if v.len() < 8 || &v[..4] != b"FCPS" {
        return Err(Invalid);
    }
    let wide = &v[..8] == WIDE;
    let width = if wide { ITEMS } else { BLOCK_IDS };
    if &v[..8] != TAG && &v[..8] != EXT && !wide {
        return Err(Error::Version);
    }
    if !(BASE..=MAX_BYTES).contains(&v.len()) {
        return Err(Invalid);
    }
    let word = |i: usize| u32::from_le_bytes(v[i..i + 4].try_into().unwrap());
    let count = word(64) as usize;
    if count > MAX_EDITS
        || v.len() < BASE + count * 10
        || word(v.len() - 4) != crc(&v[..v.len() - 4])
    {
        return Err(Invalid);
    }
    let end = 68 + count * 10;
    let mut extra = &v[end..v.len() - 4];
    if (&v[..8] == TAG) != extra.is_empty() {
        return Err(Invalid);
    }
    let mut bag = Bag::default();
    let mut islands = false;
    let mut sun_offset = 0;
    let mut sim = crate::dynamics::Sim::default();
    let mut life = crate::life::Life::default();
    let mut sprint = Sprint::default();
    let mut last = 0;
    while !extra.is_empty() {
        let (tag, mut data) = codec::next(&mut extra)?;
        if tag <= last {
            return Err(Invalid);
        }
        last = tag;
        match tag {
            1 => {
                bag = Bag::read_stacks(&mut data, width)?;
                if !bag.valid() {
                    return Err(Invalid);
                }
            }
            2 if u8::read(&mut data)? == 1 => islands = true,
            3 => {
                sun_offset = u32::read(&mut data)?;
                if sun_offset >= crate::light::DAY {
                    return Err(Invalid);
                }
            }
            4 => sim = crate::dynamics::Sim::decode(&mut data, false)?,
            5 if sim == Default::default() => sim = crate::dynamics::Sim::read(&mut data)?,
            6 => {
                life = crate::life::Life::read_stacks(&mut data, width)?;
                if !life.valid() {
                    return Err(Invalid);
                }
            }
            7 => sprint = Sprint::read(&mut data)?,
            _ => return Err(Error::Version),
        }
        if !data.is_empty() {
            return Err(Invalid);
        }
    }
    if wide != wide_items(&bag, &life, &sim) {
        return Err(Invalid);
    }
    let sequence = word(8);
    let terrain = if islands {
        Terrain::islands(word(12))
    } else {
        Terrain::classic(word(12))
    };
    let f = |i| f32::from_bits(word(i));
    let p = Player {
        base: [word(16) as i32, word(20) as i32],
        pos: [f(24), f(28), f(32)],
        velocity: [f(36), f(40), f(44)],
        yaw: f(48),
        pitch: f(52),
        mode: match v[56] {
            0 => Mode::Walk,
            1 => Mode::Fly,
            2 => Mode::Glide,
            _ => return Err(Invalid),
        },
        sensitivity: v[57],
        grounded: v[59] & 4 != 0,
        impacts: 0,
    };
    let material = v[58] as usize;
    let building = v[59] & 2 != 0;
    if sequence == 0
        || p.base.iter().any(|a| a.unsigned_abs() > LIMIT as u32 / 16)
        || ![p.pos[0], p.pos[2]].iter().all(|x| (0.0..16.0).contains(x))
        || !(0.0..=384.0).contains(&p.pos[1])
        || !(-1.5..=1.5).contains(&p.pitch)
        || !(-4.0..=4.0).contains(&p.yaw)
        || !p.velocity.iter().all(|x| (-64.0..=64.0).contains(x))
        || !(1..=6).contains(&p.sensitivity)
        || material >= MATERIALS.len()
        || v[59] > 7
        || (building && p.mode == Mode::Glide)
        || !sprint.resume(p, bag.creative)
    {
        return Err(Invalid);
    }
    // Leave room for the first construction after loading a large island.
    // 64 records cost 1 KiB, versus copying over 512 KiB on the first edit.
    let capacity = if count >= MAX_EDITS / 2 {
        (count + 64).min(MAX_EDITS)
    } else {
        count
    };
    let mut changes: Vec<Change> = Vec::with_capacity(capacity);
    for i in (68..end).step_by(10) {
        let cell = [word(i) as i32, v[i + 8] as i32, word(i + 4) as i32];
        let m = v[i + 9];
        if cell[0].unsigned_abs() > LIMIT as u32
            || cell[2].unsigned_abs() > LIMIT as u32
            || !(1..HEIGHT).contains(&cell[1])
            || (v[4] == 1 && m > 15)
            || (m > 59 && !matches!(m, 60..=63))
            || changes.last().is_some_and(|a| order(a.cell) >= order(cell))
        {
            return Err(Invalid);
        }
        changes.push(Change { cell, material: m });
    }
    let edits = Edits(changes);
    struct Loaded<'a>(Terrain, &'a Edits);
    impl Blocks for Loaded<'_> {
        fn block(&self, x: i32, y: i32, z: i32) -> u8 {
            self.1
                .get([x, y, z])
                .unwrap_or_else(|| self.0.block(x, y, z))
        }
    }
    let mut occupied = false;
    for r in sim.regions.values() {
        for b in r.bodies.values() {
            if b.kind == crate::rail::RIDE && b.flags & 1 != 0 {
                let matches = match peers {
                    None => !building && p == crate::rail::seated(p, b.cell),
                    Some(others) => others.first() == Some(&b.cell),
                };
                if occupied || !matches {
                    return Err(Invalid);
                }
                occupied = true;
            }
        }
        for (&cell, n) in &r.nodes {
            let [x, y, z] = cell;
            if edits.get(cell).unwrap_or_else(|| terrain.block(x, y, z)) != n.kind {
                return Err(Invalid);
            }
        }
    }
    if p.blocked(&Loaded(terrain, &edits), p.pos) {
        return Err(Invalid);
    }
    Ok(Snapshot {
        sequence,
        sprint,
        life,
        sim,
        bag,
        terrain,
        player: p,
        edits,
        ticks: word(60),
        sun_offset,
        material,
        building,
        debug: v[59] & 1 != 0,
    })
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadState {
    Clean,
    Recovered(Error),
    Conflict([Revision; 2]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Branch {
    First,
    Second,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub records: [Revision; 2],
    pub branch: Branch,
}

/// Read the first record on a tie. Distinguish exact duplicates from a
/// fork, even if the two records happen to have the same checksum.
pub fn newest(slots: [Option<&[u8]>; 2]) -> Result<(usize, Snapshot, LoadState), Error> {
    select(slots, None)
}

/// Revalidate both records on selection. A changed pair must not silently
/// turn an explicit choice into a regular load or a backup recovery.
pub fn select(
    slots: [Option<&[u8]>; 2],
    choice: Option<Choice>,
) -> Result<(usize, Snapshot, LoadState), Error> {
    let prefer_second = choice.is_some_and(|c| c.branch == Branch::Second);
    let mut best: Option<(usize, Snapshot)> = None;
    let mut failure = None;
    let mut conflict = false;
    for (i, v) in slots.into_iter().enumerate() {
        let Some(bytes) = v else { continue };
        match decode(bytes) {
            Ok(s) => {
                if let Some((index, current)) = &best {
                    if current.sequence == s.sequence && slots[*index] != v {
                        conflict = true;
                    }
                    if current.sequence > s.sequence
                        || (current.sequence == s.sequence && !prefer_second)
                    {
                        continue;
                    }
                }
                best = Some((i, s));
            }
            Err(e) => failure = Some(e),
        }
    }
    let (i, s) = best.ok_or(failure.unwrap_or(Error::Empty))?;
    let state = if conflict {
        let [a, b] = slots;
        let mut pair = [
            Revision::from_verified(a.ok_or(Error::Invalid)?)?,
            Revision::from_verified(b.ok_or(Error::Invalid)?)?,
        ];
        for revision in &mut pair {
            revision.copy_only = true;
        }
        LoadState::Conflict(pair)
    } else if let Some(error) = failure {
        LoadState::Recovered(error)
    } else {
        LoadState::Clean
    };
    if let Some(choice) = choice {
        if state != LoadState::Conflict(choice.records) {
            return Err(Error::Protected);
        }
    }
    Ok((i, s, state))
}

/// Select a generation after reading the two files independently.
pub fn resume(
    records: [Result<Option<&[u8]>, Error>; 2],
    choice: Option<Choice>,
) -> Result<(Snapshot, LoadState, Revision), Error> {
    let io_failure = records.contains(&Err(Error::Io));
    // An explicit fork choice requires both original records. Never open
    // another branch automatically if either file becomes unavailable.
    if io_failure && choice.is_some() {
        return Err(Error::Io);
    }
    let slots = records.map(|read| match read {
        Err(Error::Io) => Ok(None),
        result => result,
    });
    let [a, b] = slots;
    let slots = [a?, b?];
    let (i, snapshot, mut state) =
        select(slots, choice).map_err(|e| if io_failure { Error::Io } else { e })?;
    if io_failure {
        state = LoadState::Recovered(Error::Io);
    }
    let mut revision = match state {
        LoadState::Conflict(records) => records[i],
        _ => Revision::from_verified(slots[i].ok_or(Error::Invalid)?)?,
    };
    revision.copy_only = protected_sibling(state, slots[1 - i]);
    Ok((snapshot, state, revision))
}

// Carry this restriction through the whole session. A sibling disappearing
// later does not give the recovered branch permission to replace it.
fn protected_sibling(state: LoadState, other: Option<&[u8]>) -> bool {
    matches!(
        state,
        LoadState::Conflict(_) | LoadState::Recovered(Error::Io | Error::Version)
    ) || other.is_some_and(|v| !v.starts_with(TAG) && !v.starts_with(EXT) && !v.starts_with(WIDE))
}

#[test]
fn recover_readable_generation_even_when_the_other_read_fails() {
    let g = Game::new(Terrain::islands(7));
    let data = encode(&g, 19);
    let ok = Ok(Some(data.as_slice()));
    for records in [[ok, Err(Error::Io)], [Err(Error::Io), ok]] {
        let (snapshot, status, stamp) = resume(records, None).unwrap();
        assert_eq!(status, LoadState::Recovered(Error::Io));
        assert_eq!(snapshot.sequence, 19);
        assert!(stamp.copy_only);
        let changed = [Some(data.as_slice()), None];
        assert_eq!(plan(changed, true, Some(stamp)), Err(Error::Protected));
        assert_eq!(
            plan([None, None], false, Some(stamp)),
            Ok(Plan::Write(0, 1))
        );
        let records_before_failure = [stamp; 2];
        let pick = Choice {
            records: records_before_failure,
            branch: Branch::First,
        };
        assert!(resume(records, Some(pick)).is_err());
    }
    for other in [Err(Error::Io), Ok(None), Ok(Some(b"broken".as_slice()))] {
        assert_eq!(
            resume([other, Err(Error::Io)], None).unwrap_err(),
            Error::Io
        );
    }
}

#[test]
fn an_unrecognized_sibling_keeps_the_source_read_only_even_if_removed() {
    for t in [Terrain::islands(7), Terrain::classic(7)] {
        let data = encode(&Game::new(t), 19);
        let ok = Ok(Some(data.as_slice()));
        for unknown in [b"foreign".as_slice(), b"FCPS\x04\0\0\0", b""] {
            let bad = Ok(Some(unknown));
            for records in [[bad, ok], [ok, bad]] {
                let (_, status, stamp) = resume(records, None).unwrap();
                assert!(matches!(status, LoadState::Recovered(_)));
                assert!(stamp.copy_only);
                assert_eq!(
                    plan([Some(&data), None], true, Some(stamp)),
                    Err(Error::Protected)
                );
                assert_eq!(
                    plan([None, None], false, Some(stamp)),
                    Ok(Plan::Write(0, 1))
                );
            }
        }
        // A truncated record of our own format is repairable.
        let damaged = &data[..data.len() - 5];
        let (_, status, stamp) = resume([ok, Ok(Some(damaged))], None).unwrap();
        assert_eq!(status, LoadState::Recovered(Error::Invalid));
        assert!(!stamp.copy_only);
        assert_eq!(
            plan([Some(&data), Some(damaged)], true, Some(stamp)),
            Ok(Plan::Write(1, 20))
        );
    }
}

pub fn destination(slots: [Option<&[u8]>; 2]) -> Result<(usize, u32), Error> {
    match newest(slots) {
        Ok((i, s, state)) => {
            if protected_sibling(state, slots[1 - i]) {
                return Err(Error::Protected);
            }
            Ok((1 - i, s.sequence.checked_add(1).ok_or(Error::Protected)?))
        }
        Err(Error::Empty) => Ok((0, 1)),
        Err(_) if slots.contains(&None) => Ok((slots[0].is_some() as usize, 1)),
        Err(e) => Err(e),
    }
}

/// Session reference to a validated generation. This is not serialized.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Revision {
    pub sequence: u32,
    checksum: u32,
    pub seed: u32,
    pub ticks: u32,
    copy_only: bool,
}
impl Revision {
    pub fn copy_only(self) -> bool {
        self.copy_only
    }
    pub fn from_verified(record: &[u8]) -> Result<Self, Error> {
        if record.len() < BASE {
            return Err(Error::Invalid);
        }
        Ok(Self {
            sequence: u32::from_le_bytes(record[8..12].try_into().unwrap()),
            seed: u32::from_le_bytes(record[12..16].try_into().unwrap()),
            ticks: u32::from_le_bytes(record[60..64].try_into().unwrap()),
            copy_only: false,
            checksum: u32::from_le_bytes(record[record.len() - 4..].try_into().unwrap()),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    Confirm(Revision),
    Write(usize, u32),
}
/// Only a fresh game on its default slot can ask to replace an existing
/// world. Saving to a different slot is always an empty-slot copy.
pub fn plan(
    slots: [Option<&[u8]>; 2],
    same_slot: bool,
    expected: Option<Revision>,
) -> Result<Plan, Error> {
    if same_slot && expected.is_some_and(|v| v.copy_only) {
        return Err(Error::Protected);
    }
    if slots == [None, None] {
        return if same_slot && expected.is_some() {
            Err(Error::Protected)
        } else {
            Ok(Plan::Write(0, 1))
        };
    }
    if !same_slot {
        return Err(Error::Protected);
    }
    let (index, sequence) = destination(slots)?;
    // Keep damaged or unfamiliar generations for manual recovery when
    // neither copy could be loaded. Never guess a revision from such bytes.
    if sequence <= 1 {
        return Err(Error::Protected);
    }
    let prior = Revision::from_verified(slots[1 - index].ok_or(Error::Protected)?)?;
    match expected {
        Some(v) if v == prior => Ok(Plan::Write(index, sequence)),
        Some(_) => Err(Error::Protected),
        None => Ok(Plan::Confirm(prior)),
    }
}

#[test]
fn conflicting_valid_generations_are_copy_only() {
    for terrain in [Terrain::classic(7), Terrain::islands(7)] {
        let mut g = Game::new(terrain);
        let a = encode(&g, 3);
        g.ticks = 640;
        let b = encode(&g, 3);
        for (left, right) in [(&a, &b), (&b, &a)] {
            let slots = [Some(left.as_slice()), Some(right.as_slice())];
            let stamp = Revision::from_verified(left).unwrap();
            let (index, selected, state) = newest(slots).unwrap();
            assert_eq!(index, 0);
            let LoadState::Conflict(records) = state else {
                panic!("fork missed")
            };
            for (i, branch) in [Branch::First, Branch::Second].into_iter().enumerate() {
                let choice = Some(Choice { records, branch });
                let (chosen, snapshot, status) = select(slots, choice).unwrap();
                assert_eq!((chosen, status), (i, state));
                assert_eq!(snapshot.ticks, records[i].ticks);
                let mut restored = Game::new(terrain);
                snapshot.restore(&mut restored);
                assert_eq!(encode(&restored, 3), slots[i].unwrap());
                assert_eq!(
                    plan([None, None], false, Some(records[i])),
                    Ok(Plan::Write(0, 1))
                );
                // Protection survives a missing sibling or an externally replaced pair.
                let mut missing = slots;
                missing[1 - i] = None;
                assert_eq!(plan(missing, true, Some(records[i])), Err(Error::Protected));
                for changed in [
                    missing,
                    [slots[1], slots[0]],
                    [slots[i], slots[i]],
                    [slots[i], Some(&b"broken"[..])],
                ] {
                    assert_eq!(select(changed, choice).unwrap_err(), Error::Protected);
                }
            }
            assert_eq!(selected.ticks, decode(left).unwrap().ticks);
            assert_eq!(destination(slots), Err(Error::Protected));
            assert_eq!(plan(slots, true, None), Err(Error::Protected));
            assert_eq!(plan(slots, true, Some(stamp)), Err(Error::Protected));
            assert_eq!(
                plan([None, None], false, Some(stamp)),
                Ok(Plan::Write(0, 1))
            );
            let identical = [slots[0], slots[0]];
            assert_eq!(newest(identical).unwrap().2, LoadState::Clean);
            assert_eq!(plan(identical, true, Some(stamp)), Ok(Plan::Write(1, 4)));
        }
    }
}

#[test]
fn new_game_copy_and_resumed_world_obey_generation_ownership() {
    let mut g = Game::new(Terrain::islands(73));
    let bytes = encode(&g, 1);
    let slot = [Some(bytes.as_slice()), None];
    let source = Revision::from_verified(&bytes).unwrap();
    assert_eq!(plan(slot, true, None), Ok(Plan::Confirm(source)));
    assert_eq!(plan(slot, true, Some(source)), Ok(Plan::Write(1, 2)));
    assert_eq!(plan(slot, false, Some(source)), Err(Error::Protected));
    assert_eq!(
        plan([None, None], false, Some(source)),
        Ok(Plan::Write(0, 1))
    );
    assert_eq!(
        plan([None, None], true, Some(source)),
        Err(Error::Protected)
    );
    assert_eq!(plan([None, None], true, None), Ok(Plan::Write(0, 1)));
    assert_eq!(
        plan([Some(b"other"), None], true, None),
        Err(Error::Protected)
    );
    assert_eq!(
        plan([slot[0], Some(b"other")], true, Some(source)),
        Err(Error::Protected)
    );
    g.ticks = 321;
    let different = encode(&g, 1);
    assert_eq!(
        plan([Some(&different), None], true, Some(source)),
        Err(Error::Protected)
    );
    let newer = encode(&g, 2);
    assert_eq!(
        plan([slot[0], Some(&newer)], true, Some(source)),
        Err(Error::Protected)
    );
    assert_eq!(
        plan(
            [slot[0], Some(&newer[..newer.len() - 3])],
            true,
            Some(source)
        ),
        Ok(Plan::Write(1, 2))
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Input;
    #[test]
    fn classic_map_with_new_static_item_requires_an_extension() {
        let mut g = Game::new(Terrain::classic(7));
        let initial = encode(&g, 1);
        assert_eq!(&initial[..8], TAG);
        let cell = [16, 90, -1];
        assert!(g.modify(cell, crate::life::CAMP));
        assert_eq!(g.bag, Bag::default());
        let data = encode(&g, 2);
        let snap = decode(&data).unwrap();
        assert_eq!(snap.edits.get(cell), Some(crate::life::CAMP));
        assert_eq!(&data[..8], EXT);
        snap.restore(&mut g);
        assert_eq!(encode(&g, 2), data);
        assert!(g.modify(cell, 0));
        assert_eq!(encode(&g, 1), initial);
    }
    fn edited() -> Game {
        let mut g = Game::new(Terrain::classic(971));
        g.player.pitch = -0.72;
        for i in 0..120 {
            g.tick(Input::build(i));
        }
        for x in [-1, 0, 15, 16] {
            assert!(g.edits.set(g.terrain, [x, 88, -16], 6));
        }
        g.debug = true;
        g.player.sensitivity = 6;
        g
    }
    #[test]
    fn invalid_cargo_recovers_the_previous_full_wagon() {
        use crate::{
            inventory::{BUCKET, LAVA_BUCKET, WATER_BUCKET},
            rail::{CARGO, RAIL},
        };
        let track = [0, 80, 3];
        for item in [6, BUCKET, WATER_BUCKET, LAVA_BUCKET] {
            let mut g = Game::new(Terrain::islands(7));
            assert!(g.modify(track, RAIL));
            assert!(g.launch_cart(track, CARGO));
            let set_load = |g: &mut Game, count: u16, flags: u8| {
                let r = g.sim.regions.get_mut(&[0, 0]).unwrap();
                let b = r.bodies.values_mut().next().unwrap();
                b.item = item;
                b.count = count;
                b.flags = flags;
            };
            set_load(&mut g, 64, 0);
            let first = encode(&g, 1);
            assert_eq!(first[4], if item == 6 { 2 } else { 3 });
            for (count, flags) in [(65, 0), (999, 0), (64, 1), (64, 128), (0, 0)] {
                set_load(&mut g, count, flags);
                let next = encode(&g, 2);
                assert!(
                    matches!(decode(&next), Err(Error::Invalid)),
                    "item {item}, count {count}, flags {flags}"
                );
                let (slot, state, warning) = newest([Some(&first), Some(&next)]).unwrap();
                assert_eq!((slot, warning), (0, LoadState::Recovered(Error::Invalid)));
                state.restore(&mut g);
                assert_eq!(g.total(item), 64);
                assert_eq!(encode(&g, 1), first);
            }
        }
    }

    #[test]
    fn seated_saves_reject_detached_or_duplicate_passengers() {
        use crate::rail::{CART, RAIL};
        let mut g = Game::new(Terrain::islands(7));
        let first = [-1, 80, 3];
        let second = [100, 80, 3];
        for track in [first, second] {
            assert!(g.modify(track, RAIL));
            assert!(g.launch_cart(track, CART));
        }
        assert!(g.board(first));
        let valid = encode(&g, 1);
        assert!(decode(&valid).is_ok());
        let seated = g.player;
        g.player.pos[0] -= 1.;
        let bad = encode(&g, 2);
        assert!(matches!(decode(&bad), Err(Error::Invalid)));
        let (slot, recovered, warning) = newest([Some(&valid), Some(&bad)]).unwrap();
        assert_eq!(
            (slot, recovered.sequence, warning),
            (0, 1, LoadState::Recovered(Error::Invalid))
        );
        g.player = seated;
        g.player.switch(Mode::Fly);
        assert!(matches!(decode(&encode(&g, 2)), Err(Error::Invalid)));
        g.player = seated;
        let region = g.sim.regions.get_mut(&[6, 0]).unwrap();
        region.bodies.values_mut().next().unwrap().flags = 1;
        assert!(matches!(decode(&encode(&g, 2)), Err(Error::Invalid)));
    }

    #[test]
    fn restore_and_resume() {
        assert_eq!(crc(b"123456789"), 0xcbf43926);
        let mut g = edited();
        let bytes = encode(&g, 8);
        let mut b = Game::new(Terrain::classic(1));
        decode(&bytes).unwrap().restore(&mut b);
        assert_eq!(encode(&b, 8), bytes);
        assert_eq!(b.edits.get([-1, 88, -16]), Some(6));
        b.paused = false;
        for i in 0..240 {
            g.tick(Input::demo(i));
            b.tick(Input::demo(i));
            assert_eq!(g.player, b.player);
            assert_eq!(g.edits, b.edits);
        }
    }
    #[test]
    fn interrupted_writes_and_damaged_data() {
        let g = edited();
        let first = encode(&g, 1);
        let second = encode(&g, 2);
        assert_eq!(destination([None, None]), Ok((0, 1)));
        assert_eq!(destination([Some(&first), None]), Ok((1, 2)));
        assert_eq!(destination([Some(&first), Some(&second)]), Ok((0, 3)));
        assert_eq!(
            destination([Some(&first), Some(b"unrelated")]),
            Err(Error::Protected)
        );
        for cut in 0..second.len() {
            let (i, _, fallback) = newest([Some(&first), Some(&second[..cut])]).unwrap();
            assert_eq!(i, 0);
            assert!(matches!(fallback, LoadState::Recovered(_)));
            let mut bad = second.clone();
            bad[cut] ^= 1;
            assert!(decode(&bad).is_err());
        }
        let mut old = second.clone();
        old[4] = 0;
        assert_eq!(decode(&old).unwrap_err(), Error::Version);
        for (pos, field) in [
            (24, f32::NAN.to_bits()),
            (16, i32::MAX as u32),
            (64, u32::MAX),
            (56, 128),
            (8, 0),
            (68, i32::MIN as u32),
        ] {
            let mut bad = second.clone();
            bad[pos..pos + 4].copy_from_slice(&field.to_le_bytes());
            let n = bad.len() - 4;
            let c = crc(&bad[..n]);
            bad[n..].copy_from_slice(&c.to_le_bytes());
            assert_eq!(decode(&bad).unwrap_err(), Error::Invalid);
        }
    }
    #[test]
    fn building_after_a_large_save_never_reserves_over_the_world_limit() {
        let mut g = Game::new(Terrain::classic(7));
        for count in [8_191, 32_768, 32_769, 48_000, 65_025, MAX_EDITS - 1] {
            for x in g.edits.0.len()..count {
                assert!(g.edits.set(g.terrain, [x as i32, 94, 0], 10));
            }
            let v = encode(&g, 1);
            let mut edited = decode(&v).unwrap().edits;
            let initial = edited.0.capacity();
            assert!(edited.set(g.terrain, [-1, 94, 0], 6));
            let capacity = edited.0.capacity();
            assert!(
                capacity <= MAX_EDITS,
                "{count} edits grew from {initial} to {capacity}"
            );
            if count >= MAX_EDITS / 2 {
                assert_eq!(capacity, initial);
            }
            for i in 2..=100.min(MAX_EDITS - count) {
                assert!(edited.set(g.terrain, [-(i as i32), 94, 0], 6));
                assert!(edited.0.capacity() <= MAX_EDITS);
                assert!(edited.0.capacity() >= edited.0.len());
            }
            for i in 2..=100.min(MAX_EDITS - count) {
                assert!(edited.set(g.terrain, [-(i as i32), 94, 0], 0));
            }
            assert!(edited.set(g.terrain, [-1, 94, 0], 0));
            assert_eq!(edited, g.edits);
        }
    }

    #[test]
    fn large_world() {
        let mut g = Game::new(Terrain::classic(7));
        for x in 0..MAX_EDITS {
            assert!(g.edits.set(g.terrain, [x as i32, 94, 0], 10));
        }
        assert!(!g.edits.set(g.terrain, [0, 95, 0], 10));
        let v = encode(&g, 1);
        assert_eq!(v.len(), BASE + MAX_EDITS * 10);
        assert_eq!(decode(&v).unwrap().edits, g.edits);
    }
}

#[test]
fn custom_inventory_round_trip_and_forward_protection() {
    let mut g = Game::new(Terrain::classic(73));
    let old = encode(&g, 1);
    assert_eq!(&old[..8], TAG);
    g.bag.bar[0] = 4;
    g.bag.invert = true;
    g.bag.facing = 3;
    assert!(g.bag.add(3, 29));
    let mut new = encode(&g, 2);
    assert_eq!(&new[..8], EXT);
    assert_eq!(decode(&new).unwrap().bag, g.bag);
    assert_eq!(destination([Some(&old), Some(&new)]), Ok((0, 3)));
    new[68] = 77;
    let end = new.len() - 4;
    let sum = crc(&new[..end]);
    new[end..].copy_from_slice(&sum.to_le_bytes());
    assert_eq!(destination([Some(&old), Some(&new)]), Err(Error::Protected));
}

#[test]
fn bucket_width_is_driven_by_every_owner_and_old_arrays_stay_byte_exact() {
    use crate::{
        depot::{CHEST, FILTER},
        inventory::{BUCKET, LAVA_BUCKET, WATER_BUCKET},
    };
    let mut g = Game::new(Terrain::classic(73));
    g.bag.creative = false;
    g.bag.facing = 3;
    g.bag.invert = true;
    g.life.deaths = 0x11223344;
    assert!(g.bag.add(59, 2));
    let old = encode(&g, 1);
    assert_eq!(&old[..8], EXT);
    // Hand-assemble the two legacy fields using their original widths.
    let mut fields = alloc::vec::Vec::new();
    fields.extend([1, 140, 0, 0, 0]);
    fields.extend(g.bag.bar);
    let mut counts = [0u16; 64];
    counts[59] = 2;
    counts.put(&mut fields);
    fields.extend([3, 1, 0]);
    fields.extend([6, 162, 0, 0, 0]);
    fields.extend([20, 100, 12, 0, 0, 0]);
    fields.extend([0; 24 + 128]);
    fields.extend(0x11223344u32.to_le_bytes());
    assert_eq!(&old[68..old.len() - 4], fields);
    let cell = [16, 84, -1];
    for owner in 0..6 {
        decode(&old).unwrap().restore(&mut g);
        assert_eq!(encode(&g, 1), old);
        match owner {
            0 => g.bag.bar[8] = BUCKET,
            1 => assert!(g.bag.add(WATER_BUCKET, 999)),
            2 => {
                g.life.grave = cell;
                g.life.lost[LAVA_BUCKET as usize] = 2;
            }
            3 => {
                assert!(g.modify(cell, CHEST));
                assert!(g.deposit(cell, BUCKET, 1));
            }
            4 => assert!(g.drop_stack(cell, LAVA_BUCKET, 1)),
            _ => {
                assert!(g.modify(cell, FILTER));
                g.sim.change(cell, |n| n.setting = WATER_BUCKET);
            }
        }
        let new = encode(&g, 2);
        assert_eq!(&new[..8], WIDE);
        assert_eq!(destination([Some(&old), Some(&new)]), Ok((0, 3)));
        decode(&new).unwrap().restore(&mut g);
        assert_eq!(encode(&g, 2), new);
        for cut in 0..new.len() {
            assert!(decode(&new[..cut]).is_err());
        }
        // A valid checksum does not make an incorrectly sized field valid.
        let mut bad = new.clone();
        bad[..8].copy_from_slice(EXT);
        let end = bad.len() - 4;
        let sum = crc(&bad[..end]);
        bad[end..].copy_from_slice(&sum.to_le_bytes());
        assert_eq!(decode(&bad).unwrap_err(), Error::Invalid);
    }
    g.bag.counts[BUCKET as usize] = 1000;
    assert_eq!(decode(&encode(&g, 3)).unwrap_err(), Error::Invalid);
    g.bag.counts[BUCKET as usize] = 0;
    g.life.lost[WATER_BUCKET as usize] = 1000;
    assert_eq!(decode(&encode(&g, 3)).unwrap_err(), Error::Invalid);
}
