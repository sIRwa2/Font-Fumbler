//! Which Unicode blocks (Dingbats, Mathematical Alphanumeric Symbols, ...)
//! a font covers. A block is a fixed stretch of the character table; unlike
//! a script (see `scripts`) it says where characters sit, not what they are
//! used for.

use std::sync::OnceLock;
use unicode_script::{Script, UnicodeScript};

pub struct Block {
    pub start: u32,
    pub end: u32,
    pub name: &'static str,
    /// How many of its positions hold a character.
    pub assigned: u32,
}

/// Every block, in the order of the character table.
pub fn all() -> &'static [Block] {
    static ALL: OnceLock<Vec<Block>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut out: Vec<Block> = Vec::new();
        // Blocks start on a multiple of 16.
        for c in (0..=0x10FFFFu32).step_by(16).filter_map(char::from_u32) {
            if out.last().map_or(false, |b| c as u32 <= b.end) {
                continue;
            }
            if let Some(b) = unicode_blocks::find_unicode_block(c) {
                let assigned = (b.start()..=b.end()).filter_map(char::from_u32).filter(|c| c.script() != Script::Unknown).count() as u32;
                // Private use areas have no characters of their own: every position counts.
                out.push(Block { start: b.start(), end: b.end(), name: b.name(), assigned: if assigned == 0 { b.end() - b.start() + 1 } else { assigned } });
            }
        }
        out
    })
}

/// The blocks a font covers, as the first position of each. `map` is the
/// font's sorted (character, glyph) list. A few characters are not enough:
/// plenty of text fonts have the ten circled digits that sit in Dingbats.
/// It takes a quarter of the block; for the very large ones (Han, Hangul)
/// 200 characters will do.
pub fn detect(map: &[(u32, u16)]) -> Vec<u32> {
    let blocks = all();
    let mut out = Vec::new();
    let mut at = 0;
    for b in blocks {
        while at < map.len() && map[at].0 < b.start {
            at += 1;
        }
        let from = at;
        while at < map.len() && map[at].0 <= b.end {
            at += 1;
        }
        let n = (at - from) as u32;
        if n > 0 && n >= 200.min((b.assigned + 3) / 4) {
            out.push(b.start);
        }
    }
    out
}

/// How a face's blocks are kept in the index: hexadecimal, spaces between.
pub fn to_text(blocks: &[u32]) -> String {
    blocks.iter().map(|b| format!("{b:X}")).collect::<Vec<_>>().join(" ")
}

/// The blocks of a family: every block one of its faces covers.
pub fn for_family<'a>(faces: impl Iterator<Item = &'a str>) -> Vec<u32> {
    let all: std::collections::BTreeSet<u32> = faces.flat_map(|f| f.split(' ')).filter_map(|b| u32::from_str_radix(b, 16).ok()).collect();
    all.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_blocks() {
        let b = all();
        assert!(b.len() > 300);
        assert!(b.windows(2).all(|w| w[0].end < w[1].start));
        let named = |n: &str| b.iter().find(|x| x.name == n).map(|x| (x.start, x.end));
        assert_eq!(named("Dingbats"), Some((0x2700, 0x27BF)));
        assert_eq!(named("Mathematical Alphanumeric Symbols"), Some((0x1D400, 0x1D7FF)));
        assert_eq!(named("Enclosed Alphanumerics"), Some((0x2460, 0x24FF)));
    }

    #[test]
    fn a_few_characters_do_not_make_a_block() {
        let mut map: Vec<(u32, u16)> = (0x20..=0x7E).chain(0x2776..=0x277F).chain(0x2460..=0x2490).map(|c| (c, 1)).collect();
        map.sort_unstable();
        let found = detect(&map);
        assert_eq!(found, [0x0, 0x2460]); // Basic Latin and the circled numbers, not Dingbats for its ten digits
        assert_eq!(for_family([to_text(&found).as_str(), "2700 0"].into_iter()), [0x0, 0x2460, 0x2700]);
    }
}
