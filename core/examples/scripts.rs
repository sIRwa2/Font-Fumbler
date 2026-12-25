//! Writes the lists the UI reads: the scripts the app knows (code, name,
//! sample text) as scripts.js and the Unicode blocks as blocks.js. Run after
//! changing core/src/scripts.rs or core/src/blocks.rs:
//!   cargo run -p ff-core --example scripts -- ui
fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("the folder to write to, e.g. ui"));
    let made = "Written by `cargo run -p ff-core --example scripts -- ui`";
    let mut out = format!(
        "/* Every script Font Fumbler can tell a font covers: code, then [name, sample\n   text]. An empty sample means the app's own sample text.\n   {made} from\n   core/src/scripts.rs. Do not edit by hand. */\nwindow.SCRIPTS = {{\n"
    );
    for (code, name, sample) in ff_core::scripts::table() {
        out.push_str(&format!("  {code}: [{}, {}],\n", serde_json::to_string(&name).unwrap(), serde_json::to_string(&sample).unwrap()));
    }
    out.push_str("};\n");
    std::fs::write(dir.join("scripts.js"), out).expect("could not write scripts.js");

    let mut out = format!("/* Every Unicode block: [first, last, name]. They group the glyph overview\n   and are what the Unicode blocks filter lists.\n   {made} from\n   core/src/blocks.rs. Do not edit by hand. */\nwindow.UNICODE_BLOCKS = [\n");
    for b in ff_core::blocks::all() {
        out.push_str(&format!("[0x{:X},0x{:X},{}],\n", b.start, b.end, serde_json::to_string(b.name).unwrap()));
    }
    out.push_str("];\n");
    std::fs::write(dir.join("blocks.js"), out).expect("could not write blocks.js");
}
