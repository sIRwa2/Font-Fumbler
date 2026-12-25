//! Prints the health checks for font files:
//!   cargo run -p ff-core --release --example check -- <font file>...
fn main() {
    for p in std::env::args().skip(1) {
        let font = match ff_core::formats::read(std::path::Path::new(&p)) {
            Ok(f) => f,
            Err(e) => { println!("{p}: unreadable ({e})"); continue; }
        };
        match ff_core::meta::read_details(&font.data, 0, &font.source) {
            Ok(d) => {
                println!("{p}: {}", if d.checks.is_empty() { "looks fine" } else { "" });
                for c in &d.checks {
                    println!("  [{}] {}", c.level, c.text);
                }
                println!("  monospaced: {}", d.mono_text);
                println!("  scripts: {}", d.scripts.iter().map(|s| if s.total > 0 { format!("{} {}/{}", s.name, s.count, s.total) } else { s.name.clone() }).collect::<Vec<_>>().join(", "));
            }
            Err(e) => println!("{p}: unreadable ({e})"),
        }
    }
}
