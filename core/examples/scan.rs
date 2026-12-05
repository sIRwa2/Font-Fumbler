//! Try the scanner without the app:
//!   cargo run -p ff-core --release --example scan -- "\\server\share\Fonts"
use ff_core::{scan, Library};
use std::path::Path;

fn main() -> anyhow::Result<()> {
    let root = std::env::args().nth(1).expect("usage: scan <folder> [index.db]");
    let db = std::env::args().nth(2).unwrap_or_else(|| "font-index-test.db".into());
    let lib = Library::open(Path::new(&db))?;
    let id = lib.add_folder(&root)?;
    let t = std::time::Instant::now();
    let sum = scan::scan_folder(Path::new(&db), id, Path::new(&root), &|p| {
        eprint!("\r{} {}/{}      ", p.phase, p.done, p.total);
    })?;
    eprintln!("\n{:?} in {:.1?}", sum, t.elapsed());
    let fams = lib.families()?;
    let mut cats = std::collections::BTreeMap::new();
    for f in &fams {
        *cats.entry(f.category.clone()).or_insert(0) += 1;
    }
    println!("{} families, {} faces", fams.len(), fams.iter().map(|f| f.faces.len()).sum::<usize>());
    println!("{cats:?}");
    for f in fams.iter().take(15) {
        let lo = f.faces.iter().map(|x| x.wght_min).min().unwrap_or(0);
        let hi = f.faces.iter().map(|x| x.wght_max).max().unwrap_or(0);
        println!("  {:32} {:12} {:3} faces  weights {lo}-{hi}", f.name, f.category, f.faces.len());
    }
    Ok(())
}
