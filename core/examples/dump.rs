//! Prints how the index would list a folder's families and styles:
//!   cargo run -p ff-core --release --example dump -- <index.db>
fn main() -> anyhow::Result<()> {
    let db = std::env::args().nth(1).expect("usage: dump <index.db>");
    for f in ff_core::Library::open(std::path::Path::new(&db))?.families()? {
        let styles: Vec<String> = f.faces.iter().map(|x| format!("{} {}{}", x.subfamily, x.weight, if x.italic { " (italic)" } else { "" })).collect();
        println!("{} [{}]: {}", f.name, f.category, styles.join(", "));
    }
    Ok(())
}
