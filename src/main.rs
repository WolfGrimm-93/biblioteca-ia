//! Biblioteca portable de modelos: web local, descargas en cola y verificación.
mod add;
mod db;
mod download;
mod eject;
mod hardware;
mod machines;
mod progress;
mod web;

use std::path::PathBuf;
use std::process::ExitCode;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

const HELP: &str = "\
Biblioteca de modelos

  biblioteca web [--host 127.0.0.1] [--puerto 8600]
  biblioteca descargar [--temporal CARPETA] [CODIGO|NOMBRE|CATEGORIA ...]
  biblioteca verificar [CODIGO|NOMBRE|CATEGORIA ...]
  biblioteca estado
  biblioteca copiar CODIGO|NOMBRE|CATEGORIA ... DESTINO
  biblioteca agregar [--nombre N] [--categoria C] hf download REPO [ARCHIVO ...]

Sin selección, 'descargar' y 'verificar' recorren todos los modelos.
Opción global: --raiz CARPETA (por defecto, la carpeta del programa).";

/// Extrae el valor de una opción `--x valor` y la quita de la lista.
fn take_option(args: &mut Vec<String>, name: &str) -> Result<Option<String>> {
    let Some(at) = args.iter().position(|a| a == name) else { return Ok(None) };
    if at + 1 >= args.len() {
        return Err(format!("falta el valor de {name}").into());
    }
    let value = args.remove(at + 1);
    args.remove(at);
    Ok(Some(value))
}

fn run() -> Result<bool> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let root = match take_option(&mut args, "--raiz")? {
        Some(path) => PathBuf::from(path),
        None => std::env::current_exe()?.parent().ok_or("sin carpeta del programa")?.to_path_buf(),
    };
    let root = std::fs::canonicalize(root)?;
    let command = if args.is_empty() { "ayuda".to_string() } else { args.remove(0) };
    match command.as_str() {
        "web" => {
            let host = take_option(&mut args, "--host")?.unwrap_or_else(|| "127.0.0.1".into());
            let port = match take_option(&mut args, "--puerto")? {
                Some(p) => p.parse()?,
                None => 8600,
            };
            web::serve(&root, &host, port)?;
            Ok(true)
        }
        "descargar" => {
            let staging = take_option(&mut args, "--temporal")?.map(PathBuf::from);
            download::run(&root, staging.as_deref(), &args)
        }
        "copiar" => {
            if args.len() < 2 {
                return Err("uso: copiar CODIGO ... DESTINO".into());
            }
            let target = PathBuf::from(args.pop().unwrap_or_default());
            download::copy(&root, &args, &target)
        }
        // Uso interno: lo lanza la web desde una copia fuera del disco.
        "expulsar-ayudante" => {
            let [source, pid, port, disk_root] = args.as_slice() else { return Err("argumentos no válidos".into()) };
            eject::finish(source, pid.parse()?, port.parse()?, std::path::Path::new(disk_root))?;
            Ok(true)
        }
        "verificar" => download::verify(&root, &args),
        "estado" => download::status(&root),
        "agregar" => {
            let name = take_option(&mut args, "--nombre")?;
            let category = take_option(&mut args, "--categoria")?;
            // El --local-dir de un comando pegado se ignora: la app decide la carpeta.
            take_option(&mut args, "--local-dir")?;
            add::run(&root, name, category, args)?;
            Ok(true)
        }
        _ => {
            println!("{HELP}");
            Ok(true)
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::FAILURE
        }
    }
}
