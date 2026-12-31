//! Historial de los equipos en los que se ha encendido la web.
use crate::{Result, db};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::path::Path;
use std::process::Command;

fn open(root: &Path) -> Result<Connection> {
    let db = db::open(root)?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS machines (
           id TEXT PRIMARY KEY, fingerprint TEXT NOT NULL UNIQUE, hostname TEXT NOT NULL,
           cpu TEXT, cores INTEGER, ram_gb REAL, gpu TEXT, vram_gb REAL, backend TEXT,
           unified INTEGER NOT NULL, first_seen TEXT NOT NULL, last_seen TEXT NOT NULL)",
    )?;
    Ok(db)
}

fn hostname() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname").map(|s| s.trim().to_string()).unwrap_or_else(|_| "desconocido".into())
}

/// Guarda o actualiza el equipo actual a partir del bloque `system` de llmfit.
pub fn record(root: &Path, system: &Value) -> Result<()> {
    let db = open(root)?;
    let host = hostname();
    let text = |key: &str| system[key].as_str().unwrap_or_default();
    let ram = system["total_ram_gb"].as_f64().unwrap_or_default();
    let fingerprint = format!("{host}|{}|{}|{:.0}", text("cpu_name"), text("gpu_name"), ram);
    db.execute(
        "INSERT INTO machines VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, datetime('now'), datetime('now'))
         ON CONFLICT(fingerprint) DO UPDATE SET last_seen = datetime('now'), cores = ?5, ram_gb = ?6, vram_gb = ?8, backend = ?9",
        rusqlite::params![
            uuid::Uuid::now_v7().to_string(), fingerprint, host, text("cpu_name"), system["cpu_cores"].as_i64(), ram,
            system["gpu_name"].as_str(), system["gpu_vram_gb"].as_f64(), text("backend"),
            system["unified_memory"].as_bool().unwrap_or(false)
        ],
    )?;
    Ok(())
}

/// Detecta el equipo al arrancar la web.
pub fn detect(root: &Path) -> Result<()> {
    let output = Command::new(root.join("bin/llmfit"))
        .args(["--json", "--no-dashboard", "--no-cluster", "system"])
        .env("HOME", std::env::temp_dir())
        .output()?;
    if !output.status.success() {
        return Err("llmfit no pudo leer el equipo".into());
    }
    let data: Value = serde_json::from_slice(&output.stdout)?;
    record(root, &data["system"])
}

pub fn list(root: &Path) -> Result<String> {
    let db = open(root)?;
    let current = hostname();
    let mut query = db.prepare(
        "SELECT id, hostname, cpu, cores, ram_gb, gpu, vram_gb, backend, unified, first_seen, last_seen
         FROM machines ORDER BY last_seen DESC",
    )?;
    let machines = query
        .query_map([], |r| {
            let host: String = r.get(1)?;
            Ok(json!({
                "id": r.get::<_, String>(0)?, "current": host == current, "hostname": host,
                "cpu": r.get::<_, Option<String>>(2)?, "cores": r.get::<_, Option<i64>>(3)?,
                "ram_gb": r.get::<_, Option<f64>>(4)?, "gpu": r.get::<_, Option<String>>(5)?,
                "vram_gb": r.get::<_, Option<f64>>(6)?, "backend": r.get::<_, Option<String>>(7)?,
                "unified": r.get::<_, bool>(8)?, "first_seen": r.get::<_, String>(9)?, "last_seen": r.get::<_, String>(10)?,
            }))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(json!({ "machines": machines }).to_string())
}
