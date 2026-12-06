//! Converts a BDF bitmap font into a TrueType font whose glyphs are built
//! from rectangles, one per run of pixels, so it can be previewed and
//! inspected like any other font.

use anyhow::Result;
use std::collections::HashMap;

/// Font units per bitmap pixel.
const S: i32 = 100;

struct Glyph {
    cp: u32,
    advance: i32,
    /// Rectangles in pixels: (x0, y0, x1, y1), y up, baseline at 0.
    rects: Vec<(i32, i32, i32, i32)>,
}

fn unquote(v: &str) -> String {
    v.trim().trim_matches('"').to_string()
}

/// Returns the font data and the bitmap's pixel size.
pub fn to_sfnt(raw: &[u8]) -> Result<(Vec<u8>, u32)> {
    let text = String::from_utf8_lossy(raw);
    let mut props: HashMap<String, String> = HashMap::new();
    let mut glyphs: Vec<Glyph> = Vec::new();
    let mut xlfd = String::new();
    let (mut bbox_h, mut point_size) = (0i32, 0i32);

    let mut lines = text.lines();
    let mut in_props = false;
    while let Some(line) = lines.next() {
        let (key, rest) = line.trim().split_once(char::is_whitespace).unwrap_or((line.trim(), ""));
        match key {
            "FONT" => xlfd = rest.trim().to_string(),
            "SIZE" => point_size = rest.split_whitespace().next().and_then(|v| v.parse().ok()).unwrap_or(0),
            "FONTBOUNDINGBOX" => bbox_h = rest.split_whitespace().nth(1).and_then(|v| v.parse().ok()).unwrap_or(0),
            "STARTPROPERTIES" => in_props = true,
            "ENDPROPERTIES" => in_props = false,
            "STARTCHAR" => {
                let (mut cp, mut adv, mut bbx, mut rows) = (-1i64, 0i32, (0i32, 0i32, 0i32, 0i32), Vec::<Vec<u8>>::new());
                let mut in_bitmap = false;
                for l in lines.by_ref() {
                    let l = l.trim();
                    if l == "ENDCHAR" {
                        break;
                    }
                    if in_bitmap {
                        rows.push((0..l.len() / 2).filter_map(|i| u8::from_str_radix(l.get(i * 2..i * 2 + 2)?, 16).ok()).collect());
                        continue;
                    }
                    let (k, v) = l.split_once(char::is_whitespace).unwrap_or((l, ""));
                    let nums: Vec<i64> = v.split_whitespace().filter_map(|n| n.parse().ok()).collect();
                    match k {
                        "ENCODING" => cp = nums.first().copied().unwrap_or(-1),
                        "DWIDTH" => adv = nums.first().copied().unwrap_or(0) as i32,
                        "BBX" if nums.len() >= 4 => bbx = (nums[0] as i32, nums[1] as i32, nums[2] as i32, nums[3] as i32),
                        "BITMAP" => in_bitmap = true,
                        _ => {}
                    }
                }
                if !(0..=0x10FFFF).contains(&cp) || glyphs.len() >= 60000 {
                    continue;
                }
                glyphs.push(Glyph { cp: cp as u32, advance: adv.max(0), rects: rects(&rows, bbx) });
            }
            _ if in_props => {
                props.insert(key.to_string(), unquote(rest));
            }
            _ => {}
        }
    }
    anyhow::ensure!(!glyphs.is_empty(), "the BDF file has no usable characters");
    glyphs.sort_by_key(|g| g.cp);
    glyphs.dedup_by_key(|g| g.cp);

    let num = |k: &str| props.get(k).and_then(|v| v.parse::<i32>().ok());
    let ascent = num("FONT_ASCENT").unwrap_or_else(|| glyphs.iter().flat_map(|g| g.rects.iter().map(|r| r.3)).max().unwrap_or(1)).max(1);
    let descent = num("FONT_DESCENT").unwrap_or_else(|| -glyphs.iter().flat_map(|g| g.rects.iter().map(|r| r.1)).min().unwrap_or(0)).max(0);
    let px = [num("PIXEL_SIZE").unwrap_or(0), ascent + descent, bbox_h, point_size].into_iter().find(|v| *v > 0).unwrap_or(16).clamp(4, 300);
    let upm = px * S;

    // Names, from the properties or the X font name (-foundry-family-weight-slant-…).
    let x: Vec<&str> = xlfd.split('-').collect();
    let field = |k: &str, i: usize| props.get(k).cloned().filter(|v| !v.is_empty()).or_else(|| x.get(i).map(|v| v.to_string()).filter(|v| !v.is_empty() && xlfd.starts_with('-')));
    let family = field("FAMILY_NAME", 2).unwrap_or_default();
    let weight_name = field("WEIGHT_NAME", 3).unwrap_or_default();
    let slant = field("SLANT", 4).unwrap_or_default().to_uppercase();
    let italic = slant == "I" || slant == "O";
    let weight = match weight_name.to_lowercase().as_str() {
        "" | "medium" | "regular" | "normal" | "book" => 400,
        other => crate::weight_from_style(other).unwrap_or(400),
    };
    let bold = weight >= 600;
    let mut style = match (weight, italic) {
        (400, false) => "Regular".to_string(),
        (400, true) => "Italic".to_string(),
        (_, false) => weight_name.clone(),
        (_, true) => format!("{weight_name} Italic"),
    };
    style.push_str(&format!(" {px}px"));
    let mono = matches!(props.get("SPACING").map(|v| v.to_uppercase()).as_deref(), Some("C") | Some("M"))
        || {
            // Nearly all characters one width (or double it): call it fixed pitch.
            let mut counts: HashMap<i32, usize> = HashMap::new();
            glyphs.iter().filter(|g| g.advance > 0).for_each(|g| *counts.entry(g.advance).or_default() += 1);
            let cell = counts.iter().max_by_key(|(w, n)| (**n, **w)).map_or(0, |(w, _)| *w);
            let same = glyphs.iter().filter(|g| g.advance == cell || g.advance == cell * 2).count();
            cell > 0 && same * 100 >= glyphs.iter().filter(|g| g.advance > 0).count() * 97
        };

    // ---- glyf, loca, hmtx ----
    let (mut glyf, mut loca, mut hmtx) = (Vec::new(), Vec::new(), Vec::new());
    let (mut max_points, mut max_contours) = (0u16, 0u16);
    let (mut fx0, mut fy0, mut fx1, mut fy1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    let mut adv_max = 0;
    let be16 = |v: &mut Vec<u8>, n: i32| v.extend_from_slice(&(n as i16).to_be_bytes());
    let bu16 = |v: &mut Vec<u8>, n: u32| v.extend_from_slice(&(n as u16).to_be_bytes());
    let bu32 = |v: &mut Vec<u8>, n: u32| v.extend_from_slice(&n.to_be_bytes());
    // Glyph 0 stands for "no such character": empty, half an em wide.
    let empty = Glyph { cp: 0, advance: (px / 2).max(1), rects: Vec::new() };
    let mut cmap: Vec<(u32, u16)> = Vec::new();
    for (gid, g) in std::iter::once(&empty).chain(glyphs.iter()).enumerate() {
        bu32(&mut loca, glyf.len() as u32);
        if gid > 0 {
            cmap.push((g.cp, gid as u16));
        }
        let rs: Vec<_> = g.rects.iter().take(8000).collect();
        let mut x0 = 0;
        if !rs.is_empty() {
            x0 = rs.iter().map(|r| r.0).min().unwrap() * S;
            let y0 = rs.iter().map(|r| r.1).min().unwrap() * S;
            let x1 = rs.iter().map(|r| r.2).max().unwrap() * S;
            let y1 = rs.iter().map(|r| r.3).max().unwrap() * S;
            be16(&mut glyf, rs.len() as i32);
            for v in [x0, y0, x1, y1] {
                be16(&mut glyf, v);
            }
            for i in 0..rs.len() {
                bu16(&mut glyf, (i * 4 + 3) as u32);
            }
            bu16(&mut glyf, 0); // no instructions
            glyf.extend(std::iter::repeat(1u8).take(rs.len() * 4)); // on-curve points, 16-bit steps
            // Each rectangle clockwise: bottom-left, top-left, top-right, bottom-right.
            let pts: Vec<(i32, i32)> = rs.iter().flat_map(|r| [(r.0, r.1), (r.0, r.3), (r.2, r.3), (r.2, r.1)]).map(|(x, y)| (x * S, y * S)).collect();
            let mut prev = 0;
            for p in &pts {
                be16(&mut glyf, p.0 - prev);
                prev = p.0;
            }
            prev = 0;
            for p in &pts {
                be16(&mut glyf, p.1 - prev);
                prev = p.1;
            }
            while glyf.len() % 4 != 0 {
                glyf.push(0);
            }
            max_points = max_points.max((rs.len() * 4) as u16);
            max_contours = max_contours.max(rs.len() as u16);
            (fx0, fy0, fx1, fy1) = (fx0.min(x0), fy0.min(y0), fx1.max(x1), fy1.max(y1));
        }
        let adv = g.advance * S;
        adv_max = adv_max.max(adv);
        bu16(&mut hmtx, adv as u32);
        be16(&mut hmtx, x0);
    }
    bu32(&mut loca, glyf.len() as u32);
    if fx0 > fx1 {
        (fx0, fy0, fx1, fy1) = (0, 0, 0, 0);
    }
    let n_glyphs = glyphs.len() as u32 + 1;
    let height_of = |c: char| glyphs.iter().find(|g| g.cp == c as u32).and_then(|g| g.rects.iter().map(|r| r.3).max()).unwrap_or(0) * S;

    // ---- head ----
    let mut head = Vec::new();
    bu32(&mut head, 0x0001_0000); bu32(&mut head, 0x0001_0000); bu32(&mut head, 0); bu32(&mut head, 0x5F0F_3CF5);
    bu16(&mut head, 0x000B); bu16(&mut head, upm as u32);
    head.extend_from_slice(&[0u8; 16]); // created, modified
    for v in [fx0, fy0, fx1, fy1] { be16(&mut head, v); }
    bu16(&mut head, (bold as u32) | ((italic as u32) << 1)); bu16(&mut head, px as u32);
    be16(&mut head, 2); be16(&mut head, 1); be16(&mut head, 0);

    // ---- hhea ----
    let mut hhea = Vec::new();
    bu32(&mut hhea, 0x0001_0000);
    be16(&mut hhea, ascent * S); be16(&mut hhea, -descent * S); be16(&mut hhea, 0);
    bu16(&mut hhea, adv_max as u32); be16(&mut hhea, fx0.min(0)); be16(&mut hhea, 0); be16(&mut hhea, fx1);
    be16(&mut hhea, 1); be16(&mut hhea, 0); be16(&mut hhea, 0);
    hhea.extend_from_slice(&[0u8; 8]);
    be16(&mut hhea, 0); bu16(&mut hhea, n_glyphs);

    // ---- maxp ----
    let mut maxp = Vec::new();
    bu32(&mut maxp, 0x0001_0000); bu16(&mut maxp, n_glyphs); bu16(&mut maxp, max_points as u32); bu16(&mut maxp, max_contours as u32);
    for v in [0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0] { bu16(&mut maxp, v); }

    // ---- OS/2 (version 4) ----
    let mut os2 = Vec::new();
    bu16(&mut os2, 4); be16(&mut os2, adv_max / 2 + adv_max / 4); bu16(&mut os2, weight as u32); bu16(&mut os2, 5); bu16(&mut os2, 0);
    for v in [upm / 2, upm / 2, 0, upm / 8, upm / 2, upm / 2, 0, upm / 3, S, ascent * S / 3] { be16(&mut os2, v); }
    be16(&mut os2, 0);
    os2.extend_from_slice(&if mono { [2, 0, 0, 9, 0, 0, 0, 0, 0, 0] } else { [0u8; 10] });
    for _ in 0..4 { bu32(&mut os2, 0); }
    os2.extend_from_slice(b"FFBL");
    bu16(&mut os2, if bold { 0x20 } else { 0 } | if italic { 0x01 } else { 0 } | if !bold && !italic { 0x40 } else { 0 });
    bu16(&mut os2, glyphs[0].cp.min(0xFFFF)); bu16(&mut os2, glyphs[glyphs.len() - 1].cp.min(0xFFFF));
    be16(&mut os2, ascent * S); be16(&mut os2, -descent * S); be16(&mut os2, 0);
    bu16(&mut os2, (ascent * S) as u32); bu16(&mut os2, (descent * S) as u32);
    bu32(&mut os2, 1); bu32(&mut os2, 0);
    be16(&mut os2, height_of('x')); be16(&mut os2, height_of('H'));
    bu16(&mut os2, 0); bu16(&mut os2, 32); bu16(&mut os2, 0);

    // ---- post (version 3: no glyph names) ----
    let mut post = Vec::new();
    bu32(&mut post, 0x0003_0000); bu32(&mut post, 0); be16(&mut post, -S); be16(&mut post, S);
    bu32(&mut post, mono as u32);
    for _ in 0..4 { bu32(&mut post, 0); }

    // ---- name ----
    let full = if family.is_empty() { String::new() } else { format!("{family} {style}") };
    let mut entries: Vec<(u16, String)> = vec![
        (0, props.get("COPYRIGHT").cloned().unwrap_or_default()),
        (1, family.clone()),
        (2, style.clone()),
        (3, if xlfd.is_empty() { full.clone() } else { xlfd.clone() }),
        (4, full.clone()),
        (5, format!("Version {}", props.get("FONT_VERSION").cloned().unwrap_or_else(|| "1.0".into()))),
        (6, full.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect()),
        (8, field("FOUNDRY", 1).unwrap_or_default()),
        (10, "Bitmap font in BDF format, converted to outlines by Font Fumbler for preview.".into()),
    ];
    entries.retain(|e| !e.1.is_empty());
    let (mut name, mut strings) = (Vec::new(), Vec::new());
    bu16(&mut name, 0); bu16(&mut name, entries.len() as u32); bu16(&mut name, 6 + 12 * entries.len() as u32);
    for (id, text) in &entries {
        let utf16: Vec<u8> = text.encode_utf16().flat_map(|u| u.to_be_bytes()).collect();
        for v in [3, 1, 0x409, *id as u32, utf16.len() as u32, strings.len() as u32] { bu16(&mut name, v); }
        strings.extend(utf16);
    }
    name.extend(strings);

    // ---- put the file together ----
    let cmap = crate::meta::build_cmap(&cmap);
    let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (b"OS/2", os2), (b"cmap", cmap), (b"glyf", glyf), (b"head", head), (b"hhea", hhea),
        (b"hmtx", hmtx), (b"loca", loca), (b"maxp", maxp), (b"name", name), (b"post", post),
    ];
    let sum = |d: &[u8]| d.chunks(4).fold(0u32, |a, c| { let mut w = [0u8; 4]; w[..c.len()].copy_from_slice(c); a.wrapping_add(u32::from_be_bytes(w)) });
    let n = tables.len() as u32;
    let mut out = Vec::new();
    bu32(&mut out, 0x0001_0000); bu16(&mut out, n); bu16(&mut out, 128); bu16(&mut out, 3); bu16(&mut out, n * 16 - 128);
    let mut offset = 12 + 16 * n;
    for (tag, data) in tables.iter_mut() {
        out.extend_from_slice(*tag);
        bu32(&mut out, sum(data)); bu32(&mut out, offset); bu32(&mut out, data.len() as u32);
        while data.len() % 4 != 0 {
            data.push(0);
        }
        offset += data.len() as u32;
    }
    let mut head_at = 0;
    for (tag, data) in &tables {
        if *tag == b"head" {
            head_at = out.len();
        }
        out.extend_from_slice(data);
    }
    let adjust = 0xB1B0_AFBAu32.wrapping_sub(sum(&out));
    out[head_at + 8..head_at + 12].copy_from_slice(&adjust.to_be_bytes());
    Ok((out, px as u32))
}

/// Turns a glyph's bitmap rows into rectangles, joining a run of pixels
/// with the identical run in the rows below it.
fn rects(rows: &[Vec<u8>], (w, h, xoff, yoff): (i32, i32, i32, i32)) -> Vec<(i32, i32, i32, i32)> {
    let mut out = Vec::new();
    let mut open: Vec<(i32, i32, i32)> = Vec::new(); // (x0, x1, first row)
    for r in 0..=h.max(0) {
        let mut runs: Vec<(i32, i32)> = Vec::new();
        if r < h {
            let row = rows.get(r as usize).map(|v| v.as_slice()).unwrap_or(&[]);
            let bit = |c: i32| row.get((c / 8) as usize).map_or(false, |b| b & (0x80 >> (c % 8)) != 0);
            let mut c = 0;
            while c < w {
                if bit(c) {
                    let start = c;
                    while c < w && bit(c) {
                        c += 1;
                    }
                    runs.push((start, c));
                } else {
                    c += 1;
                }
            }
        }
        // Close rectangles whose run does not continue on this row.
        let mut still = Vec::new();
        for (x0, x1, first) in open.drain(..) {
            if runs.contains(&(x0, x1)) {
                still.push((x0, x1, first));
            } else {
                out.push((xoff + x0, yoff + h - r, xoff + x1, yoff + h - first));
            }
        }
        for (x0, x1) in runs {
            if !still.iter().any(|o| o.0 == x0 && o.1 == x1) {
                still.push((x0, x1, r));
            }
        }
        open = still;
    }
    out
}

/// A stand-in font for the previews: every character it holds draws as a
/// short dash. Listed after a font, it shows where that font has nothing to
/// draw, instead of a system font quietly filling in. Holds common Latin,
/// Greek, Cyrillic and symbol characters plus those of `text`, in both
/// letter cases.
pub fn placeholder_font(text: &str) -> Result<Vec<u8>> {
    use std::collections::BTreeSet;
    use std::fmt::Write;
    let ranges = [(0x21u32, 0x7E), (0xA1, 0x24F), (0x370, 0x3FF), (0x400, 0x4FF), (0x2010, 0x2027), (0x2030, 0x205E), (0x20A0, 0x20BF), (0x2100, 0x214F), (0x2190, 0x22FF)];
    let mut cps: BTreeSet<u32> = ranges.iter().flat_map(|&(a, b)| a..=b).collect();
    for c in text.chars().take(4000) {
        cps.extend(std::iter::once(c).chain(c.to_uppercase()).chain(c.to_lowercase()).map(|x| x as u32));
    }
    cps.retain(|&cp| char::from_u32(cp).map_or(false, |c| !c.is_whitespace() && !c.is_control()));
    let mut bdf = String::from("STARTFONT 2.1\nFONT -ff-Missing-Medium-R-Normal--16-160-75-75-C-80-ISO10646-1\nSIZE 16 75 75\nFONTBOUNDINGBOX 8 16 0 -4\nSTARTPROPERTIES 3\nFONT_ASCENT 12\nFONT_DESCENT 4\nPIXEL_SIZE 16\nENDPROPERTIES\n");
    let _ = writeln!(bdf, "CHARS {}", cps.len());
    for cp in cps {
        let _ = write!(bdf, "STARTCHAR U+{cp:04X}\nENCODING {cp}\nSWIDTH 500 0\nDWIDTH 8 0\nBBX 4 1 2 4\nBITMAP\nF0\nENDCHAR\n");
    }
    bdf.push_str("ENDFONT\n");
    Ok(to_sfnt(bdf.as_bytes())?.0)
}

#[cfg(test)]
mod placeholder_tests {
    #[test]
    fn placeholder_has_a_dash_for_letters_but_not_for_spaces() {
        let data = super::placeholder_font("Zażółć 漢").unwrap();
        let face = ttf_parser::Face::parse(&data, 0).unwrap();
        for c in ['A', 'z', 'é', 'Ж', '漢', 'Ć'] {
            let g = face.glyph_index(c).unwrap_or_else(|| panic!("no glyph for {c}"));
            assert!(face.glyph_bounding_box(g).is_some(), "{c} draws nothing");
        }
        assert!(face.glyph_index(' ').is_none());
    }
}
