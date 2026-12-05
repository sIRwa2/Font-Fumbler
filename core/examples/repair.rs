//! Writes the repaired copy the preview would use, to inspect it:
//!   cargo run -p ff-core --release --example repair -- <font file> <output file>
fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let (src, out) = (args.next().expect("font file"), args.next().expect("output file"));
    let font = ff_core::formats::read(std::path::Path::new(&src))?;
    let face = ff_core::meta::extract_face(&font.data, 0).ok_or_else(|| anyhow::anyhow!("no face"))?;
    let fixed = ff_core::meta::repair_cmap(&face).ok_or_else(|| anyhow::anyhow!("could not be repaired"))?;
    std::fs::write(&out, fixed)?;
    println!("wrote {out}");
    Ok(())
}
