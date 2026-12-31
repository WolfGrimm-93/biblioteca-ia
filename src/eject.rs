//! Expulsión segura del disco desde la web. El programa vive en el propio disco, así que el
//! trabajo lo termina una copia de sí mismo fuera de él, que además informa del resultado.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tiny_http::{Header, Response, Server};

use crate::Result;

const DOWNLOAD_UNIT: &str = "biblioteca-descarga";

/// Dispositivo y punto de montaje del disco donde está la biblioteca.
fn mount_of(root: &Path) -> Option<(String, String)> {
    let out = Command::new("findmnt").args(["-J", "-o", "SOURCE,TARGET", "-T"]).arg(root).output().ok()?;
    let data: Value = serde_json::from_slice(&out.stdout).ok()?;
    let first = data["filesystems"].get(0)?;
    Some((first["source"].as_str()?.to_string(), first["target"].as_str()?.to_string()))
}

/// Solo los discos montados por el escritorio se pueden expulsar sin ser administrador.
fn removable(target: &str) -> bool {
    target.starts_with("/run/media/") || target.starts_with("/media/")
}

fn downloading() -> bool {
    Command::new("systemctl").args(["--user", "is-active", "--quiet", DOWNLOAD_UNIT]).status().is_ok_and(|s| s.success())
}

/// Programas ajenos que tienen algo abierto en el disco (la descarga se detiene sola).
fn blockers(target: &str) -> Vec<String> {
    let me = std::process::id();
    let inside = format!("{target}/");
    let mut found = Vec::new();
    for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else { continue };
        let dir = entry.path();
        let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_default();
        let parent = read("status").lines().find_map(|l| l.strip_prefix("PPid:")?.trim().parse::<u32>().ok());
        if pid == me || parent == Some(me) || read("cgroup").contains(&format!("{DOWNLOAD_UNIT}.service")) {
            continue;
        }
        let holds = |link: PathBuf| std::fs::read_link(link).is_ok_and(|p| p.starts_with(target));
        let uses = holds(dir.join("cwd"))
            || holds(dir.join("exe"))
            || std::fs::read_dir(dir.join("fd")).into_iter().flatten().flatten().any(|fd| holds(fd.path()))
            || read("maps").contains(&inside);
        if uses {
            found.push(format!("{} (proceso {pid})", read("comm").trim()));
        }
    }
    found
}

pub fn info(root: &Path, local: bool) -> String {
    let supported = mount_of(root).is_some_and(|(_, target)| removable(&target));
    json!({"state": "disponible", "local": local, "supported": supported, "downloading": downloading()}).to_string()
}

/// Comprueba que se puede y lanza el ayudante. No detiene nada si hay algo en uso.
pub fn request(root: &Path, port: u16) -> Result<String> {
    let (source, target) = mount_of(root).ok_or("no se pudo identificar el disco")?;
    if !removable(&target) {
        return Err("este disco no se puede expulsar desde la web".into());
    }
    let busy = blockers(&target);
    if !busy.is_empty() {
        return Err(format!("el disco está en uso por: {}. Ciérralo y vuelve a intentarlo.", busy.join(", ")).into());
    }
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let helper = runtime.join("biblioteca-expulsar");
    let _ = std::fs::remove_file(&helper);
    std::fs::copy(std::env::current_exe()?, &helper)?;
    let args = ["expulsar-ayudante".to_string(), source, std::process::id().to_string(), port.to_string(),
        root.to_string_lossy().into_owned()];
    // Bajo systemd el ayudante necesita su propia unidad, o moriría junto con la web.
    if std::env::var_os("INVOCATION_ID").is_some() {
        let done = Command::new("systemd-run").args(["--user", "--collect", "--quiet", "--"]).arg(&helper).args(&args).status()?;
        if !done.success() {
            return Err("no se pudo lanzar el ayudante de expulsión".into());
        }
    } else {
        use std::os::unix::process::CommandExt;
        Command::new(&helper).args(&args).current_dir("/").process_group(0).spawn()?;
    }
    Ok(json!({"state": "expulsando"}).to_string())
}

fn udisks(action: &str, device: &str) -> std::result::Result<(), String> {
    let out = Command::new("udisksctl").args([action, "--no-user-interaction", "-b", device]).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// Se ejecuta desde la copia fuera del disco.
pub fn finish(source: &str, web_pid: i32, port: u16, root: &Path) -> Result<()> {
    std::env::set_current_dir("/")?;
    std::thread::sleep(Duration::from_secs(1)); // deja salir la respuesta de la web
    let _ = Command::new("systemctl").args(["--user", "stop", DOWNLOAD_UNIT]).status();
    // SAFETY: llamadas sin punteros; el PID es el de nuestra propia web.
    unsafe { libc::kill(web_pid, libc::SIGTERM) };
    let start = Instant::now();
    while Path::new(&format!("/proc/{web_pid}/exe")).exists() && start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(100));
    }
    unsafe { libc::sync() };

    let report = match udisks("unmount", source) {
        Ok(()) => {
            let parent = Command::new("lsblk").args(["-no", "PKNAME", source]).output().ok()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .filter(|name| !name.is_empty());
            let disk = parent.map_or_else(|| source.to_string(), |name| format!("/dev/{name}"));
            match udisks("power-off", &disk) {
                Ok(()) => json!({"state": "listo", "message": "Disco expulsado y apagado. Ya puedes desconectarlo."}),
                Err(_) => json!({"state": "listo", "message": "Disco expulsado. Ya puedes desconectarlo (no se pudo apagar)."}),
            }
        }
        Err(error) => json!({"state": "error", "message": format!("No se pudo expulsar, no desconectes el disco: {error}")}),
    };
    let failed = report["state"] == "error";

    // El puerto puede tardar un instante en quedar libre.
    let mut server = None;
    for _ in 0..50 {
        match Server::http(("127.0.0.1", port)) {
            Ok(s) => {
                server = Some(s);
                break;
            }
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    if let Some(server) = server {
        let deadline = Instant::now() + Duration::from_secs(60);
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            let Ok(Some(request)) = server.recv_timeout(left) else { break };
            let asked = request.url() == "/api/eject";
            let (kind, body) = if asked {
                ("application/json", report.to_string())
            } else {
                ("text/plain", report["message"].as_str().unwrap_or_default().to_string())
            };
            if let Ok(header) = Header::from_bytes("Content-Type", format!("{kind}; charset=utf-8")) {
                let _ = request.respond(Response::from_string(body).with_header(header));
            }
            if asked {
                break;
            }
        }
    }
    // Si falló, el disco sigue montado: se vuelve a encender la web.
    if failed {
        use std::os::unix::process::CommandExt;
        let error = Command::new(root.join("biblioteca")).args(["web", "--puerto", &port.to_string()]).arg("--raiz").arg(root).exec();
        return Err(error.into());
    }
    Ok(())
}
