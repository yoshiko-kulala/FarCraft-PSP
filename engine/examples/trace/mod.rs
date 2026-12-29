pub fn print_world(g: &farcraft::play::Game) {
    let bytes = farcraft::crew::shared_state(g);
    let mut line = String::with_capacity(bytes.len() * 2);
    use std::fmt::Write;
    for b in bytes {
        write!(line, "{b:02x}").unwrap();
    }
    println!("WORLD {} {line}", g.ticks);
}
