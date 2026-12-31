//! Alta de modelos nuevos desde Hugging Face.
use crate::{Result, db};
use serde_json::Value;
use std::process::Command;

fn valid_repo(repo: &str) -> bool {
    let ok = |part: &str| {
        !part.is_empty() && part != ".." && part != "." && part.chars().all(|c| c.is_ascii_alphanumeric() || "-._".contains(c))
    };
    repo.split_once('/').is_some_and(|(owner, name)| ok(owner) && ok(name))
}

fn folder_name(text: &str) -> String {
    let name: String = text.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' { c } else { '-' }).collect();
    name.trim_matches(['-', '.']).to_string()
}

fn repo_info(repo: &str) -> Result<Value> {
    let output = Command::new("curl")
        .args(["--fail", "--silent", "--show-error", "--location", "--max-time", "60"])
        .arg(format!("https://huggingface.co/api/models/{repo}?blobs=true"))
        .output()?;
    if !output.status.success() {
        return Err(format!("no se pudo consultar {repo}: {}", String::from_utf8_lossy(&output.stderr).trim()).into());
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

pub fn run(root: &std::path::Path, name: Option<String>, category: Option<String>, args: Vec<String>) -> Result<()> {
    // Admite pegar el comando entero: "hf download repo archivo...", con sus barras de continuación.
    let mut words = args.into_iter().filter(|w| !w.trim().is_empty() && w.trim() != "\\").peekable();
    for skip in ["hf", "download"] {
        if words.peek().is_some_and(|w| w == skip) {
            words.next();
        }
    }
    let repo = words.next().ok_or("indica el repositorio, por ejemplo: agregar hf download autor/modelo archivo.gguf")?;
    if !valid_repo(&repo) {
        return Err(format!("repositorio no válido: {repo}").into());
    }
    let wanted: Vec<String> = words.collect();

    let info = repo_info(&repo)?;
    let revision = info["sha"].as_str().ok_or("respuesta sin revisión")?;
    let siblings = info["siblings"].as_array().ok_or("respuesta sin archivos")?;
    let listed: Vec<(&str, u64, &str)> = siblings
        .iter()
        .filter_map(|s| Some((s["rfilename"].as_str()?, s["size"].as_u64()?, s["lfs"]["sha256"].as_str()?)))
        .collect();
    if wanted.is_empty() {
        println!("Archivos en {repo}:");
        for (path, size, _) in &listed {
            println!("  {:>8.2} GB  {path}", *size as f64 / 1e9);
        }
        println!("\nRepite el comando añadiendo los que quieras.");
        return Ok(());
    }
    let mut chosen = Vec::new();
    for path in &wanted {
        chosen.push(*listed.iter().find(|f| f.0 == path).ok_or_else(|| format!("{path} no está en {repo} o no tiene sha256"))?);
    }

    let slug = folder_name(&name.clone().unwrap_or_else(|| repo.split('/').next_back().unwrap_or("modelo").to_string()));
    if slug.is_empty() {
        return Err("el nombre no sirve como carpeta".into());
    }
    let category = category.unwrap_or_else(|| "Añadidos".into());
    let category_folder = folder_name(&category.to_lowercase());
    let folder = format!("modelos/{}/{slug}", if category_folder.is_empty() { "otros" } else { &category_folder });
    let total: u64 = chosen.iter().map(|f| f.1).sum();
    let gguf = chosen.iter().find(|f| f.0.ends_with(".gguf") && !f.0.contains("mmproj"));
    let run_cmd = gguf.map(|f| format!("llama-server -m ~/models/{slug}/{} --jinja -ngl 999", f.0));

    let mut db = db::open(root)?;
    let tx = db.transaction()?;
    let number: i64 = tx.query_row(
        "SELECT COALESCE(MAX(CAST(substr(code, 3) AS INTEGER)), 0) + 1 FROM models WHERE code LIKE 'N-%'",
        [],
        |r| r.get(0),
    )?;
    let code = format!("N-{number:02}");
    let model_id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO models (id, code, slug, category, folder, name, byline, added, weight_label,
                             source, run_cmd, run_note, details, url)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, date('now'), ?8, ?9, ?10, ?11, '[]', ?12)",
        rusqlite::params![
            model_id, code, slug, category, folder, name.unwrap_or_else(|| slug.clone()), "añadido con la app",
            format!("{:.1} GB", total as f64 / 1e9), repo, run_cmd,
            run_cmd.as_ref().map(|_| "Comando genérico generado por la app; ajústalo al modelo."),
            format!("https://huggingface.co/{repo}")
        ],
    )
    .map_err(|error| format!("no se pudo añadir (¿ya existe '{slug}'? usa --nombre): {error}"))?;
    for (path, size, sha) in chosen {
        tx.execute(
            "INSERT INTO files VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, 1)",
            rusqlite::params![uuid::Uuid::now_v7().to_string(), model_id, repo, revision, path, size as i64, sha],
        )?;
    }
    tx.commit()?;
    println!("Añadido {code} {slug} ({:.2} GB). Para descargarlo: descargar {code}", total as f64 / 1e9);
    Ok(())
}
