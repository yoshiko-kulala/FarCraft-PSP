//! Reach a low shelter from a lower walkway. The side of CAMP stays
//! targetable even when a soil block covers the top. Also check the
//! second block of headroom in a shelter built during first_gear.
use farcraft::{input::*, life::CAMP, play::Game, save, terrain::Terrain};

const HOME: [i32; 3] = [12, 80, 8];
const OTHER: [i32; 3] = [8, 80, 8];
const COVER: [i32; 3] = [8, 81, 8];

fn setup(registered: bool) -> Vec<u8> {
    let mut g = Game::new(Terrain::islands(7));
    g.player.pos = [8.5, 79., 10.5];
    g.player.grounded = true;
    g.player.pitch = 0.;
    g.bag.creative = false;
    g.building = true;
    for x in 6..=13 {
        for z in 7..=12 {
            assert!(g.modify([x, 78, z], 3));
        }
    }
    for [x, y, z] in [HOME, OTHER] {
        assert!(g.modify([x, y - 1, z], 3));
        assert!(g.modify([x, y, z], CAMP));
        assert!(g.modify([x, y + 3, z], 6));
    }
    assert!(g.interact(if registered { OTHER } else { HOME }));
    assert!(g.modify(COVER, 2));
    save::encode(&g, 1)
}

fn play(data: &[u8], registered: bool, ticks: u32) -> Vec<u8> {
    let mut g = Game::new(Terrain::islands(7));
    let state = save::decode(data).unwrap();
    let seq = state.sequence;
    state.restore(&mut g);
    assert!(save::encode(&g, seq) == data);
    assert_eq!(g.block(COVER), 2);
    let before = if registered { OTHER } else { HOME };
    assert_eq!(g.life.home, before);
    assert!(ticks.abs_diff(if seq == 1 { 120 } else { 216 }) <= 4);
    let hold = |g: &mut Game, keys, n| {
        for _ in 0..n {
            g.tick(Input {
                keys,
                ..Input::default()
            });
        }
    };
    let end = g.ticks + ticks;
    hold(&mut g, START, 1);
    hold(&mut g, 0, 60);
    assert_eq!(g.hit.unwrap().cell, OTHER);
    if seq == 2 {
        hold(&mut g, TRIANGLE, 12);
        hold(&mut g, 0, 12);
        assert_eq!(g.hit.unwrap().cell, COVER);
        hold(&mut g, L, 15);
        hold(&mut g, 0, 9);
        assert_eq!(g.block(COVER), 0);
        assert_eq!(g.bag.count(2), 1);
        hold(&mut g, CROSS, 12);
        hold(&mut g, 0, 24);
        assert_eq!(g.hit.unwrap().cell, OTHER);
        assert_eq!(g.life.home, before);
    }
    hold(&mut g, UP, 6);
    let rest = end - g.ticks;
    hold(&mut g, 0, rest);
    assert_eq!(g.life.home, if seq == 1 { before } else { OTHER });
    assert_eq!(g.ticks, end);
    let bytes = save::encode(&g, seq + 1);
    save::decode(&bytes).unwrap().restore(&mut g);
    assert!(save::encode(&g, seq + 1) == bytes);
    println!(
        "shelter {} ticks, home {:?}, {} bytes",
        g.ticks,
        g.life.home,
        bytes.len()
    );
    // Independently check the next death from this exact save on the host.
    // The PPSSPP controller replay stops at the save and does not inject damage.
    hold(&mut g, START, 1);
    g.hurt(20);
    hold(&mut g, 0, 6);
    assert_eq!((g.life.deaths, g.life.hp), (1, 20));
    let feet = g.player.xyz();
    if seq == 2 {
        assert_eq!(feet, COVER);
    } else if registered {
        assert_ne!(feet, COVER);
        assert_eq!(g.block(feet), 0);
        assert_eq!(g.block([feet[0], feet[1] + 1, feet[2]]), 0);
    } else {
        assert_eq!(feet, [12, 81, 8]);
    }
    println!("PC respawn {feet:?}");
    bytes
}

fn island(data: &[u8], ticks: u32) -> Vec<u8> {
    use farcraft::play::CampStatus;
    let mut g = Game::new(Terrain::islands(7));
    let saved = save::decode(data).unwrap();
    let seq = saved.sequence;
    saved.restore(&mut g);
    assert_eq!(g.terrain, Terrain::islands(8111));
    assert!(save::encode(&g, seq) == data);
    assert_eq!(g.life.home, [8, 30, 5]);
    assert_eq!(g.player.xyz(), [8, 30, 8]);
    assert!(!g.bag.creative && g.building);
    let head = [8, 32, 5];
    let start = g.ticks;
    assert!((1..=2).contains(&seq));
    assert!(ticks.abs_diff(if seq == 1 { 216 } else { 180 }) <= 4);
    let mut hold = |keys, n| {
        for _ in 0..n {
            g.tick(Input {
                keys,
                ..Input::default()
            });
        }
    };
    hold(START, 1);
    if seq == 1 {
        // Keep button runs and release gaps aligned to the replay.
        hold(0, 60);
        hold(LEFT, 6);
        hold(0, 12);
        hold(LEFT, 6);
        hold(0, 12);
        hold(TRIANGLE, 9);
        hold(0, 15);
        hold(R, 6);
        hold(0, 18);
        hold(CROSS, 14);
        hold(0, 22);
        hold(UP, 6);
    } else {
        hold(0, 60);
        hold(TRIANGLE, 14);
        hold(0, 16);
        hold(L, 6);
        hold(0, 18);
        hold(CROSS, 14);
    }
    while g.ticks < start + ticks {
        g.tick(Input::default());
    }
    assert_eq!(g.ticks, start + ticks);
    assert_eq!(g.block([8, 33, 5]), 6);
    assert_eq!(g.block([8, 31, 5]), 0);
    assert_eq!(g.life.home, [8, 30, 5]);
    let expected = if seq == 1 {
        assert_eq!((g.block(head), g.bag.count(11), g.life.wear), (11, 3, 55));
        CampStatus::HomeBlocked
    } else {
        assert_eq!((g.block(head), g.bag.count(11), g.life.wear), (0, 4, 54));
        CampStatus::Registered
    };
    assert_eq!(g.camp_status(), Some(expected));
    let data = save::encode(&g, seq + 1);
    save::decode(&data).unwrap().restore(&mut g);
    assert!(save::encode(&g, seq + 1) == data);
    println!(
        "island 8111 {expected:?}, {} ticks, {} bytes",
        g.ticks,
        data.len()
    );
    // Check where this save would put the player after a lethal hit.
    // Keep this separate from the recorded sequence, including its armor.
    g.tick(Input {
        keys: START,
        ..Input::default()
    });
    g.hurt(40);
    for _ in 0..6 {
        g.tick(Input::default());
    }
    assert_eq!((g.life.deaths, g.life.hp), (1, 20));
    let [x, y, z] = g.player.xyz();
    assert_eq!([x, y, z] == [8, 31, 5], seq == 2);
    assert_eq!(g.block([x, y, z]), 0);
    assert_eq!(g.block([x, y + 1, z]), 0);
    println!("PC respawn {:?}", g.player.xyz());
    data
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let case = args[1].as_str();
    assert!(matches!(case, "set" | "other" | "island"));
    let registered = case == "set";
    if args.len() == 3 {
        assert_ne!(case, "island");
        std::fs::write(&args[2], setup(registered)).unwrap();
        return;
    }
    let before = std::fs::read(&args[2]).unwrap();
    let next = std::fs::read(&args[3]).unwrap();
    let state = save::decode(&next).unwrap();
    println!(
        "recorded after {} ticks home {:?} pitch {}",
        state.ticks, state.life.home, state.player.pitch
    );
    let elapsed = state.ticks - save::decode(&before).unwrap().ticks;
    let bytes = if case == "island" {
        island(&before, elapsed)
    } else {
        play(&before, registered, elapsed)
    };
    assert!(
        next == bytes,
        "first difference at {:?}",
        bytes.iter().zip(&next).position(|(x, y)| x != y)
    );
}

#[test]
fn keep_the_previous_home_until_the_new_one_is_clear() {
    for registered in [true, false] {
        let data = setup(registered);
        let pending = play(&data, registered, 120);
        play(&pending, registered, 216);
    }
}
