//! Moves font files into a tidy folder: one sub-folder per family.
//!
//! Nothing is ever overwritten or deleted: a file whose name is already
//! taken in its family folder is left where it is and reported.

use crate::{split_family, Library};
use anyhow::Result;
use rusqlite::params;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone)]
pub struct Move {
    pub file_id: i64,
    pub from: PathBuf,
    pub to: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
pub struct Skipped {
    pub path: String,
    pub reason: String,
    /// Set when the file is an identical duplicate: the copy that is kept.
    pub kept: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct SortResult {
    pub moved: usize,
    /// Files that were already in the right place.
    pub in_place: usize,
    pub families: usize,
    pub skipped: Vec<Skipped>,
}

/// A family name as a folder name Windows accepts.
pub fn safe_dir_name(name: &str) -> String {
    let cleaned: String = name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    let cleaned = cleaned.trim().trim_end_matches(['.', ' ']).to_string();
    let reserved = ["CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9"];
    if cleaned.is_empty() {
        "_unnamed".into()
    } else if reserved.contains(&cleaned.to_uppercase().as_str()) {
        cleaned + "_"
    } else {
        cleaned
    }
}

/// Paths compared the way Windows does: either slash, any letter case.
fn norm(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

/// True when both files exist and hold exactly the same bytes.
pub fn same_content(a: &Path, b: &Path) -> bool {
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(x), Ok(y)) if x.len() == y.len() => matches!((std::fs::read(a), std::fs::read(b)), (Ok(p), Ok(q)) if p == q),
        _ => false,
    }
}

/// Moves a file; across drives that means copy, check, then remove.
pub fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    let copied = std::fs::copy(from, to)?;
    if copied != std::fs::metadata(from)?.len() {
        let _ = std::fs::remove_file(to);
        return Err(std::io::Error::other("the copy came out a different size; the original was left in place"));
    }
    std::fs::remove_file(from)
}

impl Library {
    /// Works out where each file of the given families should go under
    /// `dest`, without touching anything.
    pub fn plan_sort(&self, keys: &[String], dest: &Path) -> Result<(Vec<Move>, SortResult)> {
        let mut moves = Vec::new();
        let mut result = SortResult::default();
        let mut taken: HashMap<String, PathBuf> = HashMap::new();
        let mut seen_files: HashSet<i64> = HashSet::new();
        let mut st = self.conn.prepare(
            "SELECT DISTINCT f.id, f.path, IFNULL(a.family_name, ''),
                    (SELECT COUNT(DISTINCT family_key) FROM faces WHERE file_id=f.id)
             FROM faces a JOIN files f ON f.id=a.file_id WHERE a.family_key=?1 ORDER BY f.path",
        )?;
        for key in keys {
            let rows: Vec<(i64, String, String, i64)> =
                st.query_map([key], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<_>>()?;
            if rows.is_empty() {
                continue;
            }
            result.families += 1;
            let name = rows.iter().map(|r| r.2.as_str()).find(|n| !n.is_empty()).map(str::to_string).unwrap_or_else(|| split_family(key).0);
            let dir = dest.join(safe_dir_name(&name));
            for (file_id, path, _, families_in_file) in rows {
                if !seen_files.insert(file_id) {
                    continue;
                }
                let from = PathBuf::from(&path);
                let Some(file_name) = from.file_name() else { continue };
                let to = dir.join(file_name);
                if families_in_file > 1 {
                    result.skipped.push(Skipped { path, reason: "This file holds more than one family, so it cannot go in a single family folder.".into(), kept: None });
                } else if norm(&from) == norm(&to) {
                    result.in_place += 1;
                } else if let Some(other) = if to.exists() { Some(to.clone()) } else { taken.get(&norm(&to)).cloned() } {
                    let folder = dir.file_name().unwrap_or_default().to_string_lossy();
                    let same = same_content(&from, &other);
                    let reason = if same {
                        format!("An identical copy is already in the {folder} folder, so this one is a duplicate.")
                    } else {
                        format!("A different file named {} is already in the {folder} folder.", file_name.to_string_lossy())
                    };
                    // The other copy ends up at `to`, whether it was there or is about to move there.
                    result.skipped.push(Skipped { path, reason, kept: same.then(|| to.to_string_lossy().into_owned()) });
                } else {
                    taken.insert(norm(&to), from.clone());
                    moves.push(Move { file_id, from, to });
                }
            }
        }
        Ok((moves, result))
    }

    /// The library folder that contains `path`, if any (the innermost one).
    pub fn folder_containing(&self, path: &Path) -> Result<Option<i64>> {
        let p = norm(path);
        Ok(self
            .folders()?
            .into_iter()
            .filter(|f| {
                let root = norm(Path::new(&f.path));
                p == root || p.starts_with(&(root + "\\"))
            })
            .max_by_key(|f| f.path.len())
            .map(|f| f.id))
    }

    /// Points the index at the new locations of files that were moved, so
    /// nothing has to be read again. `dest` becomes a library folder unless
    /// it already sits inside one.
    pub fn record_moves(&mut self, done: &[Move], dest: &Path) -> Result<()> {
        if done.is_empty() {
            return Ok(());
        }
        let folder_id = match self.folder_containing(dest)? {
            Some(id) => id,
            None => {
                let id = self.add_folder(&dest.to_string_lossy())?;
                self.synced.insert(id); // new folder: no .fumble to read first
                id
            }
        };
        let tx = self.conn.transaction()?;
        for m in done {
            let md = std::fs::metadata(&m.to).ok();
            let mtime = md.as_ref().and_then(|x| x.modified().ok()).and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
            let size = md.map_or(0, |x| x.len() as i64);
            tx.execute(
                "UPDATE files SET path=?1, folder_id=?2, mtime=?3, size=?4 WHERE id=?5",
                params![m.to.to_string_lossy(), folder_id, mtime, size, m.file_id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Drops files from the index, after they were removed from disk.
    pub fn forget_files(&mut self, paths: &[String]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for p in paths {
            tx.execute("DELETE FROM files WHERE path=?1", [p])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Plans and carries out a sort in one go. The app shell does the three
    /// steps itself so the index is not locked while files move.
    pub fn sort_families(&mut self, keys: &[String], dest: &Path) -> Result<SortResult> {
        let (moves, mut result) = self.plan_sort(keys, dest)?;
        let done = run_moves(moves, &mut result);
        self.record_moves(&done, dest)?;
        Ok(result)
    }
}

/// Carries out planned moves; returns the ones that succeeded.
pub fn run_moves(moves: Vec<Move>, result: &mut SortResult) -> Vec<Move> {
    let mut done = Vec::new();
    for m in moves {
        let outcome = m.to.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| move_file(&m.from, &m.to));
        match outcome {
            Ok(()) => {
                result.moved += 1;
                done.push(m);
            }
            Err(e) => result.skipped.push(Skipped { path: m.from.to_string_lossy().into_owned(), reason: format!("Could not be moved: {e}"), kept: None }),
        }
    }
    done
}
