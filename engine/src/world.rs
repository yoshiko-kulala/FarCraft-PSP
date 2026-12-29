//! Fixed stratified hill with a through arch. Also exercises material boundaries.
use crate::chunk::Section;

pub fn fixed() -> Section {
    let mut s = Section::default();
    s.fill(|x, y, z| {
        if [x, y, z].iter().any(|c| !(0..16).contains(c)) {
            return 0;
        }
        let d = (x - 7) * (x - 7) + (z - 7) * (z - 7);
        let h = if d < 10 {
            12
        } else if d < 19 {
            10
        } else if d < 30 {
            9
        } else if d < 42 {
            6
        } else if d < 60 {
            4
        } else {
            2
        };
        if y >= h || ((x - 7).abs() <= 1 && (3..=6).contains(&y)) {
            0
        } else if d >= 60 && y == 1 {
            5
        } else if y == h - 1 {
            if d >= 42 {
                4
            } else {
                1
            }
        } else if y % 4 == 1 {
            10
        } else {
            2
        }
    });
    s
}
