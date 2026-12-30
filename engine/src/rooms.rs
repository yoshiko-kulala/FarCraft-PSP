//! Bounded discovery for ad hoc islands. Addresses stay local to the session.
//! The short room number is a visual aid only. The transport address identifies a host.
use crate::crew::SEATS;
use alloc::vec::Vec;

pub type Address = [u8; 6];
pub const BEACON: &[u8] = b"FCN1 ISLE";
pub const TEAM_BEACON: &[u8] = b"FCT1 ISLE";
pub const TEAM_QUERY: &[u8] = b"FCT1 FIND";
pub const QUERY: &[u8] = b"FCN1 FIND";
pub const TIMEOUT_US: u32 = 3_000_000;
const MAX_ROOMS: usize = 4;

#[derive(Clone, Copy, Debug)]
pub struct Room {
    pub address: Address,
    pub number: u16,
    pub players: u8,
    pub packed: bool,
    pub bounds: bool,
    pub mining: bool,
    seen: u32,
}
impl Room {
    pub fn full(&self) -> bool {
        self.players as usize > SEATS
    }
}
pub fn details(number: u16, players: usize) -> [u8; 12] {
    let mut packet = [0; 12];
    packet[..9].copy_from_slice(BEACON);
    packet[9..11].copy_from_slice(&number.to_le_bytes());
    packet[11] = players as u8;
    packet
}

pub fn team_details(number: u16, players: usize) -> [u8; 12] {
    let mut packet = details(number, players);
    packet[..9].copy_from_slice(TEAM_BEACON);
    packet
}

// Send this only alongside the original unicast reply. Older guests
// ignore longer beacons and can still display the 12-byte room details.
pub fn packed_details(number: u16, players: usize) -> [u8; 13] {
    let mut bytes = [0; 13];
    bytes[..12].copy_from_slice(&details(number, players));
    bytes[12] = 2;
    bytes
}

// Send alongside the original twelve-byte details. A legacy guest can
// ignore this packet without losing the room name or occupancy.
pub fn body_details(details: [u8; 12]) -> [u8; 13] {
    let mut b = [0; 13];
    b[..12].copy_from_slice(&details);
    b[12] = 3;
    b
}

// Team only. Send before the older bounds and room details so a new
// guest can choose the progress layout without excluding older guests.
pub fn mining_details(number: u16, players: usize) -> [u8; 13] {
    let mut packet = body_details(team_details(number, players));
    packet[12] = 4;
    packet
}

#[derive(Default)]
pub struct Lobby {
    team: bool,
    rooms: Vec<Room>,
    selected: usize,
}
impl Lobby {
    pub fn team() -> Self {
        Self {
            team: true,
            ..Self::default()
        }
    }
    pub fn shared_pack(&self) -> bool {
        self.team
    }
    pub fn entries(&self) -> &[Room] {
        &self.rooms
    }
    pub fn current(&self) -> Option<&Room> {
        self.rooms.get(self.selected)
    }
    pub fn index(&self) -> usize {
        self.selected
    }
    pub fn cycle(&mut self, forward: bool) {
        let n = self.rooms.len();
        if n != 0 {
            self.selected = (self.selected + if forward { 1 } else { n - 1 }) % n;
        }
    }
    // Keep the same endpoint selected when a different entry times out.
    // Return true if a selection disappeared. Do not join its replacement on
    // the same button press.
    pub fn expire(&mut self, now: u32) -> bool {
        let previous = self.current().map(|r| r.address);
        self.rooms
            .retain(|r| now.wrapping_sub(r.seen) <= TIMEOUT_US);
        let kept = self.rooms.iter().position(|r| Some(r.address) == previous);
        self.selected = kept.unwrap_or_default();
        previous.is_some() && kept.is_none()
    }
    pub fn observe(&mut self, now: u32, address: Address, packet: &[u8]) -> bool {
        let beacon = if self.team { TEAM_BEACON } else { BEACON };
        let Some(body) = packet.strip_prefix(beacon) else {
            return false;
        };
        let (number, players) = match body {
            [] => (0, 0),
            &[a, b, n] | &[a, b, n, 2..=4] if n > 0 && n as usize <= SEATS + 1 => {
                if (self.team && body.get(3) == Some(&2)) || (!self.team && body.get(3) == Some(&4))
                {
                    return false;
                }
                let number = u16::from_le_bytes([a, b]);
                if !(1000..=9999).contains(&number) {
                    return false;
                }
                (number, n)
            }
            _ => return false,
        };
        let packed = body.get(3) == Some(&2);
        let mining = body.get(3) == Some(&4);
        let bounds = mining || body.get(3) == Some(&3);
        if let Some(room) = self.rooms.iter_mut().find(|r| r.address == address) {
            room.seen = now;
            if number != 0 {
                room.packed = packed || (room.number == number && room.packed);
                room.bounds = bounds || (room.number == number && room.bounds);
                room.mining = mining || (room.number == number && room.mining);
                room.number = number;
                room.players = players;
            }
        } else if self.rooms.len() < MAX_ROOMS {
            self.rooms.push(Room {
                address,
                number,
                players,
                packed,
                bounds,
                mining,
                seen: now,
            });
        } else {
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mining_advertisement_is_scoped_to_the_selected_team_and_rechecked() {
        let mut lobby = Lobby::team();
        let address = [1; 6];
        let details = mining_details(1313, 2);
        assert!(lobby.observe(1, address, &details));
        assert!(lobby.observe(2, address, &body_details(team_details(1313, 2))));
        assert!(lobby.observe(3, address, &team_details(1313, 2)));
        assert!(lobby.current().unwrap().mining);
        assert!(lobby.current().unwrap().bounds);
        assert!(lobby.observe(4, address, &team_details(1414, 2)));
        assert!(!lobby.current().unwrap().mining);
        let mut check = Recheck::default();
        let selected = Some(address);
        assert_eq!(
            check.observe(5, selected, address, TEAM_BEACON, true),
            Notice::Query
        );
        assert_eq!(
            check.observe(6, selected, [2; 6], &details, true),
            Notice::Ignore
        );
        assert_eq!(
            check.observe(7, selected, address, &details, true),
            Notice::Mining
        );
        assert!(check.fallback(TIMEOUT_US).is_none());
    }

    #[test]
    fn optional_bounds_survive_legacy_details_but_not_a_new_island() {
        for team in [false, true] {
            let mut lobby = if team {
                Lobby::team()
            } else {
                Lobby::default()
            };
            let make = if team { team_details } else { details };
            let address = [12; 6];
            let old = make(1234, 2);
            assert!(lobby.observe(1, address, &old));
            assert!(!lobby.current().unwrap().bounds);
            assert!(lobby.observe(2, address, &body_details(old)));
            assert!(lobby.observe(3, address, &old));
            let room = lobby.current().unwrap();
            assert!(room.bounds && !room.packed);
            let mut invalid = body_details(old);
            invalid[12] = if team { 5 } else { 4 };
            assert!(!lobby.observe(4, address, &invalid));
            assert!(lobby.observe(5, address, &make(1235, 1)));
            assert!(!lobby.current().unwrap().bounds);
        }
    }
    #[test]
    fn team_islands_do_not_mix_modes_or_negotiate_packing() {
        let mut lobby = Lobby::team();
        let address = [3; 6];
        assert!(!lobby.observe(1, address, BEACON));
        assert!(!lobby.observe(1, address, &packed_details(1001, 2)));
        assert!(lobby.observe(1, address, TEAM_BEACON));
        let msg = team_details(1001, 3);
        assert!(!Lobby::default().observe(1, address, &msg));
        assert!(lobby.observe(2, address, &msg));
        let mut ext = msg.to_vec();
        ext.push(2);
        assert!(!lobby.observe(3, address, &ext));
        assert_eq!(lobby.current().unwrap().players, 3);
        assert!(!lobby.current().unwrap().packed);
    }

    #[test]
    fn discovery_is_bounded_and_keeps_the_selected_host_across_wrap() {
        let mut b = Lobby::default();
        let t = u32::MAX - 50;
        for id in 1..=4 {
            assert!(b.observe(t, [id; 6], &details(1300, 1)));
        }
        assert!(!b.observe(t, [5; 6], BEACON));
        b.cycle(false);
        assert_eq!(b.index(), 3);
        b.cycle(true);
        b.cycle(true);
        assert_eq!(b.current().unwrap().address, [2; 6]);
        b.observe(41, [2; 6], &details(1300, 4));
        b.observe(42, [2; 6], BEACON);
        assert!(b.current().unwrap().full());
        b.observe(100, [4; 6], BEACON);
        assert!(!b.expire(TIMEOUT_US));
        assert_eq!(b.index(), 0);
        assert_eq!(b.current().unwrap().address, [2; 6]);
        assert!(b.expire(TIMEOUT_US + 43));
        assert_eq!(b.current().unwrap().address, [4; 6]);
        assert!(b.expire(TIMEOUT_US + 101));
        b.cycle(false);
        assert!(b.current().is_none());
    }

    #[test]
    fn capability_is_per_room_and_survives_reordered_legacy_beacons() {
        let mut b = Lobby::default();
        let first = [1; 6];
        let second = [2; 6];
        assert!(b.observe(0, first, &details(2000, 1)));
        assert!(!b.current().unwrap().packed);
        assert!(b.observe(1, first, &packed_details(2000, 1)));
        assert!(b.observe(2, second, &details(2000, 1)));
        assert!(b.observe(3, first, BEACON));
        assert!(b.observe(4, first, &details(2000, 4)));
        assert!(b.current().unwrap().packed && b.current().unwrap().full());
        assert!(!b.entries()[1].packed);
        assert!(b.observe(5, first, &details(3000, 1)));
        assert!(!b.current().unwrap().packed);
        let mut bad = packed_details(3000, 1);
        bad[12] = 4;
        assert!(!b.observe(6, first, &bad));
        assert!(!b.observe(7, first, &packed_details(3000, 5)));
        assert!(!b.current().unwrap().packed);
        assert!(b.observe(8, first, &packed_details(3000, 1)));
        assert!(b.expire(9 + TIMEOUT_US));
        assert!(b.observe(10 + TIMEOUT_US, first, &details(3000, 1)));
        assert!(!b.current().unwrap().packed);
    }

    #[test]
    fn accept_legacy_beacons_but_never_truncated_or_invalid_details() {
        let mut b = Lobby::default();
        let address = [1; 6];
        assert!(b.observe(1, address, BEACON));
        assert_eq!(b.current().unwrap().number, 0);
        for bad in [
            &details(1234, 1)[..11],
            &details(999, 1),
            &details(10000, 1),
            &details(1234, 0),
            &details(1234, 5),
            QUERY,
        ] {
            assert!(!b.observe(12, address, bad));
        }
        assert!(b.expire(TIMEOUT_US + 2));
    }
}

// The same address can reopen the room with a different version. Ask it
// once, then resume in the base format if no extension arrives. Broadcast
// repeats must not postpone the deadline or refresh the last snapshot.
const RECHECK_US: u32 = 150_000;
#[derive(Default)]
pub struct Recheck(Option<(Address, u32)>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    Ignore,
    Query,
    Bounds,
    Mining,
}

impl Recheck {
    pub fn observe(
        &mut self,
        now: u32,
        preferred: Option<Address>,
        sender: Address,
        packet: &[u8],
        team: bool,
    ) -> Notice {
        if preferred != Some(sender) {
            return Notice::Ignore;
        }
        let beacon = if team { TEAM_BEACON } else { BEACON };
        match self.0 {
            None if packet == beacon => {
                self.0 = Some((sender, now));
                Notice::Query
            }
            Some((address, start))
                if sender == address
                    && now.wrapping_sub(start) < RECHECK_US
                    && packet.len() == 13 =>
            {
                let mut fresh = if team {
                    Lobby::team()
                } else {
                    Lobby::default()
                };
                fresh.observe(now, sender, packet);
                if let Some(room) = fresh.current().filter(|r| r.bounds) {
                    self.0 = None;
                    return if room.mining {
                        Notice::Mining
                    } else {
                        Notice::Bounds
                    };
                }
                Notice::Ignore
            }
            _ => Notice::Ignore,
        }
    }

    pub fn fallback(&mut self, now: u32) -> Option<Address> {
        let (address, start) = self.0?;
        if now.wrapping_sub(start) < RECHECK_US {
            return None;
        }
        self.0 = None;
        Some(address)
    }
}

#[cfg(test)]
mod renewal {
    use super::*;
    #[test]
    fn only_the_returning_host_can_renew_after_an_unconfirmed_gap() {
        let addr = [17; 6];
        let other = [27; 6];
        let now = u32::MAX - 70000;
        for team in [false, true] {
            let (beacon, info, wrong) = if team {
                (TEAM_BEACON, team_details(1234, 2), details(1234, 2))
            } else {
                (BEACON, details(1234, 2), team_details(1234, 2))
            };
            let mut r = Recheck::default();
            let observe =
                |r: &mut Recheck, sender, p: &[u8]| r.observe(now, Some(addr), sender, p, team);
            assert_eq!(observe(&mut r, addr, &body_details(info)), Notice::Ignore);
            assert_eq!(observe(&mut r, other, beacon), Notice::Ignore);
            assert_eq!(observe(&mut r, addr, beacon), Notice::Query);
            for (sender, p) in [
                (addr, beacon),
                (addr, &info[..]),
                (addr, &body_details(wrong)[..]),
                (addr, &packed_details(1234, 2)[..]),
                (other, &body_details(info)[..]),
            ] {
                assert_eq!(observe(&mut r, sender, p), Notice::Ignore);
            }
            let later = now.wrapping_add(RECHECK_US - 1);
            assert_eq!(r.fallback(later), None);
            assert_eq!(
                r.observe(later, Some(addr), addr, &body_details(info), team),
                Notice::Bounds
            );
            assert_eq!(r.fallback(later + 1), None);
        }
    }
    #[test]
    fn duplicate_beacons_do_not_postpone_legacy_fallback() {
        let addr = [13; 6];
        let start = u32::MAX - 10;
        let late = start.wrapping_add(RECHECK_US);
        let mut r = Recheck::default();
        assert_eq!(
            r.observe(start, Some(addr), addr, BEACON, false),
            Notice::Query
        );
        assert_eq!(
            r.observe(late - 1, Some(addr), addr, BEACON, false),
            Notice::Ignore
        );
        assert_eq!(
            r.observe(
                late,
                Some(addr),
                addr,
                &body_details(details(1234, 2)),
                false
            ),
            Notice::Ignore
        );
        assert_eq!(r.fallback(late), Some(addr));
        assert_eq!(r.fallback(late + 1), None);
        assert_eq!(
            r.observe(
                late + 2,
                Some(addr),
                addr,
                &body_details(details(1234, 2)),
                false
            ),
            Notice::Ignore
        );
    }
}
