//! Progreso de la descarga, leído de la base y de los archivos a medias.
use crate::{Result, db};
use serde_json::json;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Un parcial sin cambios en este tiempo se considera detenido.
const IDLE: Duration = Duration::from_secs(120);

fn staging() -> Option<PathBuf> {
    std::env::var_os("BIBLIOTECA_TEMP")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".cache/biblioteca-ia")))
}

fn partial(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".part");
    name.into()
}

/// Tamaño de un archivo y si se ha escrito hace poco.
fn probe(path: &Path) -> Option<(u64, bool)> {
    let meta = std::fs::metadata(path).ok()?;
    let recent = meta.modified().ok().and_then(|t| t.elapsed().ok()).is_none_or(|age| age < IDLE);
    Some((meta.len(), recent))
}

pub fn report(root: &Path) -> Result<String> {
    let db = db::open(root)?;
    let mut names = HashMap::new();
    let mut query = db.prepare("SELECT slug, name FROM models")?;
    for row in query.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let (slug, name) = row?;
        names.insert(slug, name);
    }
    let staging = staging();
    let (mut done_bytes, mut total_bytes, mut done_files, mut total_files, mut partial_bytes) = (0, 0, 0, 0, 0);
    let mut active = Vec::new();
    for file in db::files(&db)?.into_iter().filter(|f| f.available) {
        total_bytes += file.size;
        total_files += 1;
        if file.is_complete(root) {
            done_bytes += file.size;
            done_files += 1;
            continue;
        }
        let relative = file.relative()?;
        let on_disk = probe(&partial(&root.join(&relative)));
        let staged = staging.as_ref().and_then(|dir| probe(&dir.join(&relative)));
        let downloading = staging.as_ref().and_then(|dir| probe(&partial(&dir.join(&relative))));
        let (bytes, state) = if let Some((size, _)) = staged.filter(|(size, _)| *size == file.size) {
            match on_disk {
                Some((copied, _)) => (size, format!("copiando al disco ({}%)", copied * 100 / file.size.max(1))),
                None => (size, "esperando copia".into()),
            }
        } else if let Some((bytes, recent)) = downloading.or(on_disk) {
            (bytes, if recent { "descargando" } else { "en pausa" }.into())
        } else {
            continue;
        };
        partial_bytes += bytes.min(file.size);
        active.push(json!({"code": file.code, "name": names.get(&file.slug), "path": file.path,
                           "size": file.size, "bytes": bytes.min(file.size), "state": state}));
    }
    Ok(json!({"done_bytes": done_bytes, "total_bytes": total_bytes, "done_files": done_files,
              "total_files": total_files, "partial_bytes": partial_bytes, "active": active})
    .to_string())
}
