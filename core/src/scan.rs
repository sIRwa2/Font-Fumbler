//! Walks a font folder and brings the index up to date. Files whose size and
//! modified time are unchanged since the last scan are not read again.

use crate::{connect, family_key, formats, group, meta, FONT_EXTENSIONS};
use anyhow::Result;
use rayon::prelude::*;
use rusqlite::params;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    pub folder_id: i64,
    /// "listing" while walking the folder tree, "reading" while parsing fonts.
    pub phase: &'static str,
    pub done: usize,
    pub total: usize,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Summary {
    pub folder_id: i64,
    pub found: usize,
    pub read: usize,
    pub unchanged: usize,
    pub failed: usize,
    pub removed: usize,
    /// Set when the folder could not be listed completely (offline share,
    /// no permission). Nothing is removed from the index in that case.
    pub incomplete: Option<String>,
}

struct Found {
    path: PathBuf,
    mtime: i64,
    size: i64,
}

const CHUNK: usize = 48;

pub fn scan_folder(db_path: &Path, folder_id: i64, root: &Path, progress: &(dyn Fn(Progress) + Sync)) -> Result<Summary> {
    let mut conn = connect(db_path)?;
    let mut sum = Summary { folder_id, ..Default::default() };

    // 1. List font files.
    let mut found: Vec<Found> = Vec::new();
    for entry in walkdir::WalkDir::new(root).follow_links(true) {
        match entry {
            Ok(e) => {
                if !e.file_type().is_file() {
                    continue;
                }
                let is_font = e
                    .path()
                    .extension()
                    .and_then(|x| x.to_str())
                    .map_or(false, |x| FONT_EXTENSIONS.contains(&x.to_ascii_lowercase().as_str()));
                if !is_font {
                    continue;
                }
                let Ok(md) = e.metadata() else { continue };
                let mtime = md.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
                found.push(Found { path: e.into_path(), mtime, size: md.len() as i64 });
                if found.len() % 200 == 0 {
                    progress(Progress { folder_id, phase: "listing", done: found.len(), total: 0 });
                }
            }
            Err(e) => {
                // A shortcut that points at nothing, or back at a folder it
                // sits in, hides no fonts: the listing is still complete.
                let dangling = e.io_error().map_or(false, |io| io.kind() == std::io::ErrorKind::NotFound)
                    && e.path().and_then(|p| p.symlink_metadata().ok()).map_or(false, |m| m.file_type().is_symlink());
                if dangling || e.loop_ancestor().is_some() {
                    continue;
                }
                if sum.incomplete.is_none() {
                    sum.incomplete = Some(e.to_string());
                }
            }
        }
    }
    sum.found = found.len();

    // 2. Work out which files are new or changed.
    let mut known: HashMap<String, (i64, i64, i64)> = HashMap::new();
    {
        let mut st = conn.prepare("SELECT path, id, mtime, size FROM files WHERE folder_id=?1")?;
        let rows = st.query_map([folder_id], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))?;
        for row in rows {
            let (p, v) = row?;
            known.insert(p, v);
        }
    }
    let mut todo: Vec<&Found> = Vec::new();
    for f in &found {
        let key = f.path.to_string_lossy();
        match known.remove(key.as_ref()) {
            Some((_, mtime, size)) if mtime == f.mtime && size == f.size => sum.unchanged += 1,
            _ => todo.push(f),
        }
    }

    // 3. Forget files that are gone, but only if the listing was complete.
    if sum.incomplete.is_none() && !known.is_empty() {
        let tx = conn.transaction()?;
        for (_, (id, _, _)) in &known {
            tx.execute("DELETE FROM files WHERE id=?1", [id])?;
        }
        tx.commit()?;
        sum.removed = known.len();
    }

    // 4. Read new and changed files, a chunk at a time.
    let total = todo.len();
    progress(Progress { folder_id, phase: "reading", done: 0, total });
    let mut done = 0;
    for chunk in todo.chunks(CHUNK) {
        let parsed: Vec<(&Found, Result<Vec<meta::FaceMeta>>)> = chunk
            .par_iter()
            .map(|f| {
                let stem = f.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                let res = formats::read(&f.path).and_then(|font| meta::read_faces(&font.data, &stem));
                (*f, res)
            })
            .collect();

        let tx = conn.transaction()?;
        for (f, res) in parsed {
            let path = f.path.to_string_lossy();
            let err = res.as_ref().err().map(|e| e.to_string());
            tx.execute("DELETE FROM files WHERE path=?1", [path.as_ref()])?;
            tx.execute(
                "INSERT INTO files(folder_id, path, mtime, size, error) VALUES(?1, ?2, ?3, ?4, ?5)",
                params![folder_id, path.as_ref(), f.mtime, f.size, err],
            )?;
            let file_id = tx.last_insert_rowid();
            match res {
                Ok(faces) => {
                    sum.read += 1;
                    for m in faces {
                        tx.execute(
                            "INSERT INTO faces(file_id, face_index, family, family_key, subfamily, full_name, postscript,
                               weight, width, italic, mono, variable, wght_min, wght_max, ital_axis, slnt_min, category, health,
                               origin, ident, scripts, blocks)
                             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22)",
                            params![
                                file_id, m.index, m.family, family_key(&m.family), m.subfamily, m.full_name, m.postscript,
                                m.weight, m.width, m.italic, m.mono, m.variable, m.wght_min, m.wght_max, m.ital_axis,
                                m.slnt_min, m.category, m.health, m.origin,
                                group::ident(&m.postscript, &m.full_name, &m.family, &m.subfamily), m.scripts, m.blocks
                            ],
                        )?;
                    }
                }
                Err(_) => sum.failed += 1,
            }
        }
        tx.commit()?;
        done += chunk.len();
        progress(Progress { folder_id, phase: "reading", done, total });
    }
    // New files can change which fonts belong together.
    group::regroup(&mut conn)?;
    Ok(sum)
}

/// Notes which font families are installed on this PC by reading the names
/// of the files in the system font folders. Files already seen (same size
/// and modified time) are not read again. Returns the number of font files.
pub fn scan_installed(db_path: &Path, dirs: &[PathBuf]) -> Result<usize> {
    let mut conn = connect(db_path)?;
    let mut known: HashMap<String, (i64, i64)> = HashMap::new();
    {
        let mut st = conn.prepare("SELECT path, mtime, size FROM installed")?;
        for row in st.query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?))))? {
            let (p, v) = row?;
            known.insert(p, v);
        }
    }
    let mut found = 0;
    let mut todo: Vec<Found> = Vec::new();
    for dir in dirs {
        for e in walkdir::WalkDir::new(dir).follow_links(true).into_iter().flatten() {
            let is_font = e.file_type().is_file()
                && e.path().extension().and_then(|x| x.to_str()).map_or(false, |x| FONT_EXTENSIONS.contains(&x.to_ascii_lowercase().as_str()));
            if !is_font {
                continue;
            }
            let Ok(md) = e.metadata() else { continue };
            let mtime = md.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
            let size = md.len() as i64;
            found += 1;
            let key = e.path().to_string_lossy().into_owned();
            if known.remove(&key) != Some((mtime, size)) {
                todo.push(Found { path: e.into_path(), mtime, size });
            }
        }
    }
    let parsed: Vec<(&Found, String)> = todo
        .par_iter()
        .map(|f| {
            let mut keys: Vec<String> = formats::read(&f.path)
                .ok()
                .and_then(|font| meta::read_faces(&font.data, "").ok())
                .map(|faces| faces.iter().map(|m| family_key(&m.family)).collect())
                .unwrap_or_default();
            keys.sort();
            keys.dedup();
            (f, keys.join("\n"))
        })
        .collect();
    let tx = conn.transaction()?;
    for (path, _) in &known {
        tx.execute("DELETE FROM installed WHERE path=?1", [path])?; // uninstalled since last time
    }
    for (f, keys) in parsed {
        tx.execute(
            "INSERT INTO installed(path, mtime, size, family_keys) VALUES(?1, ?2, ?3, ?4)
             ON CONFLICT(path) DO UPDATE SET mtime=excluded.mtime, size=excluded.size, family_keys=excluded.family_keys",
            params![f.path.to_string_lossy(), f.mtime, f.size, keys],
        )?;
    }
    tx.commit()?;
    Ok(found)
}
