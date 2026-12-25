//! Font Fumbler core: font metadata, the local index, and folder scanning.
//! No UI dependencies, so it can be built and tested on its own.

pub mod bdf;
pub mod blocks;
pub mod formats;
pub mod fumble;
pub mod group;
pub mod meta;
pub mod scan;
pub mod scripts;
pub mod sort;
pub mod themes;

use anyhow::Result;
use rusqlite::{params, Connection};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

/// 3: families grouped without style words. 4: symbol fonts, repair drops
/// extra tables. 5: repair fixes glyph boxes. 6: a style name that is not a
/// weight, width or slant makes a family of its own; repair rewrites `post`.
/// 7: that rule is replaced by grouping on name plus origin (see `group`).
/// 8: monospaced is measured from glyph widths, so every file is read again.
/// 9: width words ("Narrow", "XNar", "Condensed") no longer split a family.
/// 10: broken composite glyphs are a health check and scripts are detected,
/// so every file is read again.
const INDEX_VERSION: i64 = 10;

pub const FONT_EXTENSIONS: [&str; 7] = ["ttf", "otf", "ttc", "otc", "woff", "woff2", "bdf"];

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS folders(
  id INTEGER PRIMARY KEY, path TEXT UNIQUE NOT NULL);
CREATE TABLE IF NOT EXISTS files(
  id INTEGER PRIMARY KEY,
  folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
  path TEXT UNIQUE NOT NULL, mtime INTEGER NOT NULL, size INTEGER NOT NULL, error TEXT);
CREATE TABLE IF NOT EXISTS faces(
  id INTEGER PRIMARY KEY,
  file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
  face_index INTEGER NOT NULL, family TEXT NOT NULL, family_key TEXT NOT NULL,
  subfamily TEXT, full_name TEXT, postscript TEXT,
  weight INTEGER, width INTEGER, italic INTEGER, mono INTEGER, variable INTEGER,
  wght_min INTEGER, wght_max INTEGER, ital_axis INTEGER, slnt_min REAL, category TEXT);
CREATE INDEX IF NOT EXISTS faces_family ON faces(family_key);
CREATE INDEX IF NOT EXISTS faces_file ON faces(file_id);
CREATE INDEX IF NOT EXISTS files_folder ON files(folder_id);
CREATE TABLE IF NOT EXISTS collections(
  id INTEGER PRIMARY KEY, name TEXT UNIQUE NOT NULL, pos INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS family_tags(
  collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
  family_key TEXT NOT NULL, PRIMARY KEY(collection_id, family_key));
CREATE TABLE IF NOT EXISTS family_override(
  family_key TEXT PRIMARY KEY, category TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS family_meta(
  family_key TEXT PRIMARY KEY, approved INTEGER NOT NULL DEFAULT 0, license TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS face_override(
  ident TEXT PRIMARY KEY, family_name TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS family_alias(
  name_key TEXT PRIMARY KEY, family_name TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS installed(
  path TEXT PRIMARY KEY, mtime INTEGER NOT NULL, size INTEGER NOT NULL, family_keys TEXT NOT NULL);
";

fn has_column(conn: &Connection, table: &str, column: &str) -> Result<bool> {
    Ok(conn.prepare(&format!("SELECT 1 FROM pragma_table_info('{table}') WHERE name=?1"))?.exists([column])?)
}

pub(crate) fn connect(db_path: &Path) -> Result<Connection> {
    let conn = Connection::open(db_path)?;
    conn.busy_timeout(std::time::Duration::from_secs(30))?;
    conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;")?;
    conn.execute_batch(SCHEMA)?;
    // Health checks were added later. Older indexes get the column, and every
    // file is marked as changed so the next scan reads it once more.
    if !has_column(&conn, "faces", "health")? {
        conn.execute_batch("ALTER TABLE faces ADD COLUMN health INTEGER; UPDATE files SET mtime=-1;")?;
    }
    // Whether the preview could load the face: 1 yes, 2 only after repair,
    // 3 no. Empty until the app has tried.
    if !has_column(&conn, "faces", "loads")? {
        conn.execute_batch("ALTER TABLE faces ADD COLUMN loads INTEGER;")?;
    }
    // Who made a face, and the name that identifies it for manual grouping.
    // Origins need the files read once more.
    if !has_column(&conn, "faces", "origin")? {
        conn.execute_batch("ALTER TABLE faces ADD COLUMN origin TEXT; ALTER TABLE faces ADD COLUMN ident TEXT; ALTER TABLE faces ADD COLUMN family_name TEXT; UPDATE files SET mtime=-1;")?;
    }
    // Which scripts a face covers (see `scripts`); read from the files anew.
    if !has_column(&conn, "faces", "scripts")? {
        conn.execute_batch("ALTER TABLE faces ADD COLUMN scripts TEXT; UPDATE files SET mtime=-1;")?;
    }
    if !has_column(&conn, "faces", "blocks")? {
        conn.execute_batch("ALTER TABLE faces ADD COLUMN blocks TEXT; UPDATE files SET mtime=-1;")?;
    }
    if !has_column(&conn, "family_meta", "link")? {
        conn.execute_batch("ALTER TABLE family_meta ADD COLUMN link TEXT NOT NULL DEFAULT '';")?;
    }
    // The library font a collection's label is shown in (a family key), if any.
    if !has_column(&conn, "collections", "font")? {
        conn.execute_batch("ALTER TABLE collections ADD COLUMN font TEXT NOT NULL DEFAULT '';")?;
    }
    // Which style of that family: t, r, b or i (thin, regular, bold, italic).
    if !has_column(&conn, "collections", "style")? {
        conn.execute_batch("ALTER TABLE collections ADD COLUMN style TEXT NOT NULL DEFAULT '';")?;
    }
    // A colour of its own for a collection's dot and tags (#rrggbb), if any.
    if !has_column(&conn, "collections", "color")? {
        conn.execute_batch("ALTER TABLE collections ADD COLUMN color TEXT NOT NULL DEFAULT '';")?;
    }
    Ok(conn)
}

const STYLE_WORDS: [&str; 22] = [
    "Thin", "Hairline", "ExtraLight", "UltraLight", "Light", "Regular", "Normal", "Roman", "Book", "Medium",
    "SemiBold", "DemiBold", "Demi", "Bold", "ExtraBold", "UltraBold", "Heavy", "Black", "ExtraBlack", "UltraBlack",
    "Italic", "Oblique",
];

/// Words for how wide a design is. Foundries often publish each width as a
/// family of its own ("Aspira XNar", "Aspira Wide"); here they are styles.
const WIDTH_WORDS: [&str; 12] = [
    "Narrow", "Nar", "Condensed", "Cond", "Cn", "Compressed", "Compact", "Extended", "Ext", "Expanded", "Wide",
    "Wd",
];
const WIDTH_PREFIXES: [&str; 7] = ["x", "xx", "xxx", "extra", "ultra", "semi", "demi"];

/// "Narrow", "XNar", "XXNarrow", "ExtraCondensed", "SemiWide" ...
pub(crate) fn is_width_word(token: &str) -> bool {
    let lower = token.to_lowercase();
    let is = |s: &str| WIDTH_WORDS.iter().any(|w| w.to_lowercase() == s);
    is(&lower) || WIDTH_PREFIXES.iter().any(|p| lower.strip_prefix(p).is_some_and(|rest| is(rest)))
}

/// If a word is a style word, or several run together ("BoldItalic",
/// "ExtraLightItalic"), returns it as separate words.
fn style_words(token: &str) -> Option<Vec<String>> {
    if is_width_word(token) {
        return Some(vec![token.to_string()]);
    }
    let lower = token.to_lowercase();
    if STYLE_WORDS.iter().any(|w| w.to_lowercase() == lower) {
        return Some(vec![token.to_string()]);
    }
    let mut by_len: Vec<&str> = STYLE_WORDS.to_vec();
    by_len.sort_by_key(|w| std::cmp::Reverse(w.len()));
    let (mut rest, mut out) = (lower.as_str(), Vec::new());
    while !rest.is_empty() {
        let word = by_len.iter().find(|w| rest.starts_with(&w.to_lowercase()))?;
        out.push(word.to_string());
        rest = &rest[word.len()..];
    }
    (out.len() > 1).then_some(out)
}
const STYLE_PREFIXES: [&str; 4] = ["extra", "ultra", "semi", "demi"];

/// Older fonts put the weight in the family name ("Foo Light", "Foo-Black"),
/// which would list every weight as its own family. This splits such a name
/// into the real family and the style words on its end:
/// "Foo Sans Extra Bold Italic" -> ("Foo Sans", "Extra Bold Italic").
pub fn split_family(name: &str) -> (String, String) {
    let name = name.trim();
    let is_sep = |c: char| c == ' ' || c == '-' || c == '_';
    let mut toks: Vec<(usize, &str)> = Vec::new();
    let mut start = None;
    for (i, c) in name.char_indices() {
        match (is_sep(c), start) {
            (true, Some(s)) => { toks.push((s, &name[s..i])); start = None; }
            (false, None) => start = Some(i),
            _ => {}
        }
    }
    if let Some(s) = start {
        toks.push((s, &name[s..]));
    }
    let mut end = toks.len();
    let mut style: Vec<String> = Vec::new();
    while end > 1 {
        let Some(words) = style_words(toks[end - 1].1) else { break };
        end -= 1;
        style.splice(0..0, words);
        let before = if end > 1 { toks[end - 1].1.to_lowercase() } else { String::new() };
        let width = is_width_word(toks[end].1);
        if STYLE_PREFIXES.contains(&before.as_str()) || (width && WIDTH_PREFIXES.contains(&before.as_str())) {
            end -= 1;
            style.insert(0, toks[end].1.to_string());
        }
    }
    if end == toks.len() {
        return (name.to_string(), String::new());
    }
    let base = name[..toks[end].0].trim_end_matches(is_sep).to_string();
    (base, style.join(" "))
}

/// The name fonts are grouped by before their origin is looked at: the
/// family name without trailing style words, in lower case.
pub fn family_key(family: &str) -> String {
    split_family(family).0.to_lowercase()
}

/// Style name to show: the words split off the family name plus the font's
/// own subfamily ("Light" + "Italic" -> "Light Italic").
fn style_name(suffix: &str, subfamily: &str) -> String {
    let plain = ["regular", "roman", "normal", "book", ""];
    // Some converted fonts carry a symbol instead of a style name.
    let subfamily = if subfamily.chars().any(|c| c.is_alphanumeric()) { subfamily } else { "" };
    let (sl, bl) = (suffix.to_lowercase(), subfamily.trim().to_lowercase());
    if suffix.is_empty() {
        if bl.is_empty() { "Regular".to_string() } else { subfamily.trim().to_string() }
    } else if plain.contains(&bl.as_str()) || bl.contains(&sl) {
        if bl.contains(&sl) { subfamily.trim().to_string() } else { suffix.to_string() }
    } else if sl.contains(&bl) {
        suffix.to_string()
    } else {
        format!("{suffix} {}", subfamily.trim())
    }
}

/// Weight named by a style string, for fonts that say "Light" in the name
/// but leave the weight field at its default of 400.
pub(crate) fn weight_from_style(style: &str) -> Option<u16> {
    let s: String = style.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    let table: [(&str, u16); 16] = [
        ("extralight", 200), ("ultralight", 200), ("thin", 100), ("hairline", 100), ("semibold", 600), ("demibold", 600),
        ("extrabold", 800), ("ultrabold", 800), ("extrablack", 950), ("ultrablack", 950), ("black", 900), ("heavy", 900),
        ("bold", 700), ("demi", 600), ("medium", 500), ("light", 300),
    ];
    table.iter().find(|(w, _)| s.contains(w)).map(|(_, n)| *n)
}

/// Applies the family split, style name and weight fix to one face.
fn tidy(family: &str, face: &mut Face) -> String {
    let (base, suffix) = split_family(family);
    // A style name that merely repeats the family says nothing.
    let sub = if face.subfamily.trim().to_lowercase() == base.to_lowercase() { "" } else { face.subfamily.as_str() };
    face.subfamily = style_name(&suffix, sub);
    if !face.variable && face.weight == 400 {
        if let Some(w) = weight_from_style(&face.subfamily) {
            face.weight = w;
            face.wght_min = w;
            face.wght_max = w;
        }
    }
    base
}

#[derive(Debug, Clone, Serialize)]
pub struct Folder {
    pub id: i64,
    pub path: String,
    pub files: i64,
    pub families: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Collection {
    pub id: i64,
    pub name: String,
    /// Key of the library family its label is shown in; empty for the app's own font.
    pub font: String,
    /// Which style of that family: "t", "r", "b" or "i"; empty means regular.
    pub style: String,
    /// Its own colour as #rrggbb; empty for the app's accent colour.
    pub color: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Face {
    pub id: i64,
    pub path: String,
    pub index: u32,
    pub folder_id: i64,
    pub subfamily: String,
    pub weight: u16,
    pub width: u16,
    pub italic: bool,
    pub variable: bool,
    pub wght_min: u16,
    pub wght_max: u16,
    pub ital_axis: bool,
    pub slnt_min: f32,
    /// Preview result: 1 loads, 2 loads after repair, 3 does not load.
    pub loads: Option<u8>,
    /// Put in its family by hand rather than by the automatic grouping.
    pub manual: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Family {
    pub key: String,
    pub name: String,
    pub category: String,
    /// True when the category was set by hand rather than read from the font.
    pub category_manual: bool,
    pub collections: Vec<i64>,
    /// Health-check bits of all its files together (see `meta::health`),
    /// or -1 while the files have not been checked yet.
    pub health: i64,
    /// Marked as OK by hand.
    pub approved: bool,
    /// License note added by hand.
    pub license: String,
    /// Link added by hand (license or source page).
    pub link: String,
    /// A font with this family name is installed on this PC.
    pub installed: bool,
    /// Codes of the scripts its fonts cover (see `scripts`), the one the
    /// family is mainly made for first.
    pub scripts: Vec<String>,
    /// The Unicode blocks its fonts cover (see `blocks`), each as its first
    /// position.
    pub blocks: Vec<u32>,
    pub faces: Vec<Face>,
}

/// A font file opened directly (Open with, or dropped on the window).
#[derive(Debug, Clone, Serialize)]
pub struct Loose {
    /// Set when the file is already in the library: the family it belongs to.
    pub key: Option<String>,
    pub name: String,
    pub category: String,
    pub dir: String,
    pub faces: Vec<Face>,
}

pub struct Library {
    pub(crate) conn: Connection,
    /// Folders whose .fumble file has been read this session. Only those
    /// are written back, so a file is never replaced before it was read.
    pub(crate) synced: std::collections::HashSet<i64>,
}

impl Library {
    pub fn open(db_path: &Path) -> Result<Self> {
        let mut lib = Self { conn: connect(db_path)?, synced: Default::default() };
        lib.migrate()?;
        Ok(lib)
    }

    /// Families are grouped by their name without trailing style words.
    /// When that rule changes, this re-keys what is already indexed, so
    /// nothing has to be read again and collections keep their fonts.
    fn migrate(&mut self) -> Result<()> {
        let version: i64 = self.conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version >= INDEX_VERSION {
            return Ok(());
        }
        self.regroup_carrying()?;
        let tx = self.conn.transaction()?;
        tx.execute_batch("DELETE FROM installed")?; // family names are worked out afresh at the next scan
        if version < 10 {
            tx.execute_batch("UPDATE files SET mtime=-1")?; // read every file again
        }
        tx.commit()?;
        self.retry_unloadable()
    }

    /// Works out the families afresh, and lets collections, OK flags and
    /// categories follow the fonts to wherever they end up.
    pub(crate) fn regroup_carrying(&mut self) -> Result<()> {
        let before: Vec<(i64, String)> = {
            let mut st = self.conn.prepare("SELECT id, family_key FROM faces")?;
            let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        group::regroup(&mut self.conn)?;
        let mut moves: BTreeMap<String, std::collections::BTreeSet<String>> = BTreeMap::new();
        {
            let mut st = self.conn.prepare("SELECT family_key FROM faces WHERE id=?1")?;
            for (id, old) in before {
                let new: String = st.query_row([id], |r| r.get(0))?;
                moves.entry(old).or_default().insert(new);
            }
        }
        let tx = self.conn.transaction()?;
        for (old, news) in moves {
            for new in news.iter().filter(|n| **n != old) {
                tx.execute("INSERT OR IGNORE INTO family_tags(collection_id, family_key) SELECT collection_id, ?1 FROM family_tags WHERE family_key=?2", params![new, old])?;
                tx.execute("UPDATE collections SET font=?1 WHERE font=?2", params![new, old])?;
                tx.execute("INSERT OR IGNORE INTO family_override(family_key, category) SELECT ?1, category FROM family_override WHERE family_key=?2", params![new, old])?;
                tx.execute("INSERT OR IGNORE INTO family_meta(family_key, approved, license, link) SELECT ?1, approved, license, link FROM family_meta WHERE family_key=?2", params![new, old])?;
            }
            if !news.contains(&old) {
                for table in ["family_tags", "family_override", "family_meta"] {
                    tx.execute(&format!("DELETE FROM {table} WHERE family_key=?1"), [&old])?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Each time the app learns to repair or read more kinds of broken font,
    /// `INDEX_VERSION` goes up and this runs once: fonts written off as
    /// unloadable get another try, and files that seemed to have no
    /// characters are read again.
    fn retry_unloadable(&self) -> Result<()> {
        self.conn.execute_batch(&format!(
            "UPDATE faces SET loads=NULL WHERE loads=3;
             UPDATE files SET mtime=-1 WHERE id IN (SELECT file_id FROM faces WHERE health & 2);
             PRAGMA user_version={INDEX_VERSION};"
        ))?;
        Ok(())
    }

    /// Reads a font file that may or may not be in the library.
    pub fn read_loose(&self, path: &str) -> Result<Loose> {
        let p = Path::new(path);
        let data = formats::read(p)?.data;
        let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let metas = meta::read_faces(&data, &stem)?;
        let key: Option<String> = self
            .conn
            .query_row("SELECT a.family_key FROM faces a JOIN files f ON f.id=a.file_id WHERE f.path=?1 LIMIT 1", [path], |r| r.get(0))
            .ok();
        let mut name = String::new();
        let category = metas[0].category.clone();
        let faces = metas
            .into_iter()
            .map(|m| {
                let mut face = Face {
                    id: 0, path: path.to_string(), index: m.index, folder_id: 0, subfamily: m.subfamily, weight: m.weight,
                    width: m.width, italic: m.italic, variable: m.variable, wght_min: m.wght_min, wght_max: m.wght_max,
                    ital_axis: m.ital_axis, slnt_min: m.slnt_min, loads: None, manual: false,
                };
                let base = tidy(&m.family, &mut face);
                if name.is_empty() {
                    name = base;
                }
                face
            })
            .collect();
        Ok(Loose { key, name, category, dir: p.parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default(), faces })
    }

    pub fn folders(&self) -> Result<Vec<Folder>> {
        let mut st = self.conn.prepare(
            "SELECT f.id, f.path,
               (SELECT COUNT(*) FROM files WHERE folder_id=f.id AND error IS NULL),
               (SELECT COUNT(DISTINCT family_key) FROM faces JOIN files ON files.id=faces.file_id WHERE files.folder_id=f.id)
             FROM folders f ORDER BY f.id",
        )?;
        let rows = st.query_map([], |r| Ok(Folder { id: r.get(0)?, path: r.get(1)?, files: r.get(2)?, families: r.get(3)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn add_folder(&self, path: &str) -> Result<i64> {
        let path = path.trim().trim_end_matches(['\\', '/']);
        anyhow::ensure!(!path.is_empty(), "empty folder path");
        self.conn.execute("INSERT OR IGNORE INTO folders(path) VALUES(?1)", [path])?;
        Ok(self.conn.query_row("SELECT id FROM folders WHERE path=?1", [path], |r| r.get(0))?)
    }

    pub fn remove_folder(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM folders WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn folder_path(&self, id: i64) -> Result<String> {
        Ok(self.conn.query_row("SELECT path FROM folders WHERE id=?1", [id], |r| r.get(0))?)
    }

    pub fn has_file(&self, path: &str) -> Result<bool> {
        Ok(self.conn.query_row("SELECT EXISTS(SELECT 1 FROM files WHERE path=?1)", [path], |r| r.get(0))?)
    }

    pub fn collections(&self) -> Result<Vec<Collection>> {
        let mut st = self.conn.prepare("SELECT id, name, font, style, color FROM collections ORDER BY pos, id")?;
        let rows = st.query_map([], |r| Ok(Collection { id: r.get(0)?, name: r.get(1)?, font: r.get(2)?, style: r.get(3)?, color: r.get(4)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn create_collection(&self, name: &str) -> Result<i64> {
        let name = name.trim();
        anyhow::ensure!(!name.is_empty(), "collection needs a name");
        self.conn.execute(
            "INSERT INTO collections(name, pos) VALUES(?1, (SELECT COALESCE(MAX(pos),0)+1 FROM collections))",
            [name],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn rename_collection(&self, id: i64, name: &str) -> Result<()> {
        let name = name.trim();
        anyhow::ensure!(!name.is_empty(), "collection needs a name");
        self.conn.execute("UPDATE collections SET name=?2 WHERE id=?1", params![id, name])?;
        Ok(())
    }

    /// Sets the library family a collection's label is shown in; an empty
    /// key goes back to the app's own font.
    /// `style` picks the family's thin, regular, bold or italic ("t", "r",
    /// "b", "i"; empty for regular).
    pub fn set_collection_font(&self, id: i64, font: &str, style: &str) -> Result<()> {
        anyhow::ensure!(matches!(style, "" | "t" | "r" | "b" | "i"), "not a style");
        self.conn.execute("UPDATE collections SET font=?2, style=?3 WHERE id=?1", params![id, font, style])?;
        Ok(())
    }

    /// Gives a collection a colour of its own (#rrggbb); an empty string
    /// goes back to the app's accent colour.
    pub fn set_collection_color(&self, id: i64, color: &str) -> Result<()> {
        let hex = color.strip_prefix('#').unwrap_or("x");
        anyhow::ensure!(color.is_empty() || (hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit())), "not a colour");
        self.conn.execute("UPDATE collections SET color=?2 WHERE id=?1", params![id, color])?;
        Ok(())
    }

    /// Stores a hand-made order: collections come back in the order of `ids`.
    pub fn reorder_collections(&mut self, ids: &[i64]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for (i, id) in ids.iter().enumerate() {
            tx.execute("UPDATE collections SET pos=?2 WHERE id=?1", params![id, i as i64 + 1])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn delete_collection(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM collections WHERE id=?1", [id])?;
        Ok(())
    }

    /// Adds families to a collection; returns how many were newly added.
    pub fn tag(&mut self, collection_id: i64, keys: &[String]) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let mut added = 0;
        for k in keys {
            added += tx.execute("INSERT OR IGNORE INTO family_tags(collection_id, family_key) VALUES(?1, ?2)", params![collection_id, k])?;
        }
        tx.commit()?;
        Ok(added)
    }

    pub fn untag(&self, collection_id: i64, key: &str) -> Result<()> {
        self.conn.execute("DELETE FROM family_tags WHERE collection_id=?1 AND family_key=?2", params![collection_id, key])?;
        Ok(())
    }

    pub fn set_approved(&self, key: &str, approved: bool) -> Result<()> {
        self.conn.execute(
            "INSERT INTO family_meta(family_key, approved) VALUES(?1, ?2)
             ON CONFLICT(family_key) DO UPDATE SET approved=excluded.approved",
            params![key, approved],
        )?;
        Ok(())
    }

    pub fn set_license(&self, key: &str, license: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO family_meta(family_key, license) VALUES(?1, ?2)
             ON CONFLICT(family_key) DO UPDATE SET license=excluded.license",
            params![key, license.trim()],
        )?;
        Ok(())
    }

    pub fn set_link(&self, key: &str, link: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO family_meta(family_key, link) VALUES(?1, ?2)
             ON CONFLICT(family_key) DO UPDATE SET link=excluded.link",
            params![key, link.trim()],
        )?;
        Ok(())
    }

    /// Records whether the preview could load faces: (face id, 1 | 2 | 3).
    pub fn set_load_states(&mut self, items: &[(i64, u8)]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for (id, state) in items {
            tx.execute("UPDATE faces SET loads=?2 WHERE id=?1", params![id, state])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// `None` goes back to the category read from the font.
    pub fn set_category(&self, key: &str, category: Option<&str>) -> Result<()> {
        match category {
            Some(c) => self.conn.execute(
                "INSERT INTO family_override(family_key, category) VALUES(?1, ?2)
                 ON CONFLICT(family_key) DO UPDATE SET category=excluded.category",
                params![key, c],
            )?,
            None => self.conn.execute("DELETE FROM family_override WHERE family_key=?1", [key])?,
        };
        Ok(())
    }

    pub fn families(&self) -> Result<Vec<Family>> {
        let mut tags: HashMap<String, Vec<i64>> = HashMap::new();
        let mut st = self.conn.prepare("SELECT family_key, collection_id FROM family_tags")?;
        for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
            let (k, c) = row?;
            tags.entry(k).or_default().push(c);
        }
        let mut overrides: HashMap<String, String> = HashMap::new();
        let mut st = self.conn.prepare("SELECT family_key, category FROM family_override")?;
        for row in st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))? {
            let (k, c) = row?;
            overrides.insert(k, c);
        }

        let mut metas: HashMap<String, (bool, String, String)> = HashMap::new();
        let mut st = self.conn.prepare("SELECT family_key, approved, license, link FROM family_meta")?;
        for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))? {
            let (k, v) = row?;
            metas.insert(k, v);
        }
        let mut installed: std::collections::HashSet<String> = Default::default();
        let mut st = self.conn.prepare("SELECT family_keys FROM installed")?;
        for row in st.query_map([], |r| r.get::<_, String>(0))? {
            installed.extend(row?.split('\n').filter(|k| !k.is_empty()).map(str::to_string));
        }

        struct Acc {
            name: String,
            cats: HashMap<String, usize>,
            faces: Vec<Face>,
            health: Option<i64>,
            base_key: String,
            scripts: Vec<String>,
            blocks: Vec<String>,
        }
        let married: std::collections::HashSet<String> = {
            let mut st = self.conn.prepare("SELECT name_key FROM family_alias")?;
            let rows = st.query_map([], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let mut fams: BTreeMap<String, Acc> = BTreeMap::new();
        let mut st = self.conn.prepare(
            "SELECT a.id, f.path, a.face_index, f.folder_id, a.family, a.family_key, a.subfamily,
                    a.weight, a.width, a.italic, a.variable, a.wght_min, a.wght_max, a.ital_axis, a.slnt_min, a.category, a.health, a.loads, a.family_name,
                    EXISTS(SELECT 1 FROM face_override o WHERE o.ident=a.ident), a.scripts, a.blocks
             FROM faces a JOIN files f ON f.id=a.file_id
             ORDER BY a.family_key, a.italic, a.weight, a.width, f.path",
        )?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let key: String = r.get(5)?;
            let acc = fams.entry(key).or_insert_with(|| Acc { name: String::new(), cats: HashMap::new(), faces: Vec::new(), health: None, base_key: String::new(), scripts: Vec::new(), blocks: Vec::new() });
            acc.blocks.push(r.get::<_, Option<String>>(21)?.unwrap_or_default());
            acc.scripts.push(r.get::<_, Option<String>>(20)?.unwrap_or_default());
            if let Some(h) = r.get::<_, Option<i64>>(16)? {
                acc.health = Some(acc.health.unwrap_or(0) | h);
            }
            let raw_family: String = r.get(4)?;
            *acc.cats.entry(r.get::<_, String>(15)?).or_default() += 1;
            let mut face = Face {
                id: r.get(0)?,
                path: r.get(1)?,
                index: r.get(2)?,
                folder_id: r.get(3)?,
                subfamily: r.get::<_, Option<String>>(6)?.unwrap_or_default(),
                weight: r.get(7)?,
                width: r.get(8)?,
                italic: r.get(9)?,
                variable: r.get(10)?,
                wght_min: r.get(11)?,
                wght_max: r.get(12)?,
                ital_axis: r.get(13)?,
                slnt_min: r.get(14)?,
                loads: r.get(17)?,
                manual: r.get(19)?,
            };
            let base = tidy(&raw_family, &mut face);
            face.manual |= married.contains(&base.to_lowercase());
            acc.base_key = base.to_lowercase();
            if acc.name.is_empty() {
                acc.name = r.get::<_, Option<String>>(18)?.unwrap_or(base);
            }
            acc.faces.push(face);
        }

        let mut out: Vec<Family> = fams
            .into_iter()
            .map(|(key, mut acc)| {
                acc.faces.sort_by(|a, b| (a.italic, a.weight, a.width, &a.path, a.index).cmp(&(b.italic, b.weight, b.width, &b.path, b.index)));
                let inferred = acc
                    .cats
                    .iter()
                    .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
                    .map(|(c, _)| c.clone())
                    .unwrap_or_else(|| "uncategorized".into());
                let manual = overrides.get(&key).cloned();
                Family {
                    name: acc.name,
                    category_manual: manual.is_some(),
                    category: manual.unwrap_or(inferred),
                    collections: tags.remove(&key).unwrap_or_default(),
                    health: acc.health.unwrap_or(-1),
                    approved: metas.get(&key).map_or(false, |m| m.0),
                    license: metas.get(&key).map(|m| m.1.clone()).unwrap_or_default(),
                    link: metas.get(&key).map(|m| m.2.clone()).unwrap_or_default(),
                    installed: installed.contains(&key) || installed.contains(&acc.base_key),
                    scripts: scripts::for_family(acc.scripts.iter().map(String::as_str)),
                    blocks: blocks::for_family(acc.blocks.iter().map(String::as_str)),
                    faces: acc.faces,
                    key,
                }
            })
            .collect();
        out.sort_by(|a, b| a.key.cmp(&b.key));
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_style_words_off_family_names() {
        let t = |n: &str| { let (a, b) = split_family(n); (a, b) };
        assert_eq!(t("Foo Sans"), ("Foo Sans".into(), "".into()));
        assert_eq!(t("Foo Sans Light"), ("Foo Sans".into(), "Light".into()));
        assert_eq!(t("Foo Sans Extra Bold Italic"), ("Foo Sans".into(), "Extra Bold Italic".into()));
        assert_eq!(t("Foo-Black"), ("Foo".into(), "Black".into()));
        assert_eq!(t("Foo Condensed Bold"), ("Foo".into(), "Condensed Bold".into()));
        assert_eq!(t("Aspira XNar"), ("Aspira".into(), "XNar".into()));
        assert_eq!(t("Aspira XXNar Medium"), ("Aspira".into(), "XXNar Medium".into()));
        assert_eq!(t("Foo Sans Extra Condensed"), ("Foo Sans".into(), "Extra Condensed".into()));
        assert_eq!(t("Foo X Narrow Light"), ("Foo".into(), "X Narrow Light".into()));
        assert_eq!(t("Foo X Bold"), ("Foo X".into(), "Bold".into()));
        assert_eq!(t("Arial Narrow"), ("Arial".into(), "Narrow".into()));
        assert_eq!(t("Wide Latin"), ("Wide Latin".into(), "".into()));
        assert_eq!(t("Narrow"), ("Narrow".into(), "".into()));
        assert_eq!(t("Foo SemiCondensed-BoldItalic"), ("Foo".into(), "SemiCondensed Bold Italic".into()));
        assert_eq!(t("Black"), ("Black".into(), "".into()));
        assert_eq!(t("Bold Italic"), ("Bold".into(), "Italic".into()));
        assert_eq!(t("Franklin Gothic Demi"), ("Franklin Gothic".into(), "Demi".into()));
        assert_eq!(family_key("Arial Black"), "arial");
        assert_eq!(t("Gilroy-BoldItalic"), ("Gilroy".into(), "Bold Italic".into()));
        assert_eq!(t("Gilroy-Medium"), ("Gilroy".into(), "Medium".into()));
        assert_eq!(t("Foo ExtraLightItalic"), ("Foo".into(), "ExtraLight Italic".into()));
        assert_eq!(t("Foo Semi BoldItalic"), ("Foo".into(), "Semi Bold Italic".into()));
        assert_eq!(t("Foo Blackletter"), ("Foo Blackletter".into(), "".into()));
        assert_eq!(family_key("  Arial "), "arial");
    }

    #[test]
    fn builds_style_names_and_weights() {
        assert_eq!(style_name("Light", "Regular"), "Light");
        assert_eq!(style_name("Light", "Italic"), "Light Italic");
        assert_eq!(style_name("", "Bold Italic"), "Bold Italic");
        assert_eq!(style_name("Bold", "Bold Italic"), "Bold Italic");
        assert_eq!(style_name("Extra Bold Italic", "Italic"), "Extra Bold Italic");
        assert_eq!(style_name("Bold Italic", "\u{261e}"), "Bold Italic");
        assert_eq!(style_name("", "\u{261e}"), "Regular");
        assert_eq!(weight_from_style("Extra Light Italic"), Some(200));
        assert_eq!(weight_from_style("SemiBold"), Some(600));
        assert_eq!(weight_from_style("Italic"), None);
    }
}
