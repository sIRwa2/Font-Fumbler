//! Decides which fonts form a family.
//!
//! Fonts are first grouped by family name (without trailing style words).
//! Unrelated fonts sometimes share a family name, so within a name the fonts
//! are then split by origin: the telling words of their copyright, maker and
//! designer texts. Fonts with the same name and the same origin are one
//! family whatever their styles are called; a font from someone else becomes
//! a family of its own, listed under its full name.
//!
//! A font with no origin text gives nothing to compare and stays with the
//! main group. Anything this gets wrong can be put right by hand: an entry
//! in `face_override` names the family a font belongs to and wins outright.

use crate::split_family;
use anyhow::Result;
use rusqlite::{params, Connection};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The name a font is known by when it is assigned to a family by hand:
/// its PostScript name, else its full name, in lower case.
pub fn ident(postscript: &str, full_name: &str, family: &str, subfamily: &str) -> String {
    let pick = [postscript.trim(), full_name.trim()].into_iter().find(|s| s.chars().any(|c| c.is_alphanumeric()));
    pick.map(str::to_string).unwrap_or_else(|| format!("{} {}", family.trim(), subfamily.trim())).to_lowercase()
}

struct Row {
    id: i64,
    family: String,
    full_name: String,
    origin: String,
    ident: String,
    key: String,
    name: Option<String>,
}

fn words(origin: &str) -> BTreeSet<&str> {
    origin.split('\t').nth(1).unwrap_or("").split(' ').filter(|w| !w.is_empty()).collect()
}

/// Two origins are the same maker when their words mostly overlap, or one
/// is a shorter version of the other (a style with a terser copyright).
fn same_maker(a: &BTreeSet<&str>, b: &BTreeSet<&str>) -> bool {
    let shared = a.intersection(b).count();
    shared == a.len().min(b.len()) || shared * 5 >= (a.len() + b.len() - shared) * 2
}

pub fn regroup(conn: &mut Connection) -> Result<()> {
    let overrides: HashMap<String, String> = {
        let mut st = conn.prepare("SELECT ident, family_name FROM face_override")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let rows: Vec<Row> = {
        let mut st = conn.prepare(
            "SELECT id, family, IFNULL(subfamily,''), IFNULL(full_name,''), IFNULL(postscript,''), IFNULL(origin,''), ident, family_key, family_name FROM faces",
        )?;
        let rows = st.query_map([], |r| {
            let (family, sub, full, ps): (String, String, String, String) = (r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?);
            Ok(Row {
                id: r.get(0)?,
                ident: r.get::<_, Option<String>>(6)?.filter(|s| !s.is_empty()).unwrap_or_else(|| ident(&ps, &full, &family, &sub)),
                family,
                full_name: full,
                origin: r.get(5)?,
                key: r.get(7)?,
                name: r.get(8)?,
            })
        })?;
        rows.collect::<rusqlite::Result<_>>()?
    };

    // Whole family names joined to another family by hand ("marry").
    let aliases: HashMap<String, String> = {
        let mut st = conn.prepare("SELECT name_key, family_name FROM family_alias")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };

    // (family key, family name) per face id.
    let mut result: HashMap<i64, (String, String)> = HashMap::new();
    let mut by_name: BTreeMap<String, Vec<&Row>> = BTreeMap::new();
    for row in &rows {
        match overrides.get(&row.ident) {
            Some(name) => {
                result.insert(row.id, (name.to_lowercase(), name.clone()));
            }
            None => {
                let base = split_family(&row.family).0.to_lowercase();
                match aliases.get(&base) {
                    Some(name) => {
                        result.insert(row.id, (name.to_lowercase(), name.clone()));
                    }
                    None => by_name.entry(base).or_default().push(row),
                }
            }
        }
    }
    for (base_key, members) in by_name {
        let base_name = split_family(&members[0].family).0;
        // Cluster the distinct origins that say something.
        let origins: Vec<&str> = members.iter().map(|r| r.origin.as_str()).filter(|o| !words(o).is_empty()).collect::<BTreeSet<_>>().into_iter().collect();
        let mut cluster: Vec<usize> = (0..origins.len()).collect();
        for i in 0..origins.len() {
            for j in 0..i {
                if same_maker(&words(origins[i]), &words(origins[j])) {
                    let (from, to) = (cluster[i], cluster[j]);
                    cluster.iter_mut().filter(|c| **c == from).for_each(|c| *c = to);
                }
            }
        }
        let cluster_of = |row: &Row| origins.iter().position(|o| *o == row.origin).map(|i| cluster[i]);
        // The biggest cluster is the family proper; fonts without origin text join it.
        let mut sizes: BTreeMap<usize, usize> = BTreeMap::new();
        for row in &members {
            if let Some(c) = cluster_of(row) {
                *sizes.entry(c).or_default() += 1;
            }
        }
        let main = sizes.iter().max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0))).map(|(c, _)| *c);
        let mut names: HashMap<usize, String> = HashMap::new();
        let mut taken: BTreeSet<String> = BTreeSet::from([base_key.clone()]);
        for c in sizes.keys().copied().filter(|c| Some(*c) != main) {
            let of: Vec<&&Row> = members.iter().filter(|r| cluster_of(r) == Some(c)).collect();
            let fulls: BTreeSet<&str> = of.iter().map(|r| r.full_name.trim()).collect();
            let full = fulls.iter().next().copied().unwrap_or("");
            let maker = of[0].origin.split('\t').next().unwrap_or("").trim();
            let mut name = if fulls.len() == 1 && full.chars().any(|c| c.is_alphanumeric()) && full.to_lowercase() != base_key {
                full.to_string()
            } else if let Some(own) = Some(of.iter().map(|r| r.family.trim()).collect::<BTreeSet<_>>()).filter(|f| f.len() == 1).and_then(|f| f.into_iter().next()).filter(|f| f.to_lowercase() != base_key) {
                // Another maker's width of the design ("Liberation Sans Narrow") keeps its own name.
                own.to_string()
            } else if !maker.is_empty() {
                format!("{base_name} ({maker})")
            } else {
                let word = words(&of[0].origin).into_iter().next().unwrap_or("other").to_string();
                format!("{base_name} ({word})")
            };
            while !taken.insert(name.to_lowercase()) {
                name.push_str(" 2");
            }
            names.insert(c, name);
        }
        for row in members {
            let name = cluster_of(row).filter(|c| Some(*c) != main).and_then(|c| names.get(&c).cloned());
            result.insert(row.id, match name {
                Some(n) => (n.to_lowercase(), n),
                None => (base_key.clone(), base_name.clone()),
            });
        }
    }

    let tx = conn.transaction()?;
    for row in &rows {
        let (key, name) = &result[&row.id];
        if row.key != *key || row.name.as_deref() != Some(name.as_str()) {
            tx.execute("UPDATE faces SET family_key=?1, family_name=?2, ident=?3 WHERE id=?4", params![key, name, row.ident, row.id])?;
        }
    }
    tx.commit()?;
    Ok(())
}

impl crate::Library {
    /// Puts faces in a family by hand (`Some(name)`), or hands them back to
    /// the automatic grouping (`None`). Returns the family the first face is
    /// in afterwards.
    pub fn set_face_family(&mut self, face_ids: &[i64], name: Option<&str>) -> Result<Option<String>> {
        let name = name.map(str::trim).filter(|n| !n.is_empty());
        for id in face_ids {
            let row: Option<(Option<String>, String, String, String, String)> = self
                .conn
                .query_row("SELECT ident, IFNULL(postscript,''), IFNULL(full_name,''), family, IFNULL(subfamily,'') FROM faces WHERE id=?1", [id], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
                })
                .ok();
            let Some((stored, ps, full, family, sub)) = row else { continue };
            let who = stored.filter(|s| !s.is_empty()).unwrap_or_else(|| ident(&ps, &full, &family, &sub));
            match name {
                Some(n) => self.conn.execute("INSERT OR REPLACE INTO face_override(ident, family_name) VALUES(?1, ?2)", params![who, n])?,
                None => {
                    // Back to automatic also undoes a marriage of this font's family name.
                    self.conn.execute("DELETE FROM family_alias WHERE name_key=?1", [split_family(&family).0.to_lowercase()])?;
                    self.conn.execute("DELETE FROM face_override WHERE ident=?1", [who])?
                }
            };
        }
        self.regroup_carrying()?;
        Ok(match face_ids.first() {
            Some(id) => self.conn.query_row("SELECT family_key FROM faces WHERE id=?1", [id], |r| r.get(0)).ok(),
            None => None,
        })
    }

    /// Joins whole families into one, named `name`. Where a family is
    /// everything that carries its family name, the name itself is married:
    /// fonts with that name that turn up later join too. Where it is only
    /// part of a name (fonts split off by maker), its fonts are assigned one
    /// by one. Returns the key of the joined family.
    pub fn marry(&mut self, keys: &[String], name: &str) -> Result<String> {
        let name = name.trim();
        anyhow::ensure!(!name.is_empty(), "Give the family a name");
        let target = name.to_lowercase();
        // (ident, raw family, current key) of every face.
        let faces: Vec<(String, String, String, String, String, String)> = {
            let mut st = self.conn.prepare("SELECT IFNULL(ident,''), IFNULL(postscript,''), IFNULL(full_name,''), family, IFNULL(subfamily,''), family_key FROM faces")?;
            let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let base_of = |family: &str| split_family(family).0.to_lowercase();
        let chosen = |key: &str| keys.iter().any(|k| k == key) || key == target;
        let tx = self.conn.transaction()?;
        for (stored, ps, full, family, sub, key) in &faces {
            if !keys.contains(key) || *key == target {
                continue;
            }
            let base = base_of(family);
            let who = if stored.is_empty() { ident(ps, full, family, sub) } else { stored.clone() };
            let whole_name = base != target && faces.iter().filter(|f| base_of(&f.3) == base).all(|f| chosen(&f.5));
            if whole_name {
                tx.execute("INSERT OR REPLACE INTO family_alias(name_key, family_name) VALUES(?1, ?2)", params![base, name])?;
                tx.execute("DELETE FROM face_override WHERE ident=?1", [who])?;
            } else {
                tx.execute("INSERT OR REPLACE INTO face_override(ident, family_name) VALUES(?1, ?2)", params![who, name])?;
            }
        }
        tx.commit()?;
        self.regroup_carrying()?;
        Ok(target)
    }
}
