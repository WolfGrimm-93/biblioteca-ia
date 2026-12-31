//! Cola de descarga (de uno en uno) y copia verificada al disco en paralelo.
use crate::Result;
use crate::db::{self, FileEntry};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::ffi::CString;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;

const BUFFER: usize = 8 * 1024 * 1024;
/// Espacio que se deja libre como margen.
const MARGIN: u64 = 2_000_000_000;

fn gb(bytes: u64) -> String {
    format!("{:.2} GB", bytes as f64 / 1e9)
}

/// Capacidad total y espacio libre del disco que contiene `path`.
pub fn disk_space(path: &Path) -> Result<(u64, u64)> {
    let text = CString::new(path.as_os_str().as_bytes())?;
    // SAFETY: statvfs solo escribe en la estructura que recibe y `text` termina en nulo.
    let mut info: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(text.as_ptr(), &mut info) } != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let block = info.f_frsize as u64;
    Ok((info.f_blocks as u64 * block, info.f_bavail as u64 * block))
}

fn free_space(path: &Path) -> Result<u64> {
    Ok(disk_space(path)?.1)
}

/// Saca el archivo de la caché para que la verificación lea lo que hay en el disco.
fn drop_cache(file: &File) {
    // SAFETY: descriptor válido mientras `file` viva; es solo una sugerencia al núcleo.
    unsafe {
        libc::posix_fadvise(file.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED);
    }
}

pub fn sha256_of(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    drop_cache(&file);
    let mut hash = Sha256::new();
    let mut buffer = vec![0; BUFFER];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hash.update(&buffer[..read]);
    }
    drop_cache(&file);
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

fn length(path: &Path) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

/// Codifica una ruta para usarla en una URL sin tocar las barras.
fn encode(path: &str) -> String {
    path.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Descarga con curl, reanudando lo que ya hubiera en `target`.
fn fetch(file: &FileEntry, target: &Path) -> Result<()> {
    if length(target) > file.size {
        fs::remove_file(target)?;
    }
    if target.is_file() && length(target) == file.size {
        return Ok(());
    }
    let url = format!("https://huggingface.co/{}/resolve/{}/{}", file.repo, file.revision, encode(&file.path));
    let mut curl = Command::new("curl");
    curl.args(["--fail", "--location", "--continue-at", "-", "--retry", "10", "--retry-delay", "10"])
        // Corta una conexión colgada: menos de 10 KB/s durante 2 minutos.
        .args(["--speed-limit", "10240", "--speed-time", "120", "--progress-bar", "--output"])
        .arg(target);
    // Los repositorios con condiciones de acceso necesitan el token del usuario.
    let mut child = match std::env::var("HF_TOKEN") {
        Ok(token) if !token.is_empty() => {
            // El token va por stdin para que no se vea en la lista de procesos.
            let mut child = curl.args(["--config", "-"]).arg(&url).stdin(std::process::Stdio::piped()).spawn()?;
            let mut input = child.stdin.take().ok_or("sin stdin")?;
            writeln!(input, "header = \"Authorization: Bearer {token}\"")?;
            child
        }
        _ => curl.arg(&url).spawn()?,
    };
    let status = child.wait()?;
    if !status.success() {
        return Err(format!("curl terminó con {status}").into());
    }
    if length(target) != file.size {
        return Err(format!("incompleto: {} de {} bytes", length(target), file.size).into());
    }
    Ok(())
}

/// Comprueba el sha256 de `part` y, si coincide, lo deja con su nombre final.
fn promote(file: &FileEntry, part: &Path, dest: &Path) -> Result<()> {
    let found = sha256_of(part)?;
    if found != file.sha256 {
        fs::remove_file(part)?;
        return Err(format!("sha256 no coincide ({found}); se descartó").into());
    }
    fs::rename(part, dest)?;
    Ok(())
}

fn copy_to_disk(source: &Path, part: &Path) -> Result<()> {
    let mut input = File::open(source)?;
    let mut output = File::create(part)?;
    let mut buffer = vec![0; BUFFER];
    loop {
        let read = input.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        output.write_all(&buffer[..read])?;
    }
    output.sync_all()?;
    Ok(())
}

fn matches(file: &FileEntry, selection: &[String]) -> bool {
    selection.is_empty()
        || selection.iter().any(|wanted| {
            let wanted = wanted.to_lowercase();
            file.code.to_lowercase() == wanted
                || file.slug.to_lowercase() == wanted
                || file.category.to_lowercase() == wanted
        })
}

fn selected(all: Vec<FileEntry>, selection: &[String]) -> Result<Vec<FileEntry>> {
    for wanted in selection {
        if !all.iter().any(|f| matches(f, std::slice::from_ref(wanted))) {
            return Err(format!("no hay ningún modelo que se llame '{wanted}'").into());
        }
    }
    Ok(all.into_iter().filter(|f| matches(f, selection)).collect())
}

fn lock(root: &Path) -> Result<File> {
    let file = OpenOptions::new().create(true).write(true).truncate(false).open(root.join("data/.lock"))?;
    file.try_lock().map_err(|_| "ya hay otra descarga o verificación en marcha")?;
    Ok(file)
}

struct Job {
    file: FileEntry,
    staged: PathBuf,
    dest: PathBuf,
}

/// Copia un archivo ya descargado al disco. El temporal solo se borra si la copia es idéntica.
fn deliver(db: &rusqlite::Connection, job: &Job) -> Result<()> {
    let part = with_suffix(&job.dest, ".part");
    println!("\n[copia] {} -> disco", job.file.path);
    copy_to_disk(&job.staged, &part)?;
    if let Err(error) = promote(&job.file, &part, &job.dest) {
        // Si el fallo venía del propio temporal, hay que volver a descargarlo.
        if sha256_of(&job.staged)? != job.file.sha256 {
            fs::remove_file(&job.staged)?;
        }
        return Err(error);
    }
    db::mark_verified(db, &job.file, &job.dest)?;
    fs::remove_file(&job.staged)?;
    println!("\n[copia] verificado en disco y temporal borrado: {}", job.file.path);
    Ok(())
}

pub fn run(root: &Path, staging: Option<&Path>, selection: &[String]) -> Result<bool> {
    let db = db::open(root)?;
    let _lock = lock(root)?;
    let mut files = selected(db::files(&db)?, selection)?;

    // Primero los modelos pequeños, para tener cuanto antes muchos completos.
    let mut model_size: HashMap<String, u64> = HashMap::new();
    for f in &files {
        *model_size.entry(f.slug.clone()).or_default() += f.size;
    }
    files.sort_by(|a, b| (model_size[&a.slug], &a.code, &a.path).cmp(&(model_size[&b.slug], &b.code, &b.path)));

    let unavailable: Vec<_> = files.iter().filter(|f| !f.available).map(|f| format!("{} {}", f.code, f.path)).collect();
    files.retain(|f| f.available && !f.is_complete(root));
    let total: u64 = files.iter().map(|f| f.size).sum();
    println!("Pendiente: {} archivos, {}", files.len(), gb(total));

    if let Some(dir) = staging {
        fs::create_dir_all(dir)?;
    }
    let pending = AtomicU64::new(0);
    let mut failures: Vec<String> = Vec::new();

    std::thread::scope(|scope| -> Result<()> {
        // Capacidad 1: la descarga espera si la copia se atrasa y el PC no se llena.
        let (sender, receiver) = mpsc::sync_channel::<Job>(1);
        let pending = &pending;
        let copier = scope.spawn(move || -> Vec<String> {
            let mut failed = Vec::new();
            let db = match db::open(root) {
                Ok(db) => db,
                Err(error) => return vec![format!("copia: {error}")],
            };
            for job in receiver {
                if let Err(error) = deliver(&db, &job) {
                    eprintln!("\n[copia] FALLO {}: {error}", job.file.path);
                    failed.push(format!("{} {}: {error}", job.file.code, job.file.path));
                }
                pending.fetch_sub(job.file.size, Ordering::SeqCst);
            }
            failed
        });

        let count = files.len();
        for (number, file) in files.into_iter().enumerate() {
            println!("\n[{}/{count}] {} {} ({})", number + 1, file.code, file.path, gb(file.size));
            let step = (|| -> Result<Option<Job>> {
                let dest = root.join(file.relative()?);
                fs::create_dir_all(dest.parent().ok_or("ruta sin carpeta")?)?;
                // Ya estaba en el disco pero sin verificar.
                if length(&dest) == file.size && sha256_of(&dest)? == file.sha256 {
                    db::mark_verified(&db, &file, &dest)?;
                    println!("ya estaba en el disco, verificado");
                    return Ok(None);
                }
                let need = file.size + MARGIN;
                if free_space(root)?.saturating_sub(pending.load(Ordering::SeqCst)) < need {
                    return Err("no queda espacio en el disco".into());
                }
                let part = with_suffix(&dest, ".part");
                let Some(dir) = staging else {
                    fetch(&file, &part)?;
                    promote(&file, &part, &dest)?;
                    db::mark_verified(&db, &file, &dest)?;
                    println!("verificado");
                    return Ok(None);
                };
                let staged = dir.join(file.relative()?);
                fs::create_dir_all(staged.parent().ok_or("ruta sin carpeta")?)?;
                if length(&staged) != file.size {
                    let partial = with_suffix(&staged, ".part");
                    if free_space(dir)? + length(&partial) < need {
                        return Err("no queda espacio en la carpeta temporal".into());
                    }
                    fetch(&file, &partial)?;
                    fs::rename(&partial, &staged)?;
                }
                Ok(Some(Job { file: file.clone(), staged, dest }))
            })();
            match step {
                Ok(Some(job)) => {
                    pending.fetch_add(job.file.size, Ordering::SeqCst);
                    sender.send(job).map_err(|_| "la tarea de copia se detuvo")?;
                }
                Ok(None) => {}
                Err(error) => {
                    eprintln!("FALLO: {error}");
                    failures.push(format!("{} {}: {error}", file.code, file.path));
                }
            }
        }
        drop(sender);
        failures.extend(copier.join().map_err(|_| "la tarea de copia falló")?);
        Ok(())
    })?;

    for item in &unavailable {
        println!("No disponible en Hugging Face (se omite): {item}");
    }
    if failures.is_empty() {
        println!("\nTerminado sin fallos.");
    } else {
        println!("\n{} fallos (vuelve a ejecutar 'descargar' para reintentarlos):", failures.len());
        for failure in &failures {
            println!("  - {failure}");
        }
    }
    Ok(failures.is_empty())
}

/// Vuelve a calcular el sha256 de todo lo que hay en el disco.
pub fn verify(root: &Path, selection: &[String]) -> Result<bool> {
    let db = db::open(root)?;
    let _lock = lock(root)?;
    let (mut good, mut bad, mut missing) = (0, 0, 0);
    for file in selected(db::files(&db)?, selection)? {
        let dest = root.join(file.relative()?);
        if !dest.is_file() {
            db::unmark(&db, &file)?;
            missing += 1;
        } else if length(&dest) == file.size && sha256_of(&dest)? == file.sha256 {
            db::mark_verified(&db, &file, &dest)?;
            println!("OK      {} {}", file.code, file.path);
            good += 1;
        } else {
            db::unmark(&db, &file)?;
            println!("DAÑADO  {} {}", file.code, file.path);
            bad += 1;
        }
    }
    println!("\nCorrectos: {good}  Dañados: {bad}  Sin descargar: {missing}");
    Ok(bad == 0)
}

pub fn status(root: &Path) -> Result<bool> {
    let db = db::open(root)?;
    let files = db::files(&db)?;
    let done: Vec<_> = files.iter().filter(|f| f.is_complete(root)).collect();
    let size = |list: &[&FileEntry]| list.iter().map(|f| f.size).sum::<u64>();
    let all: Vec<_> = files.iter().collect();
    println!("Archivos verificados: {} de {}", done.len(), files.len());
    println!("Datos: {} de {}", gb(size(&done)), gb(size(&all)));
    println!("No disponibles: {}", files.iter().filter(|f| !f.available).count());
    println!("Libre en el disco: {}", gb(free_space(root)?));
    Ok(true)
}

/// Copia modelos ya verificados a otra carpeta y comprueba cada copia con su sha256.
pub fn copy(root: &Path, selection: &[String], target: &Path) -> Result<bool> {
    let db = db::open(root)?;
    let files = selected(db::files(&db)?, selection)?;
    fs::create_dir_all(target)?;
    let target = fs::canonicalize(target)?;
    if target.starts_with(root) {
        return Err("el destino no puede estar dentro de la biblioteca".into());
    }
    let (mut copied, mut present, mut failures) = (0, 0, Vec::new());
    for file in files {
        let label = format!("{} {}", file.code, file.path);
        if !file.is_complete(root) {
            failures.push(format!("{label}: no está completo en la biblioteca"));
            continue;
        }
        let step = (|| -> Result<bool> {
            // Cada modelo va en su carpeta, igual que en la biblioteca.
            let relative = file.relative()?;
            let dest = target.join(&file.slug).join(&file.path);
            fs::create_dir_all(dest.parent().ok_or("ruta sin carpeta")?)?;
            if length(&dest) == file.size && sha256_of(&dest)? == file.sha256 {
                return Ok(false);
            }
            if free_space(&target)? < file.size {
                return Err("no queda espacio en el destino".into());
            }
            println!("Copiando {label} ({})", gb(file.size));
            let part = with_suffix(&dest, ".part");
            copy_to_disk(&root.join(relative), &part)?;
            promote(&file, &part, &dest)?;
            Ok(true)
        })();
        match step {
            Ok(true) => copied += 1,
            Ok(false) => present += 1,
            Err(error) => failures.push(format!("{label}: {error}")),
        }
    }
    println!("\nCopiados y verificados: {copied}  Ya estaban: {present}  Fallos: {}", failures.len());
    for failure in &failures {
        println!("  - {failure}");
    }
    Ok(failures.is_empty())
}
