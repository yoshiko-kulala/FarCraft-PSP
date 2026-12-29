//! Four seats face different points of a single wall. All changes must
//! come from normal controller input processed by the authoritative host.
mod trace;
use farcraft::{
    crew::{Client, Host, SEATS},
    input::{Input, DOWN, L, R, RIGHT},
    play::Game,
    save,
    simulation::Mode,
    terrain::Terrain,
};

fn wall() -> Game {
    let mut g = Game::new(Terrain::classic(7));
    g.player.switch(Mode::Fly);
    g.player.pos = [6.5, 80., 9.5];
    g.player.yaw = 0.;
    g.player.pitch = 0.;
    for x in 5..=13 {
        for y in 80..=84 {
            let m = if x % 2 == 1 || y % 2 == 0 { 6 } else { 3 };
            assert!(g.modify([x, y, 4], m));
        }
    }
    g
}

const UNISON: [[u32; 3]; 4] = [[15, 40, 60]; 4];

fn controls(t: u32, [place, take, replace]: [u32; 3]) -> Input {
    let keys = if t == 6 {
        DOWN
    } else if t == place || t == replace {
        R
    } else if t == take {
        L
    } else if t == replace - 10 {
        RIGHT
    } else {
        0
    };
    Input {
        keys,
        ..Default::default()
    }
}

fn check(g: &Game, applied: [u32; 4]) {
    let cells = [[6, 81, 5], [8, 83, 5], [10, 83, 5], [12, 83, 5]];
    let mut edited = 45;
    for (p, count) in cells.into_iter().zip(applied) {
        let material = match count {
            1 => 10,
            3 => 1,
            _ => 0,
        };
        edited += usize::from(material != 0);
        assert_eq!(g.block(p), material, "at {p:?}");
    }
    assert_eq!(g.edits.0.len(), edited);
}

// Only the action timings are taken from the host trace. Each controller
// targets a different cell with the ordinary placement and removal buttons.
fn build(g: &mut Game, plan: [[u32; 3]; 4], samples: &[u32]) {
    let mut host = Host::default();
    let mut clients: [Client; SEATS] = Default::default();
    let mut views: Vec<_> = (0..SEATS).map(|_| Game::new(g.terrain)).collect();
    for [first, take, last] in plan {
        assert!(first > 8 && first + 12 < take && take + 12 < last && last < 5400);
    }
    let last = plan.iter().map(|row| row[2]).max().unwrap();
    let end = samples.last().copied().unwrap_or(90);
    assert!(end > last && end <= 5400);
    for tick in 1..=end {
        for (id, c) in clients.iter_mut().enumerate() {
            let pad = controls(tick, plan[id + 1]);
            let b = host.reply(g, id, &c.request(pad)).unwrap();
            assert!(c.accept(&mut views[id], &b).unwrap());
        }
        host.tick(g, controls(tick, plan[0]));
        let applied = plan.map(|row| row.iter().filter(|&&t| t <= tick).count() as u32);
        assert_eq!(host.building_counts(g), applied, "tick {tick}");
        check(g, applied);
        if samples.binary_search(&tick).is_ok() {
            trace::print_world(g);
        }
    }
    for view in views {
        assert_eq!(g.edits, view.edits);
    }
    println!("Four seats applied three edits each");
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let mut g = wall();
    match args.get(1).map(String::as_str) {
        Some("--world-trace") => {
            let mut plan = UNISON;
            for (row, raw) in plan.iter_mut().zip(&args[2..6]) {
                let fields: Vec<u32> = raw.split(',').map(|n| n.parse().unwrap()).collect();
                *row = fields.try_into().unwrap();
            }
            let samples: Vec<u32> = args[6..].iter().map(|t| t.parse().unwrap()).collect();
            build(&mut g, plan, &samples);
        }
        Some(file) => std::fs::write(file, save::encode(&g, 1)).unwrap(),
        None => build(&mut g, UNISON, &[]),
    }
}

#[test]
fn simultaneous_build_remove_and_replace() {
    build(&mut wall(), UNISON, &[]);
    build(
        &mut wall(),
        [[15, 40, 60], [16, 44, 63], [17, 44, 62], [17, 41, 61]],
        &[],
    );
}
