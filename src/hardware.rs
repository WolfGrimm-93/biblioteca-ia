//! Análisis del equipo con llmfit: se ejecuta una vez y se filtra y pagina aquí.
use crate::{Result, db, machines};
use serde_json::{Value, json};
use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

const PAGE: usize = 50;
const MAX_PAGE: usize = 1000;
const MAX_AGE: Duration = Duration::from_secs(300);

/// Último análisis, para no repetir llmfit en cada filtro o página.
#[derive(Default)]
pub struct Cache {
    entry: Option<(String, Instant, Value)>,
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = (bytes[at] == b'%')
            .then(|| text.get(at + 1..at + 3))
            .flatten()
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match hex {
            Some(byte) => {
                out.push(byte);
                at += 3;
            }
            None => {
                out.push(if bytes[at] == b'+' { b' ' } else { bytes[at] });
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parameters(query: &str) -> HashMap<String, String> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(key, value)| (decode(key), decode(value)))
        .filter(|(_, value)| !value.is_empty())
        .collect()
}

/// Memoria simulada pedida desde la web; solo se admiten números razonables.
fn simulated(params: &HashMap<String, String>, key: &str) -> Option<String> {
    let gb = params.get(key)?.parse::<f64>().ok()?;
    (1.0..=4096.0).contains(&gb).then(|| format!("{gb}G"))
}

/// Programas de inferencia presentes en el PATH de este equipo.
fn runtimes() -> Value {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let found = |program: &str| std::env::split_paths(&path).any(|dir| dir.join(program).is_file());
    [("Ollama", "ollama"), ("llama.cpp", "llama-server"), ("LM Studio", "lms"), ("Docker", "docker"), ("vLLM", "vllm"), ("RamaLama", "ramalama")]
        .iter()
        .map(|(name, program)| json!({"name": name, "found": found(program)}))
        .collect()
}

fn run_llmfit(root: &Path, ram: Option<&str>, vram: Option<&str>) -> Result<Value> {
    let mut llmfit = Command::new(root.join("bin/llmfit"));
    llmfit.args(["--json", "--no-dashboard", "--no-cluster"]);
    if let Some(ram) = ram {
        llmfit.args(["--ram", ram]);
    }
    if let Some(vram) = vram {
        llmfit.args(["--memory", vram]);
    }
    // HOME temporal: el servicio puede correr con un usuario sin carpeta propia.
    let output = llmfit
        .args(["recommend", "--limit", "100000", "--runtime", "any"])
        .env("HOME", std::env::temp_dir())
        .output()
        .map_err(|error| format!("no se pudo ejecutar bin/llmfit: {error}"))?;
    if !output.status.success() {
        return Err(format!("llmfit falló: {}", String::from_utf8_lossy(&output.stderr).trim()).into());
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

fn text<'a>(model: &'a Value, key: &str) -> &'a str {
    model[key].as_str().unwrap_or_default()
}

fn compare(a: &Value, b: &Value, key: &str) -> Ordering {
    let rank = |m: &Value| ["Marginal", "Good", "Perfect"].iter().position(|f| *f == text(m, "fit_level"));
    let number = |m: &Value, k: &str| m[k].as_f64().unwrap_or(f64::MIN);
    match key {
        "name" | "provider" | "release_date" | "best_quant" | "category" | "runtime" => text(a, key).cmp(text(b, key)),
        "fit" => rank(a).cmp(&rank(b)).then_with(|| number(a, "score").total_cmp(&number(b, "score"))),
        _ => number(a, key).total_cmp(&number(b, key)),
    }
}

/// Repositorios de la biblioteca, para marcar lo que ya está en el disco.
fn library(root: &Path) -> Result<HashMap<String, bool>> {
    let db = db::open(root)?;
    let mut repos: HashMap<String, bool> = HashMap::new();
    for file in db::files(&db)? {
        *repos.entry(file.repo.to_lowercase()).or_insert(false) |= file.is_complete(root);
    }
    Ok(repos)
}

pub fn query(root: &Path, cache: &mut Cache, query: &str) -> Result<String> {
    let params = parameters(query);
    let ram = simulated(&params, "ram");
    let vram = simulated(&params, "vram");
    let key = format!("{ram:?} {vram:?}");
    let fresh = matches!(&cache.entry, Some((k, at, _)) if *k == key && at.elapsed() < MAX_AGE);
    if !fresh || params.contains_key("refresh") {
        let data = run_llmfit(root, ram.as_deref(), vram.as_deref())?;
        // Solo el equipo real entra en el historial; si el disco no admite escritura, se sigue.
        if ram.is_none() && vram.is_none() {
            if let Err(error) = machines::record(root, &data["system"]) {
                eprintln!("No se pudo actualizar el historial: {error}");
            }
        }
        cache.entry = Some((key, Instant::now(), data));
    }
    let (_, _, data) = cache.entry.as_ref().ok_or("sin análisis")?;
    let all = data["models"].as_array().ok_or("llmfit no devolvió modelos")?;

    let get = |name: &str| params.get(name).map(|v| v.to_lowercase());
    let (search, provider) = (get("search"), get("provider"));
    let exact = ["category", "fit_level", "runtime"].map(|name| (name, params.get(name)));
    let capability = params.get("capability");
    // Repositorios concretos: sirve para buscar la estimación de un modelo de la biblioteca.
    let wanted_repos: Option<Vec<String>> = get("repo").map(|list| list.split(',').map(str::to_string).collect());
    let mut found: Vec<&Value> = all
        .iter()
        .filter(|m| {
            search.as_ref().is_none_or(|s| {
                ["name", "provider", "use_case"].iter().any(|k| text(m, k).to_lowercase().contains(s))
            }) && provider.as_ref().is_none_or(|p| text(m, "provider").to_lowercase().contains(p))
                && exact.iter().all(|(k, wanted)| wanted.is_none_or(|w| text(m, k) == w))
                && wanted_repos.as_ref().is_none_or(|wanted| {
                    let sources = m["gguf_sources"].as_array().into_iter().flatten().filter_map(|s| s["repo"].as_str());
                    sources.chain(m["name"].as_str()).any(|repo| wanted.contains(&repo.to_lowercase()))
                })
                && capability.is_none_or(|c| m["capabilities"].as_array().is_some_and(|list| list.iter().any(|v| v == c.as_str())))
        })
        .collect();

    let sort = params.get("sort").map(String::as_str).unwrap_or("score");
    let ascending = params.get("dir").is_some_and(|d| d == "asc");
    found.sort_by(|a, b| {
        let order = compare(a, b, sort);
        if ascending { order } else { order.reverse() }
    });

    let size = match params.get("per").map(String::as_str) {
        Some("all") => found.len().max(1),
        per => per.and_then(|p| p.parse().ok()).unwrap_or(PAGE).clamp(1, MAX_PAGE),
    };
    let pages = found.len().div_ceil(size).max(1);
    let page = params.get("page").and_then(|p| p.parse::<usize>().ok()).unwrap_or(1).clamp(1, pages);
    let repos = library(root)?;
    let models: Vec<Value> = found
        .iter()
        .skip((page - 1) * size)
        .take(size)
        .map(|m| {
            let mut model = (*m).clone();
            let sources = m["gguf_sources"].as_array().into_iter().flatten().filter_map(|s| s["repo"].as_str());
            let state = sources
                .chain(m["name"].as_str())
                .filter_map(|repo| repos.get(&repo.to_lowercase()))
                .fold(None, |best: Option<bool>, done| Some(best.unwrap_or(false) || *done));
            model["library"] = match state {
                Some(true) => "en el disco".into(),
                Some(false) => "en tu catálogo".into(),
                None => Value::Null,
            };
            model
        })
        .collect();

    let facet = |k: &str| all.iter().filter_map(|m| m[k].as_str()).collect::<BTreeSet<_>>();
    let capabilities: BTreeSet<&str> = all.iter().filter_map(|m| m["capabilities"].as_array()).flatten().filter_map(Value::as_str).collect();
    Ok(json!({
        "system": data["system"],
        "runtimes": runtimes(),
        "facets": {"category": facet("category"), "runtime": facet("runtime"), "capability": capabilities},
        "total": all.len(),
        "matched": found.len(),
        "page": page,
        "pages": pages,
        "models": models,
    })
    .to_string())
}
