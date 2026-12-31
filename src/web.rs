//! Servidor web mínimo y de solo lectura.
use crate::eject;
use crate::{Result, db, download, hardware, machines, progress};
use serde_json::{Map, Value, json};
use std::path::Path;
use tiny_http::{Header, Response, Server, Method};

/// Entrecomilla una ruta si el terminal la interpretaría mal.
fn shell_quote(text: &str) -> String {
    if text.chars().all(|c| c.is_ascii_alphanumeric() || "/-._".contains(c)) {
        text.to_string()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

fn catalog(root: &Path) -> Result<String> {
    let db = db::open(root)?;
    let files = db::files(&db)?;
    let mut query = db.prepare("SELECT * FROM models ORDER BY rowid")?;
    let columns: Vec<String> = query.column_names().iter().map(|c| c.to_string()).collect();
    let mut rows = query.query([])?;
    let mut models = Vec::new();
    while let Some(row) = rows.next()? {
        let mut model = Map::new();
        for (index, column) in columns.iter().enumerate() {
            let value: Option<String> = row.get(index)?;
            model.insert(column.clone(), value.map_or(Value::Null, Value::String));
        }
        let text = |m: &Map<String, Value>, key: &str| m.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        let slug = text(&model, "slug");
        let folder = shell_quote(&root.join(text(&model, "folder")).to_string_lossy());
        for key in ["download_cmd", "run_cmd"] {
            let command = text(&model, key);
            if !command.is_empty() {
                model.insert(key.into(), command.replace(&format!("~/models/{slug}"), &folder).into());
            }
        }
        let details: Value = serde_json::from_str(&text(&model, "details"))?;
        model.insert("details".into(), details);

        let mine: Vec<_> = files.iter().filter(|f| f.slug == slug).collect();
        let done = mine.iter().filter(|f| f.is_complete(root)).count();
        let started = mine.iter().any(|f| {
            f.relative().is_ok_and(|r| {
                let path = root.join(r);
                path.exists() || Path::new(&format!("{}.part", path.display())).exists()
            })
        });
        let status = if mine.iter().any(|f| !f.available) {
            "no disponible"
        } else if done == mine.len() {
            "completo"
        } else if done > 0 || started {
            "parcial"
        } else {
            "pendiente"
        };
        model.insert("status".into(), status.into());
        model.insert("bytes".into(), mine.iter().map(|f| f.size).sum::<u64>().into());
        model.insert(
            "files".into(),
            mine.iter()
                .map(|f| json!({"path": f.path, "size": f.size, "sha256": f.sha256, "repo": f.repo,
                                "done": f.is_complete(root), "available": f.available, "confirmed": f.confirmed}))
                .collect::<Vec<_>>()
                .into(),
        );
        models.push(Value::Object(model));
    }
    let (disk_total, disk_free) = download::disk_space(root)?;
    Ok(json!({"root": root.to_string_lossy(), "models": models,
              "disk": {"total": disk_total, "free": disk_free}})
    .to_string())
}

/// Último análisis SMART (lo escribe salud-disco.sh), sin los identificadores del disco.
fn health(root: &Path) -> String {
    let read = std::fs::read_to_string(root.join("data/health.json"));
    let Some(mut report) = read.ok().and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok()) else {
        return "null".into();
    };
    if let Some(smart) = report.get_mut("smart").and_then(|s| s.as_object_mut()) {
        for key in ["serial_number", "wwn", "logical_unit_id"] {
            smart.remove(key);
        }
    }
    report.to_string()
}

/// Frena peticiones de otras páginas: exige nuestra cabecera y que se haya pedido a localhost.
fn trusted(request: &tiny_http::Request) -> bool {
    let header = |name: &'static str| request.headers().iter().find(|h| h.field.equiv(name)).map(|h| h.value.as_str());
    let host = header("Host").unwrap_or_default();
    header("X-Biblioteca") == Some("expulsar") && ["127.0.0.1:", "localhost:", "[::1]:"].iter().any(|h| host.starts_with(h))
}

pub fn serve(root: &Path, host: &str, port: u16) -> Result<()> {
    let server = Server::http((host, port))?;
    println!("Web en http://{host}:{port}  (Ctrl+C para salir)");
    let mut cache = hardware::Cache::default();
    if let Err(error) = machines::detect(root) {
        eprintln!("No se pudo guardar este equipo en el historial: {error}");
    }
    for request in server.incoming_requests() {
        // Lista cerrada de rutas: no se sirve ningún otro archivo del disco.
        let url = request.url().to_string();
        let (route, query) = url.split_once('?').unwrap_or((&url, ""));
        let local = request.remote_addr().is_some_and(|a| a.ip().is_loopback());
        let (status, kind, body) = match route {
            "/api/eject" if *request.method() == Method::Post => {
                if local && trusted(&request) {
                    (200, "application/json", eject::request(root, port).map_err(std::io::Error::other))
                } else {
                    (403, "text/plain", Ok("solo desde este equipo".to_string()))
                }
            }
            "/api/eject" => (200, "application/json", Ok(eject::info(root, local))),
            "/" => (200, "text/html", std::fs::read_to_string(root.join("web/index.html"))),
            "/style.css" => (200, "text/css", std::fs::read_to_string(root.join("web/style.css"))),
            "/app.js" => (200, "text/javascript", std::fs::read_to_string(root.join("web/app.js"))),
            "/api/models" => (200, "application/json", catalog(root).map_err(std::io::Error::other)),
            "/api/hardware" => (200, "application/json", hardware::query(root, &mut cache, query).map_err(std::io::Error::other)),
            "/api/machines" => (200, "application/json", machines::list(root).map_err(std::io::Error::other)),
            "/api/health" => (200, "application/json", Ok(health(root))),
            "/api/progress" => (200, "application/json", progress::report(root).map_err(std::io::Error::other)),
            _ => (404, "text/plain", Ok("no encontrado".to_string())),
        };
        let (status, body) = match body {
            Ok(body) => (status, body),
            Err(error) => (500, error.to_string()),
        };
        let header = Header::from_bytes("Content-Type", format!("{kind}; charset=utf-8")).map_err(|_| "cabecera no válida")?;
        let _ = request.respond(Response::from_string(body).with_status_code(status).with_header(header));
    }
    Ok(())
}
