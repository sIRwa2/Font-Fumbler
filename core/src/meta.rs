//! Reads everything we show about a font straight out of the font file.

use serde::Serialize;
use std::borrow::Cow;
use ttf_parser::{name_id, Face, PlatformId, Tag};

#[derive(Debug, Clone, Serialize)]
pub struct FaceMeta {
    pub index: u32,
    pub family: String,
    pub subfamily: String,
    pub full_name: String,
    pub postscript: String,
    pub weight: u16,
    pub width: u16,
    pub italic: bool,
    pub mono: bool,
    pub variable: bool,
    pub wght_min: u16,
    pub wght_max: u16,
    pub ital_axis: bool,
    pub slnt_min: f32,
    pub category: String,
    /// Which health checks this face trips: the `bit`s of its `Check`s.
    pub health: u32,
    /// The scripts it covers, as their codes with spaces between, the one
    /// it is mainly made for first. See `scripts`.
    pub scripts: String,
    /// The Unicode blocks it covers, as `blocks::to_text` writes them.
    pub blocks: String,
    /// Who made it, for telling apart unrelated fonts that share a family
    /// name: a display name, a tab, then the telling words of its copyright,
    /// maker and designer texts. See `group`.
    pub origin: String,
}

const ORIGIN_NOISE: [&str; 52] = [
    "copyright", "copr", "all", "rights", "reserved", "the", "and", "inc", "ltd", "llc", "gmbh", "plc", "typeface", "font", "fonts",
    "data", "corporation", "corp", "company", "trademark", "registered", "version", "with", "for", "from", "type", "this", "software",
    "license", "licensed", "under", "open", "sil", "ofl", "http", "https", "www", "com", "org", "net", "created", "design", "designed",
    "foundry", "project", "authors", "reserved.", "name", "names", "are", "its", "may",
];

fn origin_of(face: &Face) -> String {
    let texts: Vec<String> = [name_id::COPYRIGHT_NOTICE, name_id::MANUFACTURER, name_id::DESIGNER].iter().filter_map(|id| name(face, *id)).collect();
    let mut words: Vec<String> = texts
        .join(" ")
        .to_lowercase()
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| w.chars().count() >= 3 && !ORIGIN_NOISE.contains(w))
        .map(str::to_string)
        .collect();
    words.sort();
    words.dedup();
    words.truncate(16);
    let maker = name(face, name_id::MANUFACTURER).or_else(|| name(face, name_id::DESIGNER)).unwrap_or_default();
    let maker: String = maker.split([',', ';', '(', '\n']).next().unwrap_or("").trim().chars().take(40).collect();
    format!("{maker}\t{}", words.join(" "))
}

#[derive(Debug, Clone, Serialize)]
pub struct Axis {
    pub tag: String,
    pub min: f32,
    pub def: f32,
    pub max: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct FaceDetails {
    /// (label, value) pairs from the name table, in display order.
    pub names: Vec<(String, String)>,
    pub format: String,
    pub units_per_em: u16,
    pub ascender: i16,
    pub descender: i16,
    pub cap_height: Option<i16>,
    pub x_height: Option<i16>,
    pub glyphs: u16,
    pub weight: u16,
    pub width: u16,
    pub italic: bool,
    pub mono: bool,
    /// The measured verdict in words, with the counts behind it.
    pub mono_text: String,
    pub panose: String,
    pub vendor: String,
    pub axes: Vec<Axis>,
    pub features: Vec<String>,
    /// Inclusive codepoint ranges the font maps to a glyph.
    pub ranges: Vec<(u32, u32)>,
    pub codepoints: u32,
    /// Things about this file that look wrong or worth knowing.
    pub checks: Vec<Check>,
    /// The scripts it covers, the one it is mainly made for first.
    pub scripts: Vec<crate::scripts::Cover>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    /// "warn" (worth a look) or "bad" (broken).
    pub level: &'static str,
    pub text: String,
    /// Identifies the kind of check; see the `health` constants.
    pub bit: u32,
}

/// Bits stored per face in the index. Those in `BAD` mean "broken" (red),
/// the rest "worth a check" (orange).
pub mod health {
    pub const DANGLING: u32 = 1;
    pub const NO_CHARS: u32 = 2;
    pub const ALPHABET: u32 = 4;
    pub const STYLE_IN_FAMILY: u32 = 8;
    pub const SYMBOL_STYLE: u32 = 16;
    pub const WEIGHT: u32 = 32;
    pub const WEB_KIT: u32 = 64;
    pub const NO_LICENSE: u32 = 128;
    pub const NO_EMBED: u32 = 256;
    /// Says it is monospaced, but its characters differ in width.
    pub const MONO_CLAIM_WRONG: u32 = 512;
    /// Is monospaced, but does not say so.
    pub const MONO_UNDECLARED: u32 = 1024;
    /// Has glyphs built from parts that are missing or broken.
    pub const COMPOSITE: u32 = 2048;
    pub const BAD: u32 = DANGLING | NO_CHARS | COMPOSITE;
}

/// Characters the font really has a glyph for, sorted.
/// Every (character, glyph) pair the font really has, sorted by character.
///
/// Old "symbol-encoded" fonts keep their characters in a private range
/// (U+F020 to U+F0FF) instead of at their real positions. Windows quietly
/// maps typed text onto that range, so those fonts work there. For them the
/// characters are listed both where they are and at the position you would
/// type (U+F041 also as U+0041, "A").
fn char_map(face: &Face) -> Vec<(u32, u16)> {
    let n = face.number_of_glyphs();
    let mut map: Vec<(u32, u16)> = Vec::new();
    let Some(cmap) = face.tables().cmap else { return map };
    for st in cmap.subtables {
        if st.is_unicode() {
            st.codepoints(|cp| {
                if let Some(g) = st.glyph_index(cp) {
                    if g.0 != 0 && g.0 < n && cp <= 0x10FFFF {
                        map.push((cp, g.0));
                    }
                }
            });
        }
    }
    if map.is_empty() {
        for st in cmap.subtables {
            if st.platform_id == PlatformId::Windows && st.encoding_id == 0 {
                st.codepoints(|cp| {
                    if let Some(g) = st.glyph_index(cp) {
                        if g.0 != 0 && g.0 < n {
                            map.push((cp, g.0));
                            if (0xF020..=0xF0FF).contains(&cp) {
                                map.push((cp - 0xF000, g.0));
                            }
                        }
                    }
                });
            }
        }
    }
    map.sort_unstable();
    map.dedup_by_key(|e| e.0);
    map
}

/// Characters whose cmap entry points at a glyph the font does not have.
/// Browsers refuse to load a font with even one of these.
fn dangling_cmap_entries(face: &Face) -> u32 {
    let n = face.number_of_glyphs();
    let mut bad = 0;
    if let Some(cmap) = face.tables().cmap {
        for st in cmap.subtables {
            if st.is_unicode() {
                let mut seen_last = false;
                st.codepoints(|cp| {
                    seen_last |= cp == 0xFFFF;
                    if st.glyph_index(cp).map_or(false, |g| g.0 >= n) {
                        bad += 1
                    }
                });
                // The table's closing entry (U+FFFF) is where font tools most
                // often leave a bad glyph number.
                if !seen_last && st.glyph_index(0xFFFF).map_or(false, |g| g.0 >= n) {
                    bad += 1;
                }
            }
        }
    }
    bad
}

/// Glyphs put together from other glyphs (an "é" from an "e" and an accent)
/// that cannot be drawn as meant: a part that is not in the font, a part
/// list that is cut short, or a glyph that ends up containing itself.
/// A mistake of the tool that made or converted the font, not a design.
fn broken_composites(face: &Face) -> Vec<u16> {
    let raw = face.raw_face();
    let table = |t: &[u8; 4]| raw.table(Tag::from_bytes(t));
    let (Some(glyf), Some(loca), Some(head)) = (table(b"glyf"), table(b"loca"), table(b"head")) else { return Vec::new() };
    broken_composites_in(glyf, loca, head.get(51).map_or(false, |b| *b != 0), face.number_of_glyphs())
}

fn broken_composites_in(glyf: &[u8], loca: &[u8], long: bool, n: u16) -> Vec<u16> {
    const FINE: u8 = 1;
    const BROKEN: u8 = 2;
    const NO_DATA: u8 = 3; // its outline lies outside the glyph table
    const BUSY: u8 = 4;
    let offset = |i: usize| -> Option<usize> {
        if long {
            loca.get(i * 4..i * 4 + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
        } else {
            loca.get(i * 2..i * 2 + 2).map(|b| u16::from_be_bytes([b[0], b[1]]) as usize * 2)
        }
    };
    let u16_at = |o: usize| u16::from_be_bytes([glyf[o], glyf[o + 1]]);
    let mut state = vec![0u8; n as usize];
    let mut parts: std::collections::HashMap<u16, Vec<u16>> = std::collections::HashMap::new();
    for g in 0..n {
        // A glyph the location table says nothing about is left alone.
        let (Some(start), Some(end)) = (offset(g as usize), offset(g as usize + 1)) else { state[g as usize] = FINE; continue };
        if end < start || end > glyf.len() {
            state[g as usize] = NO_DATA;
            continue;
        }
        if end - start < 10 || (u16_at(start) as i16) >= 0 {
            state[g as usize] = FINE; // empty, or an outline of its own
            continue;
        }
        let (mut pos, mut list, mut whole) = (start + 10, Vec::new(), false);
        while pos + 4 <= end {
            let flags = u16_at(pos);
            list.push(u16_at(pos + 2));
            pos += 4 + if flags & 0x0001 != 0 { 4 } else { 2 } + if flags & 0x0008 != 0 { 2 } else if flags & 0x0040 != 0 { 4 } else if flags & 0x0080 != 0 { 8 } else { 0 };
            if flags & 0x0020 == 0 {
                whole = pos <= end;
                break;
            }
        }
        if whole {
            parts.insert(g, list);
        } else {
            state[g as usize] = BROKEN;
        }
    }
    // Drawing engines give up on parts nested deeper than this.
    const DEPTH: u8 = 32;
    fn fine(g: u16, depth: u8, state: &mut [u8], parts: &std::collections::HashMap<u16, Vec<u16>>) -> bool {
        match state.get(g as usize) {
            None => return false, // no such glyph
            Some(&FINE) => return true,
            Some(&0) => {}
            Some(_) => return false, // broken, no data, or a loop back to a glyph being worked out
        }
        state[g as usize] = BUSY;
        let ok = depth < DEPTH && parts.get(&g).map_or(true, |list| list.iter().all(|&c| fine(c, depth + 1, state, parts)));
        state[g as usize] = if ok { FINE } else { BROKEN };
        ok
    }
    for g in 0..n {
        fine(g, 0, &mut state, &parts);
    }
    (0..n).filter(|&g| state[g as usize] == BROKEN).collect()
}

/// The scripts a font covers; see `scripts::detect`.
fn scripts_of(face: &Face, map: &[(u32, u16)]) -> Vec<crate::scripts::Cover> {
    // A symbol font answers to the letters you type without having them
    // (see `char_map`): no script at all.
    let glyph = |cp: u32| map.binary_search_by_key(&cp, |e| e.0).ok().map(|i| map[i].1);
    if glyph(0xF041).is_some() && glyph(0xF041) == glyph(0x41) {
        return Vec::new();
    }
    // Which code pages the font says it is made for (OS/2 version 1 and up).
    let codepages = os2(face).and_then(|d| d.get(78..82)).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
    crate::scripts::detect(map, codepages)
}

fn health_checks(face: &Face, map: &[(u32, u16)], cps: &[u32], widths: Widths, scripts: &[crate::scripts::Cover]) -> Vec<Check> {
    let mut out = Vec::new();
    let mut add = |bit: u32, text: String| out.push(Check { level: if bit & health::BAD != 0 { "bad" } else { "warn" }, text, bit });

    let dangling = dangling_cmap_entries(face);
    if dangling > 0 {
        add(health::DANGLING, format!("{dangling} character(s) point at a glyph that does not exist. Browsers and this app's preview reject the file as it is, so the preview uses a repaired copy."));
    }
    let broken = broken_composites(face);
    if !broken.is_empty() {
        let mut eg: Vec<String> = map
            .iter()
            .filter(|e| broken.binary_search(&e.1).is_ok())
            .filter_map(|e| char::from_u32(e.0).filter(|c| !c.is_control() && !c.is_whitespace() && !(0xE000..=0xF8FF).contains(&e.0)))
            .take(6)
            .map(String::from)
            .collect();
        eg.dedup();
        let eg = if eg.is_empty() { String::new() } else { format!(" For example: {}", eg.join(" ")) };
        add(health::COMPOSITE, format!("{} glyph(s) are built from parts that are missing or broken (composite glyphs), so they draw wrong or not at all.{eg}", broken.len()));
    }
    if cps.is_empty() {
        add(health::NO_CHARS, "The font maps no characters at all.".into());
    } else {
        let has = |a: u32, b: u32| (a..=b).filter(|c| cps.binary_search(c).is_ok()).count() as u32;
        let (up, lo, dg) = (has(0x41, 0x5A), has(0x61, 0x7A), has(0x30, 0x39));
        let mut missing = Vec::new();
        // A font made for another script, with no Latin letters at all, is
        // not missing an alphabet.
        let other_script = up + lo == 0 && scripts.iter().any(|s| s.code != "Latn");
        if up < 26 { missing.push(if up == 0 { "no capital letters".to_string() } else { format!("{} of 26 capitals missing", 26 - up) }); }
        if lo < 26 { missing.push(if lo == 0 { "no lowercase letters".to_string() } else { format!("{} of 26 lowercase letters missing", 26 - lo) }); }
        if dg < 10 { missing.push(if dg == 0 { "no digits".to_string() } else { format!("{} of 10 digits missing", 10 - dg) }); }
        if !missing.is_empty() && !other_script {
            add(health::ALPHABET, format!("Incomplete basic alphabet: {}.", missing.join(", ")));
        }
    }

    let family = name(face, name_id::TYPOGRAPHIC_FAMILY).or_else(|| name(face, name_id::FAMILY)).unwrap_or_default();
    let sub = name(face, name_id::TYPOGRAPHIC_SUBFAMILY).or_else(|| name(face, name_id::SUBFAMILY)).unwrap_or_default();
    let (_, suffix) = crate::split_family(&family);
    // A width in the family name is how foundries sell widths; only a
    // weight or slant there is worth a remark.
    if suffix.split(' ').any(|w| !w.is_empty() && !crate::is_width_word(w)) {
        add(health::STYLE_IN_FAMILY, format!("The family name includes the style (\"{family}\"), so other programs list it as a separate family."));
    }
    if !sub.is_empty() && !sub.chars().any(|c| c.is_alphanumeric()) {
        add(health::SYMBOL_STYLE, format!("The style name is a symbol (\"{sub}\"), not text."));
    }
    let named = format!("{suffix} {sub}");
    if !face.is_variable() && face.weight().to_number() == 400 {
        if let Some(w) = crate::weight_from_style(&named) {
            add(health::WEIGHT, format!("The weight field says 400 (regular) but the name says {w}."));
        }
    }
    let unique = name(face, name_id::UNIQUE_ID).unwrap_or_default().to_lowercase();
    if unique.contains("wfkit") || unique.contains("webfont") {
        add(health::WEB_KIT, "Looks like a converted web-font kit file. Those are usually licensed for use on websites only.".into());
    }
    let licensed = [name_id::LICENSE, name_id::LICENSE_URL, name_id::COPYRIGHT_NOTICE].iter().any(|id| name(face, *id).is_some());
    if !licensed {
        add(health::NO_LICENSE, "No copyright or license text in the file.".into());
    }
    if let Some(d) = os2(face) {
        if d.len() >= 10 && u16::from_be_bytes([d[8], d[9]]) & 0x0002 != 0 {
            add(health::NO_EMBED, "Flagged by its maker as not allowed to be embedded in documents.".into());
        }
    }
    match (claims_mono(face), widths.verdict) {
        (true, 0) => add(health::MONO_CLAIM_WRONG, "Says it is monospaced, but its characters differ in width.".into()),
        (false, 1 | 2) => add(health::MONO_UNDECLARED, "Is monospaced, but does not say so. Programs that only list fonts flagged as monospaced will not offer it.".into()),
        _ => {}
    }
    out
}

#[derive(Debug, Clone, Serialize)]
pub struct GlyphInfo {
    pub glyph_id: u16,
    pub name: Option<String>,
    pub advance: Option<u16>,
}

fn name(face: &Face, id: u16) -> Option<String> {
    let mut best: Option<(u8, String)> = None;
    for n in face.names() {
        if n.name_id != id {
            continue;
        }
        let (score, text) = if let Some(s) = n.to_string() {
            let english = n.platform_id == PlatformId::Windows && n.language_id == 0x409;
            (if english { 3 } else { 2 }, s)
        } else if n.platform_id == PlatformId::Macintosh && n.encoding_id == 0 {
            (1, n.name.iter().map(|&b| b as char).collect())
        } else {
            continue;
        };
        let text = text.trim().to_string();
        if text.is_empty() {
            continue;
        }
        if best.as_ref().map_or(true, |(s, _)| score > *s) {
            best = Some((score, text));
        }
    }
    best.map(|(_, s)| s)
}

fn os2<'a>(face: &Face<'a>) -> Option<&'a [u8]> {
    face.raw_face().table(Tag::from_bytes(b"OS/2"))
}

/// What the font says about itself: its "fixed pitch" flag, or a PANOSE
/// classification of monospaced. Only a claim; see `measure_widths`.
fn claims_mono(face: &Face) -> bool {
    if face.is_monospaced() {
        return true;
    }
    matches!(os2(face), Some(d) if d.len() >= 42 && d[32] == 2 && d[35] == 9)
}

/// The result of comparing the advance widths of a font's glyphs.
#[derive(Debug, Clone, Copy)]
pub struct Widths {
    /// 0: not monospaced. 1: monospaced for the basic Latin characters only.
    /// 2: monospaced throughout.
    pub verdict: u8,
    /// Glyphs with the common width, or exactly double it.
    pub same: u32,
    /// Glyphs that have a width at all (combining marks have none).
    pub total: u32,
}

/// Decides whether a font really is monospaced by measuring it.
///
/// The printable basic Latin characters must all share one width. Of all
/// glyphs, nearly every one must have that width or exactly twice it (the
/// double-width cells of Chinese, Japanese and Korean characters); a few
/// strays such as a wide ligature are allowed. Zero-width glyphs do not count.
fn measure_widths(face: &Face, map: &[(u32, u16)]) -> Widths {
    let advance = |g: u16| face.glyph_hor_advance(ttf_parser::GlyphId(g)).unwrap_or(0) as u32;
    let latin: Vec<u32> = map.iter().filter(|e| (0x21..=0x7E).contains(&e.0)).map(|e| advance(e.1)).filter(|a| *a > 0).collect();
    let all: Vec<u32> = (0..face.number_of_glyphs()).map(advance).filter(|a| *a > 0).collect();
    if all.is_empty() {
        return Widths { verdict: 0, same: 0, total: 0 };
    }
    let has_latin = latin.len() >= 10;
    let pool = if has_latin { &latin } else { &all };
    let mut counts: std::collections::HashMap<u32, u32> = Default::default();
    for a in pool {
        *counts.entry(*a).or_default() += 1;
    }
    let cell = counts.into_iter().max_by_key(|(width, n)| (*n, *width)).map_or(0, |(width, _)| width);
    // Font tools round widths, so "the same" allows half a percent of slack.
    let near = |a: u32, target: u32| a.abs_diff(target) <= (target / 200).max(1);
    // One cell, a double-width cell, or (when the common width turned out to
    // be the double one, as in a font of only Chinese characters) half of it.
    let same = all.iter().filter(|a| near(**a, cell) || near(**a, cell * 2) || near(**a * 2, cell)).count() as u32;
    let total = all.len() as u32;
    let latin_ok = !has_latin || latin.iter().all(|a| near(*a, cell));
    let nearly_all = same as u64 * 100 >= total as u64 * 97;
    let verdict = if !latin_ok { 0 } else if nearly_all { 2 } else if has_latin { 1 } else { 0 };
    Widths { verdict, same, total }
}

fn categorize(face: &Face, family: &str, mono: bool) -> &'static str {
    if mono {
        return "monospace";
    }
    if let Some(d) = os2(face) {
        if d.len() >= 42 {
            // PANOSE family type, then serif style for Latin text faces.
            match d[32] {
                3 => return "handwriting",
                4 => return "display",
                5 => return "symbol",
                2 => match d[33] {
                    11..=13 => return "sans serif",
                    2..=10 | 14 | 15 => return "serif",
                    _ => {}
                },
                _ => {}
            }
            // sFamilyClass (high byte).
            match d[30] {
                1..=5 | 7 => return "serif",
                8 => return "sans serif",
                9 => return "display",
                10 => return "handwriting",
                12 => return "symbol",
                _ => {}
            }
        }
    }
    let n = family.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    if has(&["mono", "code", "console", "terminal"]) {
        "monospace"
    } else if has(&["sans", "grotesk", "grotesque", "gothic"]) {
        "sans serif"
    } else if has(&["slab", "serif", "roman"]) {
        "serif"
    } else if has(&["script", "hand", "brush", "callig"]) {
        "handwriting"
    } else if has(&["display", "pixel", "stencil", "poster", "deco"]) {
        "display"
    } else {
        "uncategorized"
    }
}

fn face_meta(face: &Face, index: u32, fallback: &str) -> FaceMeta {
    let family = name(face, name_id::TYPOGRAPHIC_FAMILY)
        .or_else(|| name(face, name_id::FAMILY))
        .unwrap_or_else(|| fallback.to_string());
    let subfamily = name(face, name_id::TYPOGRAPHIC_SUBFAMILY)
        .or_else(|| name(face, name_id::SUBFAMILY))
        .unwrap_or_else(|| "Regular".to_string());
    let weight = face.weight().to_number().clamp(1, 1000);
    let (mut wmin, mut wmax, mut ital_axis, mut slnt_min) = (weight, weight, false, 0.0f32);
    for a in face.variation_axes() {
        match &a.tag.to_bytes() {
            b"wght" => {
                wmin = a.min_value.round().clamp(1.0, 1000.0) as u16;
                wmax = a.max_value.round().clamp(1.0, 1000.0) as u16;
            }
            b"ital" => ital_axis = a.max_value >= 1.0,
            b"slnt" => slnt_min = a.min_value.min(a.max_value),
            _ => {}
        }
    }
    // Monospaced or not is measured, not taken from what the font claims.
    let map = char_map(face);
    let cps: Vec<u32> = map.iter().map(|e| e.0).collect();
    let widths = measure_widths(face, &map);
    let mono = widths.verdict > 0;
    let scripts = scripts_of(face, &map);
    FaceMeta {
        index,
        full_name: name(face, name_id::FULL_NAME).unwrap_or_else(|| format!("{family} {subfamily}")),
        postscript: name(face, name_id::POST_SCRIPT_NAME).unwrap_or_default(),
        weight,
        width: face.width().to_number(),
        italic: face.is_italic() || face.is_oblique(),
        mono,
        variable: face.is_variable(),
        wght_min: wmin,
        wght_max: wmax,
        ital_axis,
        slnt_min,
        category: categorize(face, &family, mono).to_string(),
        health: health_checks(face, &map, &cps, widths, &scripts).iter().fold(0, |m, c| m | c.bit),
        scripts: scripts.iter().map(|s| s.code.as_str()).collect::<Vec<_>>().join(" "),
        blocks: crate::blocks::to_text(&crate::blocks::detect(&map)),
        origin: origin_of(face),
        family,
        subfamily,
    }
}

/// All faces in a font file (one for .ttf/.otf, several for .ttc/.otc).
pub fn read_faces(data: &[u8], fallback_name: &str) -> anyhow::Result<Vec<FaceMeta>> {
    let count = ttf_parser::fonts_in_collection(data).unwrap_or(1);
    let mut out = Vec::new();
    let mut last_err = None;
    for i in 0..count {
        match Face::parse(data, i) {
            Ok(face) => out.push(face_meta(&face, i, fallback_name)),
            Err(e) => last_err = Some(e),
        }
    }
    if out.is_empty() {
        anyhow::bail!("not a readable font: {}", last_err.map(|e| e.to_string()).unwrap_or_default());
    }
    Ok(out)
}

/// `source` says what the file really is when `data` was converted from
/// another format (see `formats`); empty for plain font files.
pub fn read_details(data: &[u8], index: u32, source: &str) -> anyhow::Result<FaceDetails> {
    let face = Face::parse(data, index)?;
    let labels: [(&str, u16); 14] = [
        ("Family", name_id::FAMILY),
        ("Subfamily", name_id::SUBFAMILY),
        ("Typographic family", name_id::TYPOGRAPHIC_FAMILY),
        ("Typographic subfamily", name_id::TYPOGRAPHIC_SUBFAMILY),
        ("Full name", name_id::FULL_NAME),
        ("PostScript name", name_id::POST_SCRIPT_NAME),
        ("Version", name_id::VERSION),
        ("Unique ID", name_id::UNIQUE_ID),
        ("Designer", name_id::DESIGNER),
        ("Manufacturer", name_id::MANUFACTURER),
        ("Description", name_id::DESCRIPTION),
        ("Copyright", name_id::COPYRIGHT_NOTICE),
        ("Trademark", name_id::TRADEMARK),
        ("License", name_id::LICENSE),
    ];
    let mut names: Vec<(String, String)> = labels
        .iter()
        .filter_map(|(l, id)| name(&face, *id).map(|v| (l.to_string(), v)))
        .collect();
    for (l, id) in [("Designer URL", name_id::DESIGNER_URL), ("Vendor URL", name_id::VENDOR_URL), ("License URL", name_id::LICENSE_URL)] {
        if let Some(v) = name(&face, id) {
            names.push((l.to_string(), v));
        }
    }

    let (mut panose, mut vendor) = (String::new(), String::new());
    if let Some(d) = os2(&face) {
        if d.len() >= 62 {
            panose = d[32..42].iter().map(|b| b.to_string()).collect::<Vec<_>>().join(" ");
            vendor = d[58..62].iter().map(|&b| b as char).collect::<String>().trim().to_string();
        }
    }

    let mut features: Vec<String> = Vec::new();
    let t = face.tables();
    for table in [t.gsub, t.gpos].into_iter().flatten() {
        for f in table.features {
            let tag = f.tag.to_string();
            if !features.contains(&tag) {
                features.push(tag);
            }
        }
    }
    features.sort();

    let map = char_map(&face);
    let cps: Vec<u32> = map.iter().map(|e| e.0).collect();
    let widths = measure_widths(&face, &map);
    let claim = if claims_mono(&face) { "the font says it is" } else { "the font does not say so" };
    let mono_text = match widths.verdict {
        2 => format!("Yes, measured: {} of {} glyphs share one width ({claim})", widths.same, widths.total),
        1 => format!("For basic Latin only: {} of {} glyphs share one width ({claim})", widths.same, widths.total),
        _ => format!("No, measured ({claim})"),
    };
    let scripts = scripts_of(&face, &map);
    let mut ranges: Vec<(u32, u32)> = Vec::new();
    for &cp in &cps {
        match ranges.last_mut() {
            Some(r) if r.1 + 1 == cp => r.1 = cp,
            _ => ranges.push((cp, cp)),
        }
    }

    let raw = face.raw_face();
    let cff = raw.table(Tag::from_bytes(b"CFF ")).is_some() || raw.table(Tag::from_bytes(b"CFF2")).is_some();
    let mut format = if cff { "OpenType (CFF)" } else { "TrueType" }.to_string();
    if face.is_variable() {
        format.push_str(" · variable");
    }
    if data.starts_with(b"ttcf") {
        format.push_str(&format!(" · collection face {}", index + 1));
    }
    if !source.is_empty() {
        format = format!("{source} · {format}");
    }

    Ok(FaceDetails {
        names,
        format,
        units_per_em: face.units_per_em(),
        ascender: face.ascender(),
        descender: face.descender(),
        cap_height: face.capital_height(),
        x_height: face.x_height(),
        glyphs: face.number_of_glyphs(),
        weight: face.weight().to_number(),
        width: face.width().to_number(),
        italic: face.is_italic() || face.is_oblique(),
        mono: widths.verdict > 0,
        mono_text,
        panose,
        vendor,
        axes: face
            .variation_axes()
            .into_iter()
            .map(|a| Axis { tag: a.tag.to_string(), min: a.min_value, def: a.def_value, max: a.max_value })
            .collect(),
        features,
        codepoints: cps.len() as u32,
        checks: health_checks(&face, &map, &cps, widths, &scripts),
        scripts,
        ranges,
    })
}

pub fn glyph_info(data: &[u8], index: u32, cp: u32) -> anyhow::Result<Option<GlyphInfo>> {
    let face = Face::parse(data, index)?;
    let Some(ch) = char::from_u32(cp) else { return Ok(None) };
    // Fall back to our own map for symbol-encoded fonts.
    let glyph = face.glyph_index(ch).or_else(|| {
        let map = char_map(&face);
        map.binary_search_by_key(&cp, |e| e.0).ok().map(|i| ttf_parser::GlyphId(map[i].1))
    });
    Ok(glyph.map(|g| GlyphInfo {
        glyph_id: g.0,
        name: face.glyph_name(g).map(|s| s.to_string()),
        advance: face.glyph_hor_advance(g),
    }))
}

/// A browser can only load the first face of a .ttc, so pull one face out
/// as a standalone font. Plain .ttf/.otf data is returned untouched.
pub fn extract_face(data: &[u8], index: u32) -> Option<Cow<'_, [u8]>> {
    if !data.starts_with(b"ttcf") {
        return Some(Cow::Borrowed(data));
    }
    let u32_at = |o: usize| data.get(o..o + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize);
    if index as usize >= u32_at(8)? {
        return None;
    }
    let dir = u32_at(12 + 4 * index as usize)?;
    rebuild_sfnt(data, dir, &[], None).map(Cow::Owned)
}

/// Writes the font whose table directory starts at `dir` as a standalone
/// file, optionally swapping some tables' contents and optionally keeping
/// only the listed tables.
fn rebuild_sfnt(data: &[u8], dir: usize, replace: &[(&[u8; 4], &[u8])], keep: Option<&[&[u8; 4]]>) -> Option<Vec<u8>> {
    let u32_at = |o: usize| data.get(o..o + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let num = data.get(dir + 4..dir + 6).map(|b| u16::from_be_bytes([b[0], b[1]]) as usize)?;
    let mut tables: Vec<(&[u8], &[u8])> = Vec::new(); // (tag + checksum, contents)
    for i in 0..num {
        let rec = dir + 12 + 16 * i;
        let tag = data.get(rec..rec + 4)?;
        if keep.map_or(false, |k| !k.iter().any(|t| tag == *t)) {
            continue;
        }
        let table = match replace.iter().find(|(t, _)| tag == *t) {
            Some((_, new)) => new,
            None => { let (off, len) = (u32_at(rec + 8)?, u32_at(rec + 12)?); data.get(off..off + len)? }
        };
        tables.push((data.get(rec..rec + 8)?, table));
    }
    let n = tables.len() as u16;
    if n == 0 {
        return None;
    }
    let sel = 15 - n.leading_zeros() as u16;
    let mut out = Vec::new();
    out.extend_from_slice(data.get(dir..dir + 4)?);
    for v in [n, 16 << sel, sel, n * 16 - (16 << sel)] {
        out.extend_from_slice(&v.to_be_bytes());
    }
    let mut body = Vec::new();
    let base = 12 + 16 * n as usize;
    for (head, table) in tables {
        out.extend_from_slice(head);
        out.extend_from_slice(&((base + body.len()) as u32).to_be_bytes());
        out.extend_from_slice(&(table.len() as u32).to_be_bytes());
        body.extend_from_slice(table);
        while body.len() % 4 != 0 {
            body.push(0);
        }
    }
    out.extend_from_slice(&body);
    Some(out)
}

/// Tables a font needs to be drawn. On repair everything else is left out:
/// old extras such as `kern` are where sloppy font tools most often write
/// values the preview engine will not accept.
const ESSENTIAL_TABLES: [&[u8; 4]; 30] = [
    b"cmap", b"glyf", b"loca", b"head", b"hhea", b"hmtx", b"maxp", b"name", b"OS/2", b"post", b"cvt ", b"fpgm", b"prep",
    b"CFF ", b"CFF2", b"fvar", b"gvar", b"avar", b"cvar", b"HVAR", b"MVAR", b"STAT", b"GSUB", b"GPOS", b"GDEF", b"vhea",
    b"vmtx", b"VORG", b"COLR", b"CPAL",
];

/// Some fonts have errors Windows shrugs off but browsers refuse the whole
/// file for: characters mapped to glyphs that do not exist, a character map
/// with wrong bookkeeping, a broken kerning table, glyph boxes that are
/// inside out, tables that do not start where they should. This returns a
/// copy of a single-face font with a freshly written character map, glyph
/// boxes put right, and only the tables needed to draw it, laid out afresh.
/// The file on disk is never changed.
pub fn repair_cmap(sfnt: &[u8]) -> Option<Vec<u8>> {
    let face = Face::parse(sfnt, 0).ok()?;
    let map = char_map(&face);
    let cmap = build_cmap(&map);
    let mut swaps: Vec<(&[u8; 4], &[u8])> = vec![(b"cmap", &cmap)];
    let glyf = fixed_glyph_boxes(&face);
    if let Some(glyf) = &glyf {
        swaps.push((b"glyf", glyf));
    }
    // The `post` table can carry a list of glyph names; when that list does
    // not match the font it sinks the whole file. Keep the table's fixed
    // part and mark it as having no names (version 3).
    let post = face.raw_face().table(Tag::from_bytes(b"post")).and_then(|p| p.get(..32)).map(|head| {
        let mut p = head.to_vec();
        p[..4].copy_from_slice(&[0, 3, 0, 0]);
        p
    });
    if let Some(post) = &post {
        swaps.push((b"post", post));
    }
    rebuild_sfnt(sfnt, 0, &swaps, Some(&ESSENTIAL_TABLES))
}

/// Every glyph records the box its outline fits in. Some fonts have boxes
/// that are inside out (left edge right of the right edge), which the
/// preview engine refuses. Returns the glyph table with those boxes worked
/// out again from the outline, or None when nothing needs fixing.
fn fixed_glyph_boxes(face: &Face) -> Option<Vec<u8>> {
    struct Ignore;
    impl ttf_parser::OutlineBuilder for Ignore {
        fn move_to(&mut self, _: f32, _: f32) {}
        fn line_to(&mut self, _: f32, _: f32) {}
        fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {}
        fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {}
        fn close(&mut self) {}
    }
    let raw = face.raw_face();
    let glyf = raw.table(Tag::from_bytes(b"glyf"))?;
    let loca = raw.table(Tag::from_bytes(b"loca"))?;
    let head = raw.table(Tag::from_bytes(b"head"))?;
    let long = *head.get(51)? != 0;
    let offset = |i: usize| -> Option<usize> {
        if long {
            loca.get(i * 4..i * 4 + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
        } else {
            loca.get(i * 2..i * 2 + 2).map(|b| u16::from_be_bytes([b[0], b[1]]) as usize * 2)
        }
    };
    let i16_at = |d: &[u8], o: usize| i16::from_be_bytes([d[o], d[o + 1]]);
    let mut out: Option<Vec<u8>> = None;
    for gid in 0..face.number_of_glyphs() {
        let (Some(start), Some(end)) = (offset(gid as usize), offset(gid as usize + 1)) else { break };
        if end < start + 10 || end > glyf.len() {
            continue; // empty glyph, or one that runs off the table
        }
        let (x0, y0, x1, y1) = (i16_at(glyf, start + 2), i16_at(glyf, start + 4), i16_at(glyf, start + 6), i16_at(glyf, start + 8));
        if x0 <= x1 && y0 <= y1 {
            continue;
        }
        let b = face.outline_glyph(ttf_parser::GlyphId(gid), &mut Ignore);
        let (nx0, ny0, nx1, ny1) = b.map_or((0, 0, 0, 0), |r| (r.x_min, r.y_min, r.x_max, r.y_max));
        let table = out.get_or_insert_with(|| glyf.to_vec());
        for (k, v) in [nx0, ny0, nx1, ny1].into_iter().enumerate() {
            table[start + 2 + k * 2..start + 4 + k * 2].copy_from_slice(&v.to_be_bytes());
        }
    }
    out
}

/// Writes a character map table for sorted (character, glyph) pairs.
pub(crate) fn build_cmap(map: &[(u32, u16)]) -> Vec<u8> {
    // Runs of consecutive characters that map to consecutive glyphs.
    let runs = |entries: &[(u32, u16)]| {
        let mut out: Vec<(u32, u32, u16)> = Vec::new();
        for &(cp, g) in entries {
            match out.last_mut() {
                Some(r) if r.1 + 1 == cp && (r.2 as u32 + (cp - r.0)) == g as u32 => r.1 = cp,
                _ => out.push((cp, cp, g)),
            }
        }
        out
    };
    let be16 = |v: &mut Vec<u8>, x: u16| v.extend_from_slice(&x.to_be_bytes());
    let be32 = |v: &mut Vec<u8>, x: u32| v.extend_from_slice(&x.to_be_bytes());

    // Format 12: every character.
    let groups = runs(map);
    let mut f12 = Vec::new();
    be16(&mut f12, 12); be16(&mut f12, 0);
    be32(&mut f12, 16 + 12 * groups.len() as u32); be32(&mut f12, 0); be32(&mut f12, groups.len() as u32);
    for (a, b, g) in &groups {
        be32(&mut f12, *a); be32(&mut f12, *b); be32(&mut f12, *g as u32);
    }

    // Format 4: the basic plane, which older software reads.
    let bmp: Vec<(u32, u16)> = map.iter().copied().filter(|e| e.0 < 0xFFFF).collect();
    let mut segs = runs(&bmp);
    segs.push((0xFFFF, 0xFFFF, 0));
    let mut f4 = Vec::new();
    if segs.len() <= 8000 {
        let sc = segs.len() as u16;
        let sel = 15 - sc.leading_zeros() as u16;
        let range = 2 * (1u16 << sel);
        be16(&mut f4, 4); be16(&mut f4, 16 + 8 * sc); be16(&mut f4, 0);
        be16(&mut f4, sc * 2); be16(&mut f4, range); be16(&mut f4, sel); be16(&mut f4, sc * 2 - range);
        for s in &segs { be16(&mut f4, s.1 as u16); }
        be16(&mut f4, 0);
        for s in &segs { be16(&mut f4, s.0 as u16); }
        for s in &segs { be16(&mut f4, if s.0 == 0xFFFF { 1 } else { s.2.wrapping_sub(s.0 as u16) }); }
        for _ in &segs { be16(&mut f4, 0); }
    }

    let mut cmap = Vec::new();
    let tables: u16 = if f4.is_empty() { 1 } else { 2 };
    be16(&mut cmap, 0); be16(&mut cmap, tables);
    let mut offset = 4 + 8 * tables as u32;
    if !f4.is_empty() {
        be16(&mut cmap, 3); be16(&mut cmap, 1); be32(&mut cmap, offset);
        offset += f4.len() as u32;
    }
    be16(&mut cmap, 3); be16(&mut cmap, 10); be32(&mut cmap, offset);
    cmap.extend_from_slice(&f4);
    cmap.extend_from_slice(&f12);
    cmap
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_broken_composite_glyphs() {
        // A composite glyph: a header saying "no outline of my own", then its parts.
        let comp = |parts: &[u16], cut_short: bool| {
            let mut g = vec![0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0, 0];
            for (i, p) in parts.iter().enumerate() {
                let more = if i + 1 < parts.len() || cut_short { 0x20 } else { 0 };
                g.extend_from_slice(&[0, 0x02 | more]);
                g.extend_from_slice(&p.to_be_bytes());
                g.extend_from_slice(&[0, 0]);
            }
            g
        };
        let glyphs = [
            vec![0u8; 12],        // 0: plain outline
            comp(&[0], false),    // 1: fine
            comp(&[0, 9], false), // 2: part 9 does not exist
            comp(&[3], false),    // 3: contains itself
            comp(&[0], true),     // 4: promises more parts than it has
            comp(&[1, 2], false), // 5: uses a broken glyph
            comp(&[1, 0], false), // 6: fine, nested
            Vec::new(),           // 7: empty
            comp(&[7], false),    // 8: fine, an empty part is allowed
        ];
        let (mut glyf, mut loca) = (Vec::new(), Vec::new());
        for g in &glyphs {
            loca.extend_from_slice(&(glyf.len() as u32).to_be_bytes());
            glyf.extend_from_slice(g);
        }
        loca.extend_from_slice(&(glyf.len() as u32).to_be_bytes());
        assert_eq!(broken_composites_in(&glyf, &loca, true, glyphs.len() as u16), vec![2, 3, 4, 5]);
    }
}
