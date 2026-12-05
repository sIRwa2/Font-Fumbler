//! The `.fumble` file: collections, OK flags, license notes and hand-set
//! categories, kept as readable JSON in the root of each library folder so
//! they travel with the fonts and are shared with whoever opens the folder.
//!
//! The index on this PC stays the working copy. A folder's file is read
//! before the folder is scanned and replaces what the index says about the
//! families in that folder; after every change made here the file is written
//! again.

use crate::{group, split_family, Library};
use anyhow::Result;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = ".fumble";

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Doc {
    #[serde(default)]
    version: u32,
    /// Collection name -> family keys (lower-case family names).
    #[serde(default)]
    collections: BTreeMap<String, Vec<String>>,
    /// Family key -> what was set by hand for it.
    #[serde(default)]
    fonts: BTreeMap<String, FontEntry>,
    /// Fonts put in a family by hand: the font's PostScript name (lower
    /// case) -> the family it belongs to.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    families: BTreeMap<String, String>,
    /// Whole family names joined to another family ("married"): the family
    /// name as the fonts carry it (lower case) -> the family to list them in.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    married: BTreeMap<String, String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct FontEntry {
    /// Display name, for people reading the file. Ignored when loading.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    name: String,
    #[serde(default, skip_serializing_if = "is_false")]
    approved: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    license: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    link: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    category: Option<String>,
}

pub fn path_in(folder: &str) -> PathBuf {
    Path::new(folder).join(FILE_NAME)
}

/// Reads a folder's .fumble file. `Ok(None)`: the folder is there but has no
/// file yet. `Err`: the folder or the file could not be read, in which case
/// nothing should be loaded or written for it.
pub fn read_file(folder: &str) -> Result<Option<String>> {
    anyhow::ensure!(Path::new(folder).is_dir(), "{folder} is not reachable");
    match std::fs::read_to_string(path_in(folder)) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Writes via a temporary file so a half-written file is never left behind.
pub fn write_file(path: &Path, text: &str) -> Result<()> {
    let tmp = path.with_extension("fumble-tmp");
    std::fs::write(&tmp, text)?;
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

impl Library {
    /// (family key, display name) of every family with a file in the folder.
    fn families_in_folder(&self, folder_id: i64) -> Result<Vec<(String, String)>> {
        let mut st = self.conn.prepare(
            "SELECT a.family_key, a.family_name, a.family, MIN(a.id) FROM faces a JOIN files f ON f.id=a.file_id
             WHERE f.folder_id=?1 GROUP BY a.family_key",
        )?;
        let rows = st.query_map([folder_id], |r| {
            Ok((r.get(0)?, r.get::<_, Option<String>>(1)?.unwrap_or_else(|| split_family(&r.get::<_, String>(2).unwrap_or_default()).0)))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The family names (lower case, without style words) the fonts in a
    /// folder carry.
    fn name_keys_in_folder(&self, folder_id: i64) -> Result<HashSet<String>> {
        let mut st = self.conn.prepare("SELECT DISTINCT a.family FROM faces a JOIN files f ON f.id=a.file_id WHERE f.folder_id=?1")?;
        let rows = st.query_map([folder_id], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?.iter().map(|f| split_family(f).0.to_lowercase()).collect())
    }

    /// Loads a folder's .fumble text (None: no file yet) and marks the folder
    /// as safe to write. What the file says replaces what the index says
    /// about the families in this folder.
    pub fn apply_fumble(&mut self, folder_id: i64, text: Option<&str>) -> Result<()> {
        if let Some(text) = text {
            let doc: Doc = serde_json::from_str(text).map_err(|e| anyhow::anyhow!("{FILE_NAME} is not valid: {e}"))?;
            let here = self.families_in_folder(folder_id)?;
            let name_keys = self.name_keys_in_folder(folder_id)?;
            let tx = self.conn.transaction()?;
            for (key, _) in &here {
                tx.execute("DELETE FROM family_tags WHERE family_key=?1", [key])?;
                tx.execute("DELETE FROM family_meta WHERE family_key=?1", [key])?;
                tx.execute("DELETE FROM family_override WHERE family_key=?1", [key])?;
            }
            for (name, keys) in &doc.collections {
                let name = name.trim();
                if name.is_empty() {
                    continue;
                }
                tx.execute("INSERT OR IGNORE INTO collections(name, pos) VALUES(?1, (SELECT COALESCE(MAX(pos),0)+1 FROM collections))", [name])?;
                let id: i64 = tx.query_row("SELECT id FROM collections WHERE name=?1", [name], |r| r.get(0))?;
                for key in keys {
                    tx.execute("INSERT OR IGNORE INTO family_tags(collection_id, family_key) VALUES(?1, ?2)", params![id, key])?;
                }
            }
            for (key, f) in &doc.fonts {
                tx.execute(
                    "INSERT INTO family_meta(family_key, approved, license, link) VALUES(?1, ?2, ?3, ?4)
                     ON CONFLICT(family_key) DO UPDATE SET approved=excluded.approved, license=excluded.license, link=excluded.link",
                    params![key, f.approved, f.license.trim(), f.link.trim()],
                )?;
                match &f.category {
                    Some(c) => tx.execute(
                        "INSERT INTO family_override(family_key, category) VALUES(?1, ?2)
                         ON CONFLICT(family_key) DO UPDATE SET category=excluded.category",
                        params![key, c],
                    )?,
                    None => tx.execute("DELETE FROM family_override WHERE family_key=?1", [key])?,
                };
            }
            // Hand-made family assignments for the fonts in this folder.
            {
                let mut st = tx.prepare("SELECT DISTINCT a.ident FROM faces a JOIN files f ON f.id=a.file_id WHERE f.folder_id=?1 AND a.ident IS NOT NULL")?;
                let idents: Vec<String> = st.query_map([folder_id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
                for ident in idents {
                    tx.execute("DELETE FROM face_override WHERE ident=?1", [ident])?;
                }
            }
            for (ident, family) in &doc.families {
                if !family.trim().is_empty() {
                    tx.execute("INSERT OR REPLACE INTO face_override(ident, family_name) VALUES(?1, ?2)", params![ident, family.trim()])?;
                }
            }
            for key in &name_keys {
                tx.execute("DELETE FROM family_alias WHERE name_key=?1", [key])?;
            }
            for (key, family) in &doc.married {
                if !family.trim().is_empty() {
                    tx.execute("INSERT OR REPLACE INTO family_alias(name_key, family_name) VALUES(?1, ?2)", params![key.trim().to_lowercase(), family.trim()])?;
                }
            }
            tx.commit()?;
            group::regroup(&mut self.conn)?;
        }
        self.synced.insert(folder_id);
        Ok(())
    }

    /// The .fumble file contents for every folder read this session.
    pub fn fumble_documents(&self) -> Result<Vec<(PathBuf, String)>> {
        let mut out = Vec::new();
        for folder in self.folders()? {
            if !self.synced.contains(&folder.id) {
                continue;
            }
            let here = self.families_in_folder(folder.id)?;
            let keys: HashSet<&str> = here.iter().map(|(k, _)| k.as_str()).collect();
            let mut doc = Doc { version: 1, ..Default::default() };

            let mut st = self.conn.prepare(
                "SELECT c.name, t.family_key FROM family_tags t JOIN collections c ON c.id=t.collection_id ORDER BY c.pos, c.id, t.family_key",
            )?;
            for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
                let (name, key) = row?;
                if keys.contains(key.as_str()) {
                    doc.collections.entry(name).or_default().push(key);
                }
            }
            for (key, raw_name) in &here {
                let meta: Option<(bool, String, String)> = self
                    .conn
                    .query_row("SELECT approved, license, link FROM family_meta WHERE family_key=?1", [key], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                    .ok();
                let category: Option<String> =
                    self.conn.query_row("SELECT category FROM family_override WHERE family_key=?1", [key], |r| r.get(0)).ok();
                let (approved, license, link) = meta.unwrap_or_default();
                if approved || !license.is_empty() || !link.is_empty() || category.is_some() {
                    doc.fonts.insert(key.clone(), FontEntry { name: raw_name.clone(), approved, license, link, category });
                }
            }
            let mut st = self.conn.prepare(
                "SELECT DISTINCT o.ident, o.family_name FROM face_override o JOIN faces a ON a.ident=o.ident JOIN files f ON f.id=a.file_id WHERE f.folder_id=?1",
            )?;
            for row in st.query_map([folder.id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
                let (ident, family) = row?;
                doc.families.insert(ident, family);
            }
            let name_keys = self.name_keys_in_folder(folder.id)?;
            let mut st = self.conn.prepare("SELECT name_key, family_name FROM family_alias")?;
            for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
                let (key, family) = row?;
                if name_keys.contains(&key) {
                    doc.married.insert(key, family);
                }
            }
            out.push((path_in(&folder.path), serde_json::to_string_pretty(&doc)? + "\n"));
        }
        Ok(out)
    }
}
