//! Which writing systems a font is made for, worked out from the characters
//! it maps.
//!
//! Every script Unicode knows is recognised, under its four-letter code
//! ("Knda", "Cyrl"). Hiragana and Katakana go together as "Hrkt" (Kana). On
//! top of the scripts come a few tags for a language whose fonts need more
//! than the bare script: "Jpan" (Japanese), "Hans" and "Hant" (Chinese,
//! Simplified and Traditional), and "Urdu".

use serde::Serialize;
use std::collections::HashMap;
use std::sync::OnceLock;
use unicode_script::{Script, UnicodeScript};

/// How much of one script a font covers.
#[derive(Debug, Clone, Serialize)]
pub struct Cover {
    pub code: String,
    pub name: String,
    /// Characters of the script the font has, and how many Unicode lists.
    /// Both 0 for the language tags.
    pub count: u32,
    pub total: u32,
}

/// What the app calls a script where that differs from Unicode's own name.
const NAMES: [(&str, &str); 14] = [
    ("Hrkt", "Kana"),
    ("Hani", "Han (Kanji, Hanzi, Hanja)"),
    ("Jpan", "Japanese"),
    ("Hans", "Chinese (Simplified)"),
    ("Hant", "Chinese (Traditional)"),
    ("Hang", "Hangul (Korean)"),
    ("Deva", "Devanagari (Hindi, Marathi, Nepali)"),
    ("Beng", "Bengali (Bangla, Assamese)"),
    ("Arab", "Arabic"),
    ("Urdu", "Urdu"),
    ("Guru", "Gurmukhi (Punjabi)"),
    ("Ethi", "Ethiopic (Amharic, Tigrinya)"),
    ("Cans", "Canadian Aboriginal syllabics"),
    ("Mymr", "Myanmar (Burmese)"),
];

/// A line of text to show a script in. Scripts not listed here get a row of
/// their first letters (see `sample`).
const SAMPLES: [(&str, &str); 24] = [
    ("Grek", "Ξεσκεπάζω την ψυχοφθόρα βδελυγμία"),
    ("Cyrl", "Съешь же ещё этих мягких французских булок, да выпей чаю"),
    ("Hebr", "דג סקרן שט בים מאוכזב ולפתע מצא חברה"),
    ("Arab", "نص حكيم له سر قاطع وذو شأن عظيم مكتوب على ثوب أخضر"),
    ("Urdu", "اردو ہے جس کا نام ہمیں جانتے ہیں داغ"),
    ("Deva", "सभी मनुष्यों को गौरव और अधिकारों के मामले में जन्मजात स्वतन्त्रता और समानता प्राप्त है"),
    ("Beng", "সমস্ত মানুষ স্বাধীনভাবে সমান মর্যাদা এবং অধিকার নিয়ে জন্মগ্রহণ করে"),
    ("Knda", "ಎಲ್ಲಾ ಮಾನವರೂ ಸ್ವತಂತ್ರರಾಗಿಯೇ ಜನಿಸಿದ್ದಾರೆ"),
    ("Taml", "மனிதப் பிறவியினர் சகலரும் சுதந்திரமாகவே பிறக்கின்றனர்"),
    ("Telu", "మానవులెల్లరును జన్మతః స్వతంత్రులును సమానులును నగుదురు"),
    ("Mlym", "മനുഷ്യരെല്ലാവരും തുല്യാവകാശങ്ങളോടും അന്തസ്സോടും സ്വാതന്ത്ര്യത്തോടുംകൂടി ജനിച്ചിട്ടുള്ളവരാണ്"),
    ("Gujr", "પ્રતિષ્ઠા અને અધિકારોની દૃષ્ટિએ સર્વ માનવો જન્મથી સ્વતંત્ર અને સમાન હોય છે"),
    ("Guru", "ਸਾਰਾ ਮਨੁੱਖੀ ਪਰਿਵਾਰ ਆਪਣੀ ਮਹਿਮਾ, ਸ਼ਾਨ ਅਤੇ ਹੱਕਾਂ ਦੇ ਪੱਖੋਂ ਜਨਮ ਤੋਂ ਹੀ ਆਜ਼ਾਦ ਹੈ"),
    ("Thai", "มนุษย์ทั้งหลายเกิดมามีอิสระและเสมอภาคกันในเกียรติศักดิ์และสิทธิ"),
    ("Jpan", "あのイーハトーヴォのすきとおった風、夏でも底に冷たさをもつ青いそら"),
    ("Hrkt", "いろはにほへと ちりぬるを アイウエオ カキクケコ"),
    ("Hani", "天地人 日月星 山川草木 春夏秋冬 上下左右"),
    ("Hans", "人人生而自由，在尊严和权利上一律平等"),
    ("Hant", "人人生而自由，在尊嚴和權利上一律平等"),
    ("Hang", "모든 인간은 태어날 때부터 자유로우며 그 존엄과 권리에 있어 동등하다"),
    ("Armn", "Բոլոր մարդիկ ծնվում են ազատ ու հավասար իրենց արժանապատվությամբ ու իրավունքներով"),
    ("Geor", "ყველა ადამიანი იბადება თავისუფალი და თანასწორი თავისი ღირსებითა და უფლებებით"),
    ("Ethi", "የሰው ልጅ ሁሉ ሲወለድ ነጻና በክብርና በመብትም እኩልነት ያለው ነው"),
    ("Latn", ""), // the app's own sample text
];

/// Where a script's plain letters start, for scripts whose first characters
/// are marks that cannot stand alone.
const LETTERS_FROM: [(&str, u32); 12] = [
    ("Orya", 0x0B15), ("Sinh", 0x0D9A), ("Khmr", 0x1780), ("Laoo", 0x0E81), ("Mymr", 0x1000), ("Tibt", 0x0F40),
    ("Mong", 0x1820), ("Syrc", 0x0712), ("Thaa", 0x0780), ("Tfng", 0x2D30), ("Nkoo", 0x07CA), ("Cans", 0x1401),
];

// Characters that tell the three Han traditions apart: written this way in
// one and not found in fonts made only for the others.
const SIMPLIFIED: &str = "们这说时发过进动问对经现开长东车书见语请让认门马鱼鸟电话头买卖";
const TRADITIONAL: &str = "們這說時發過進動問對經現開長東車書見語請讓認門馬魚鳥電話頭買賣";
/// Everyday Chinese words that old Japanese fonts, which do have most
/// traditional forms, leave out.
const CHINESE_WORDS: &str = "你她您嗎啊啦";
const JAPANESE: &str = "広図駅売読楽気円黒続県経済権鉄転観変単営桜働込峠畑辻";
/// Letters Urdu needs on top of the Arabic alphabet.
const URDU: &str = "ٹڈڑںھہیےکگپچژ";

fn code_of(s: Script) -> Option<&'static str> {
    match s {
        Script::Common | Script::Inherited | Script::Unknown => None,
        Script::Hiragana | Script::Katakana => Some("Hrkt"),
        s => Some(s.short_name()),
    }
}

struct Known {
    /// How many characters Unicode lists per script.
    totals: HashMap<&'static str, u32>,
    names: HashMap<&'static str, String>,
    /// The first letters of each script, for a sample line.
    letters: HashMap<&'static str, String>,
}

fn known() -> &'static Known {
    static K: OnceLock<Known> = OnceLock::new();
    K.get_or_init(|| {
        let mut k = Known { totals: HashMap::new(), names: HashMap::new(), letters: HashMap::new() };
        let mut taken: HashMap<&'static str, u32> = HashMap::new();
        for c in (0..=0x10FFFFu32).filter_map(char::from_u32) {
            let s = c.script();
            let Some(code) = code_of(s) else { continue };
            *k.totals.entry(code).or_default() += 1;
            k.names.entry(code).or_insert_with(|| s.full_name().replace('_', " "));
            let from = LETTERS_FROM.iter().find(|e| e.0 == code).map_or(0, |e| e.1);
            let n = taken.entry(code).or_default();
            if *n < 20 && c as u32 >= from && c.is_alphabetic() {
                *n += 1;
                let line = k.letters.entry(code).or_default();
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push(c);
            }
        }
        for (code, name) in NAMES {
            k.names.insert(code, name.to_string());
        }
        k
    })
}

fn name_of(code: &str) -> String {
    known().names.get(code).cloned().unwrap_or_else(|| code.to_string())
}

/// Every tag the app knows: (code, name, sample text), sorted by name. An
/// empty sample means the app's own sample text.
pub fn table() -> Vec<(String, String, String)> {
    let k = known();
    let mut out: Vec<(String, String, String)> = k
        .names
        .iter()
        .map(|(code, name)| {
            let sample = match SAMPLES.iter().find(|e| e.0 == *code) {
                Some(e) => e.1.to_string(),
                None => k.letters.get(code).cloned().unwrap_or_default(),
            };
            (code.to_string(), name.clone(), sample)
        })
        .collect();
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}

/// The scripts a font covers well enough to set text in, the one it is
/// mainly made for first. `map` is the font's sorted (character, glyph)
/// list; `codepages` is what its OS/2 table says it was made for, if it says.
///
/// A few stray characters do not count: plenty of Latin fonts have a π and
/// an Ω, and that does not make them Greek.
pub fn detect(map: &[(u32, u16)], codepages: Option<u32>) -> Vec<Cover> {
    let k = known();
    let mut counts: HashMap<&'static str, u32> = HashMap::new();
    let (mut hira, mut kata) = (0u32, 0u32);
    for c in map.iter().filter_map(|e| char::from_u32(e.0)) {
        let s = c.script();
        match s {
            Script::Hiragana => hira += 1,
            Script::Katakana => kata += 1,
            _ => {}
        }
        if let Some(code) = code_of(s) {
            *counts.entry(code).or_default() += 1;
        }
    }
    let mut found: Vec<(&'static str, u32)> = counts
        .into_iter()
        .filter(|&(code, n)| {
            let total = k.totals.get(code).copied().unwrap_or(0);
            match code {
                "Hani" => n >= 300,
                "Hrkt" => hira >= 50 || kata >= 50,
                _ => n >= 24.min((total + 1) / 2),
            }
        })
        .collect();
    found.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    let has = |code: &str| found.iter().any(|e| e.0 == code);

    // The share of a list of telling characters that the font has.
    let share = |chars: &str| {
        let all = chars.chars().count() as f32;
        chars.chars().filter(|c| map.binary_search_by_key(&(*c as u32), |e| e.0).is_ok()).count() as f32 / all
    };
    let mut tags: Vec<&'static str> = Vec::new();
    if has("Hani") {
        // A font says which Han tradition it is made for in its OS/2 table
        // (Japan, PRC, Big5). One that says nothing is judged by what it has.
        let claim = |bit: u32| codepages.map_or(false, |c| c & (1 << bit) != 0);
        let silent = !(claim(17) || claim(18) || claim(20));
        if has("Hrkt") && share(JAPANESE) >= 0.9 && (silent || claim(17)) {
            tags.push("Jpan");
        }
        if share(SIMPLIFIED) >= 0.9 && (silent || claim(18)) {
            tags.push("Hans");
        }
        if share(TRADITIONAL) >= 0.9 && (claim(20) || (silent && share(CHINESE_WORDS) >= 0.6)) {
            tags.push("Hant");
        }
    }
    if has("Arab") && share(URDU) >= 0.9 {
        tags.push("Urdu");
    }

    // What the font is mainly for: a language tag, else its largest script.
    // Nearly every font carries basic Latin along, so another script wins
    // from Latin, Greek and Cyrillic unless the font has far more Latin
    // than the basics, as the large fonts that come with Windows do.
    let companion = |code: &str| matches!(code, "Latn" | "Grek" | "Cyrl");
    let latin = found.iter().find(|e| e.0 == "Latn").map_or(0, |e| e.1);
    let main: Option<&'static str> = tags
        .iter()
        .copied()
        .find(|t| *t != "Urdu")
        .or_else(|| (has("Hang") && has("Hani")).then_some("Hang"))
        .or_else(|| found.iter().find(|e| !companion(e.0) && (latin <= 230 || e.1 > latin)).map(|e| e.0))
        .or_else(|| found.first().map(|e| e.0));

    let cover = |code: &'static str, count: u32| Cover { code: code.to_string(), name: name_of(code), count, total: if count > 0 { k.totals.get(code).copied().unwrap_or(0) } else { 0 } };
    let mut out: Vec<Cover> = tags.iter().map(|t| cover(t, 0)).chain(found.iter().map(|e| cover(e.0, e.1))).collect();
    if let Some(i) = main.and_then(|m| out.iter().position(|c| c.code == m)) {
        let m = out.remove(i);
        out.insert(0, m);
    }
    out
}

/// The scripts of a family, from the lists of its faces (each as stored in
/// the index: codes with spaces between, the main one first). The family's
/// main script, the one most of its faces are mainly for, comes first.
pub fn for_family<'a>(faces: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut mains: HashMap<&str, usize> = HashMap::new();
    let mut all: HashMap<&str, usize> = HashMap::new();
    for list in faces {
        for (i, code) in list.split(' ').filter(|c| !c.is_empty()).enumerate() {
            if i == 0 {
                *mains.entry(code).or_default() += 1;
            }
            *all.entry(code).or_default() += 1;
        }
    }
    let main = mains.iter().max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0))).map(|e| *e.0);
    let mut out: Vec<(&str, usize)> = all.into_iter().collect();
    out.sort_by(|a, b| (Some(b.0) == main).cmp(&(Some(a.0) == main)).then(b.1.cmp(&a.1)).then(a.0.cmp(b.0)));
    out.into_iter().map(|e| e.0.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map_of(ranges: &[(u32, u32)], extra: &str) -> Vec<(u32, u16)> {
        let mut m: Vec<(u32, u16)> = ranges.iter().flat_map(|r| r.0..=r.1).chain(extra.chars().map(|c| c as u32)).map(|c| (c, 1)).collect();
        m.sort_unstable();
        m.dedup();
        m
    }
    fn codes(map: &[(u32, u16)], cp: Option<u32>) -> Vec<String> {
        detect(map, cp).into_iter().map(|c| c.code).collect()
    }

    #[test]
    fn tells_scripts_from_stray_characters() {
        // Basic Latin with a handful of Greek letters for maths.
        assert_eq!(codes(&map_of(&[(0x20, 0x7E), (0xA0, 0xFF)], "πΩμΔΣαβγ"), None), ["Latn"]);
        // A Kannada font that carries basic Latin along is mainly Kannada.
        assert_eq!(codes(&map_of(&[(0x20, 0x7E), (0x0C80, 0x0CF3)], ""), None), ["Knda", "Latn"]);
        // Latin, Greek and Cyrillic together: Latin is the main one.
        assert_eq!(codes(&map_of(&[(0x20, 0x24F), (0x391, 0x3C9), (0x410, 0x44F)], ""), None)[0], "Latn");
        assert!(codes(&map_of(&[(0x5D0, 0x5EA)], ""), None) == ["Hebr"]);
        // A large Latin font that also has Armenian stays a Latin font.
        assert_eq!(codes(&map_of(&[(0x20, 0x24F), (0x531, 0x586)], ""), None), ["Latn", "Armn"]);
        assert!(codes(&map_of(&[(0x3041, 0x3093), (0x30A1, 0x30F6)], ""), None) == ["Hrkt"]);
    }

    #[test]
    fn tells_the_han_traditions_apart() {
        let han = (0x4E00, 0x9FA5); // has every probe character
        let kana = (0x3041, 0x30F6);
        // Says nothing about itself: everything it can set.
        assert_eq!(codes(&map_of(&[han, kana], ""), None), ["Jpan", "Hans", "Hant", "Hani", "Hrkt"]);
        // Says it is made for the PRC.
        assert_eq!(codes(&map_of(&[han, kana], ""), Some(1 << 18)), ["Hans", "Hani", "Hrkt"]);
        assert_eq!(codes(&map_of(&[han, kana], ""), Some(1 << 17))[0], "Jpan");
        assert_eq!(codes(&map_of(&[han], ""), Some(1 << 20))[0], "Hant");
        // Arabic with and without the Urdu letters.
        assert_eq!(codes(&map_of(&[(0x621, 0x64A)], ""), None), ["Arab"]);
        assert_eq!(codes(&map_of(&[(0x621, 0x64A)], URDU), None), ["Arab", "Urdu"]);
    }

    #[test]
    fn a_family_lists_every_script_of_its_faces() {
        assert_eq!(for_family(["Knda Latn", "Knda Latn", "Latn"].into_iter()), ["Knda", "Latn"]);
        assert_eq!(for_family(["Latn Grek", "Latn", ""].into_iter()), ["Latn", "Grek"]);
        assert!(for_family([""].into_iter()).is_empty());
    }

    #[test]
    fn knows_every_script_by_name() {
        let t = table();
        assert!(t.len() > 150);
        assert!(t.iter().any(|e| e.0 == "Knda" && e.1 == "Kannada" && !e.2.is_empty()));
        assert!(t.iter().any(|e| e.0 == "Runr" && e.2.starts_with('ᚠ')));
        assert!(t.iter().all(|e| !e.1.is_empty()));
    }
}
