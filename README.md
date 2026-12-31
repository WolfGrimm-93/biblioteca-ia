[English](README.md) | [Español](README.es.md)

# Model library

A portable library of local AI models: keep them on an external disk, browse them in a web page, check which ones fit your machine and copy them wherever you need. A single Rust binary downloads from Hugging Face and verifies every file with SHA-256.

The program and the web page are in Spanish. The commands below are the real ones.

**The repository contains no catalogue.** A new install starts empty and you add the models you want.

## Requirements

- Linux x86_64 and `curl`. The binary is statically linked.
- To build: Rust (2024 edition) and `musl-tools`.
- To run the models: llama.cpp or another runtime (not included).
- Optional: [llmfit](https://github.com/AlexsJones/llmfit/releases) for the hardware pages, `smartmontools` for disk health, `udisks2` for the eject button, systemd for the services.

## Install

    rustup target add x86_64-unknown-linux-musl
    cargo build --release --target x86_64-unknown-linux-musl

Create a folder on your disk and copy into it:

    mkdir -p /path/to/disk/library/bin
    cp target/x86_64-unknown-linux-musl/release/biblioteca web/ *.sh /path/to/disk/library/ -r

Optional: save the llmfit Linux x86_64 binary as `bin/llmfit` inside that folder.

All the commands below are run from that folder.

## Add and download models

    ./biblioteca agregar hf download author/repo                  # lists the files of a repository
    ./biblioteca agregar hf download author/repo model.gguf       # adds it; prints its code, e.g. N-01
    ./biblioteca agregar --nombre "My model" --categoria Code hf download author/repo model.gguf
    ./biblioteca descargar N-01                                   # downloads one model
    ./biblioteca descargar                                        # downloads everything missing

Interrupted downloads resume. For gated repositories set `HF_TOKEN` in the environment. If the disk is slow, download to the computer first; each file is copied to the disk, verified and then removed from the computer:

    ./descargar-desde-pc.sh

The temporary folder is `~/.cache/biblioteca-ia` (change it with `BIBLIOTECA_TEMP`).

## Check and copy

    ./biblioteca estado                     # how much is downloaded
    ./biblioteca verificar                  # re-hashes every file on the disk
    ./biblioteca copiar N-01 N-02 /target   # copies models and verifies each file

## The web page

    ./biblioteca web                        # http://127.0.0.1:8600
    ./biblioteca web --host 0.0.0.0         # visible on your network, with no password

| Page (in Spanish) | What it does |
| --- | --- |
| Catálogo | Your models, with search and filters |
| Mi equipo | What fits on this machine, using llmfit |
| Simulador | What would fit with other amounts of RAM and VRAM; tick models to get the copy command |
| Calculadora | Memory needed by one or several models together, against your machines |
| Equipos | Machines the web page has run on |
| Descarga | Live progress and speed |
| Fuentes | Where each model comes from |

Under the disk usage in the sidebar there are two controls: the health icon and the disconnect button.

## Start automatically on a server

    sudo sh instalar-autoarranque.sh                # web on the network, port 8600, no password
    sudo sh instalar-autoarranque.sh --solo-local   # only on the server itself
    sudo sh instalar-autoarranque.sh --quitar       # uninstall

It mounts the disk at `/mnt/biblioteca`, starts the web page when the disk is plugged in and also schedules the health check.

## Disk health

    sudo sh salud-disco.sh            # once per machine; checks the disk every 15 days
    sudo sh salud-disco.sh --quitar   # uninstall

## Disconnect the disk

The disconnect button stops a download running as the `biblioteca-descarga` service, closes the web page and ejects the disk. Wait for the confirmation before unplugging. Stop any download started in a terminal with Ctrl+C first. It only works from the computer the disk is plugged into and when the desktop mounted it. On a server with autostart run `sudo systemctl stop mnt-biblioteca.mount`.

## Model licences

Each model keeps the licence of its author. Check it before using or sharing it.

## Credits and sources

- The idea and the model selection come from [modelos.eriktaveras.com](https://modelos.eriktaveras.com/), the catalogue by Erik Taveras. His texts are not part of this repository.
- Model files come from [Hugging Face](https://huggingface.co/); the repositories are listed in [SOURCES.md](SOURCES.md). Each model belongs to its author.
- The hardware analysis uses [llmfit](https://github.com/AlexsJones/llmfit) by AlexsJones (MIT), which is not bundled here.

## License

The code is released under the [MIT License](LICENSE). It does not cover the models, which keep their own licences.
