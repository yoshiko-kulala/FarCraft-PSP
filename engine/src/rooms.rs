//! Bounded discovery for ad hoc islands. Addresses stay local to the session.
//! The short room number is a visual aid only. The transport address identifies a host.
use crate::crew::SEATS;
use alloc::vec::Vec;

pub type Address = [u8; 6];
pub const BEACON: &[u8] = b"FCN1 ISLE";
pub const QUERY: &[u8] = b"FCN1 FIND";
pub const TIMEOUT_US: u32 = 3_000_000;
const MAX_ROOMS: usize = 4;

#[derive(Clone, Copy, Debug)]
pub struct Room {
    pub address: Address,
    pub number: u16,
    pub players: u8,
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

#[derive(Default)]
pub struct Lobby {
    rooms: Vec<Room>,
    selected: usize,
}
impl Lobby {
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
        let Some(body) = packet.strip_prefix(BEACON) else {
            return false;
        };
        let (number, players) = match body {
            [] => (0, 0),
            &[a, b, n] if n > 0 && n as usize <= SEATS + 1 => {
                let number = u16::from_le_bytes([a, b]);
                if !(1000..=9999).contains(&number) {
                    return false;
                }
                (number, n)
            }
            _ => return false,
        };
        if let Some(room) = self.rooms.iter_mut().find(|r| r.address == address) {
            room.seen = now;
            if number != 0 {
                room.number = number;
                room.players = players;
            }
        } else if self.rooms.len() < MAX_ROOMS {
            self.rooms.push(Room {
                address,
                number,
                players,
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
