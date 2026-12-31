//! Acceso a la base SQLite que vive junto al programa.
use crate::Result;
use rusqlite::Connection;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

#[derive(Clone)]
pub struct FileEntry {
    pub id: String,
    pub code: String,
    pub slug: String,
    pub category: String,
    pub folder: String,
    pub repo: String,
    pub revision: String,
    pub path: String,
    pub size: u64,
    pub sha256: String,
    pub available: bool,
    pub confirmed: bool,
    verified: Option<(u64, i64)>,
}

impl FileEntry {
    /// Ruta final dentro del disco; rechaza rutas que intenten salir de la raíz.
    pub fn relative(&self) -> Result<PathBuf> {
        let relative = Path::new(&self.folder).join(&self.path);
        if relative.components().all(|c| matches!(c, Component::Normal(_))) {
            Ok(relative)
        } else {
            Err(format!("ruta no permitida: {}", relative.display()).into())
        }
    }

    /// Verificado y sin cambios desde entonces.
    pub fn is_complete(&self, root: &Path) -> bool {
        let Ok(relative) = self.relative() else { return false };
        stamp(&root.join(relative)).is_some_and(|now| self.verified == Some(now))
    }
}

/// Tamaño y fecha de modificación de un archivo.
fn stamp(path: &Path) -> Option<(u64, i64)> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((meta.len(), modified.as_secs() as i64))
}

/// Catálogo vacío: es lo que hay en una instalación nueva, antes de añadir modelos.
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS models (
  id TEXT PRIMARY KEY, code TEXT NOT NULL UNIQUE, slug TEXT NOT NULL UNIQUE,
  category TEXT NOT NULL, folder TEXT NOT NULL, name TEXT NOT NULL, byline TEXT,
  added TEXT, summary TEXT, weight_label TEXT, speed TEXT, speed_note TEXT,
  author TEXT, source TEXT, license TEXT, context TEXT, runtime TEXT,
  download_cmd TEXT, run_cmd TEXT, run_note TEXT, details TEXT NOT NULL, url TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS files (
  id TEXT PRIMARY KEY, model_id TEXT NOT NULL REFERENCES models(id),
  repo TEXT NOT NULL, revision TEXT NOT NULL, path TEXT NOT NULL,
  size INTEGER NOT NULL, sha256 TEXT NOT NULL, source_confirmed INTEGER NOT NULL, available INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS verified (
  file_id TEXT PRIMARY KEY REFERENCES files(id),
  size INTEGER NOT NULL, mtime INTEGER NOT NULL, verified_at TEXT NOT NULL);";

pub fn open(root: &Path) -> Result<Connection> {
    let path = root.join("data/library.db");
    let new = !path.is_file();
    if new {
        std::fs::create_dir_all(root.join("data"))?;
    }
    let db = Connection::open(path)?;
    db.busy_timeout(Duration::from_secs(30))?;
    if new {
        db.execute_batch(SCHEMA)?;
    }
    Ok(db)
}

pub fn files(db: &Connection) -> Result<Vec<FileEntry>> {
    let mut query = db.prepare(
        "SELECT f.id, m.code, m.slug, m.category, m.folder, f.repo, f.revision, f.path,
                f.size, f.sha256, f.available, v.size, v.mtime, f.source_confirmed
         FROM files f JOIN models m ON m.id = f.model_id
         LEFT JOIN verified v ON v.file_id = f.id
         ORDER BY m.code, f.path",
    )?;
    let rows = query.query_map([], |r| {
        let size: Option<i64> = r.get(11)?;
        let mtime: Option<i64> = r.get(12)?;
        Ok(FileEntry {
            id: r.get(0)?,
            code: r.get(1)?,
            slug: r.get(2)?,
            category: r.get(3)?,
            folder: r.get(4)?,
            repo: r.get(5)?,
            revision: r.get(6)?,
            path: r.get(7)?,
            size: r.get::<_, i64>(8)? as u64,
            sha256: r.get(9)?,
            available: r.get(10)?,
            confirmed: r.get(13)?,
            verified: size.zip(mtime).map(|(s, t)| (s as u64, t)),
        })
    })?;
    Ok(rows.collect::<std::result::Result<_, _>>()?)
}

pub fn mark_verified(db: &Connection, file: &FileEntry, path: &Path) -> Result<()> {
    let (size, mtime) = stamp(path).ok_or("el archivo desapareció al verificarlo")?;
    db.execute(
        "INSERT OR REPLACE INTO verified VALUES (?1, ?2, ?3, datetime('now'))",
        rusqlite::params![file.id, size as i64, mtime],
    )?;
    Ok(())
}

pub fn unmark(db: &Connection, file: &FileEntry) -> Result<()> {
    db.execute("DELETE FROM verified WHERE file_id = ?1", [&file.id])?;
    Ok(())
}
