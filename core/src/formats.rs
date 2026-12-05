//! Everything else in the app works on plain TrueType/OpenType data. This
//! turns the other formats it accepts into that:
//!
//! - WOFF and WOFF2 are compressed wrappers around a normal font; they are
//!   simply unpacked.
//! - BDF is a bitmap format no browser can draw. It is converted to an
//!   outline font in which every pixel is a small square.
//!
//! The file on disk is never changed.

use anyhow::Result;

pub struct Opened {
    /// Plain sfnt data (or a .ttc collection).
    pub data: Vec<u8>,
    /// What the file was, for display. Empty for plain font files.
    pub source: String,
}

pub fn open(raw: Vec<u8>) -> Result<Opened> {
    if raw.starts_with(b"wOF2") {
        let data = wuff::decompress_woff2(&raw).map_err(|e| anyhow::anyhow!("not a readable WOFF2 file: {e:?}"))?;
        Ok(Opened { data, source: "WOFF2 web font".into() })
    } else if raw.starts_with(b"wOFF") {
        let data = wuff::decompress_woff1(&raw).map_err(|e| anyhow::anyhow!("not a readable WOFF file: {e:?}"))?;
        Ok(Opened { data, source: "WOFF web font".into() })
    } else if raw.starts_with(b"STARTFONT") {
        let (data, px) = crate::bdf::to_sfnt(&raw)?;
        Ok(Opened { data, source: format!("BDF bitmap font, {px} px, shown as outlines") })
    } else {
        Ok(Opened { data: raw, source: String::new() })
    }
}

pub fn read(path: &std::path::Path) -> Result<Opened> {
    open(std::fs::read(path).map_err(|e| anyhow::anyhow!("Could not read {}: {e}", path.display()))?)
}
