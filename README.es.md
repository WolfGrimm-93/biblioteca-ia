[English](README.md) | [Español](README.es.md)

# Biblioteca de modelos

Una biblioteca portable de modelos de IA locales: guárdalos en un disco externo, consúltalos en una web, mira cuáles caben en tu equipo y cópialos donde los necesites. Un solo binario en Rust descarga de Hugging Face y comprueba cada archivo con SHA-256.

**El repositorio no incluye ningún catálogo.** Una instalación nueva empieza vacía y tú añades los modelos que quieras.

## Requisitos

- Linux x86_64 y `curl`. El binario es estático.
- Para compilar: Rust (edición 2024) y `musl-tools`.
- Para ejecutar los modelos: llama.cpp u otro programa (no incluido).
- Opcionales: [llmfit](https://github.com/AlexsJones/llmfit/releases) para las páginas de tu equipo, `smartmontools` para la salud del disco, `udisks2` para el botón de expulsar y systemd para los servicios.

## Instalación

    rustup target add x86_64-unknown-linux-musl
    cargo build --release --target x86_64-unknown-linux-musl

Crea una carpeta en tu disco y copia dentro:

    mkdir -p /ruta/del/disco/biblioteca/bin
    cp -r target/x86_64-unknown-linux-musl/release/biblioteca web/ *.sh /ruta/del/disco/biblioteca/

Opcional: guarda el binario de llmfit para Linux x86_64 como `bin/llmfit` dentro de esa carpeta.

Todos los comandos siguientes se ejecutan desde esa carpeta.

## Añadir y descargar modelos

    ./biblioteca agregar hf download autor/repo                   # muestra los archivos de un repositorio
    ./biblioteca agregar hf download autor/repo modelo.gguf       # lo añade y dice su código, p. ej. N-01
    ./biblioteca agregar --nombre "Mi modelo" --categoria Código hf download autor/repo modelo.gguf
    ./biblioteca descargar N-01                                   # descarga un modelo
    ./biblioteca descargar                                        # descarga todo lo que falte

Las descargas se reanudan si se cortan. Para repositorios restringidos define `HF_TOKEN` en el entorno. Si el disco es lento, descarga primero en el equipo; cada archivo se copia al disco, se verifica y después se borra del equipo:

    ./descargar-desde-pc.sh

La carpeta temporal es `~/.cache/biblioteca-ia` (se cambia con `BIBLIOTECA_TEMP`).

## Comprobar y copiar

    ./biblioteca estado                       # cuánto hay descargado
    ./biblioteca verificar                    # vuelve a calcular el sha256 de todo
    ./biblioteca copiar N-01 N-02 /destino    # copia modelos y verifica cada archivo

## La web

    ./biblioteca web                        # http://127.0.0.1:8600
    ./biblioteca web --host 0.0.0.0         # visible en tu red, sin contraseña

| Página | Para qué sirve |
| --- | --- |
| Catálogo | Tus modelos, con buscador y filtros |
| Mi equipo | Qué cabe en este equipo, según llmfit |
| Simulador | Qué cabría con otra RAM y VRAM; marca modelos y te da el comando para copiarlos |
| Calculadora | Memoria que necesitan uno o varios modelos juntos, frente a tus equipos |
| Equipos | Equipos donde se ha ejecutado la web |
| Descarga | Avance y velocidad en vivo |
| Fuentes | De dónde sale cada modelo |

Debajo del espacio del disco, en la barra lateral, están el icono de salud y el botón de desconectar.

## Arranque automático en un servidor

    sudo sh instalar-autoarranque.sh                # web visible en la red, puerto 8600, sin contraseña
    sudo sh instalar-autoarranque.sh --solo-local   # solo en el propio servidor
    sudo sh instalar-autoarranque.sh --quitar       # desinstalar

Monta el disco en `/mnt/biblioteca`, enciende la web al conectarlo y programa también el análisis de salud.

## Salud del disco

    sudo sh salud-disco.sh            # una vez en cada equipo; analiza el disco cada 15 días
    sudo sh salud-disco.sh --quitar   # desinstalar

## Desconectar el disco

El botón «Desconectar disco» detiene la descarga que corra como servicio `biblioteca-descarga`, cierra la web y expulsa el disco. Espera la confirmación antes de tirar del cable. Si lanzaste una descarga en una terminal, ciérrala antes con Ctrl+C. Solo funciona desde el equipo donde está conectado y con el disco montado por el escritorio. En un servidor con autoarranque: `sudo systemctl stop mnt-biblioteca.mount`.

## Licencias de los modelos

Cada modelo conserva la licencia de su autor. Revísala antes de usarlo o compartirlo.

## Créditos y fuentes

- La idea y la selección de modelos vienen de [modelos.eriktaveras.com](https://modelos.eriktaveras.com/), el catálogo de Erik Taveras. Sus textos no forman parte de este repositorio.
- Los archivos de los modelos vienen de [Hugging Face](https://huggingface.co/); los repositorios están en [SOURCES.md](SOURCES.md). Cada modelo pertenece a su autor.
- El análisis de equipo usa [llmfit](https://github.com/AlexsJones/llmfit), de AlexsJones (MIT), que no se incluye aquí.

## Licencia

El código se publica bajo la [licencia MIT](LICENSE). No cubre los modelos, que conservan la suya.
