#!/bin/sh
# Descarga primero en el disco interno del PC y va copiando al disco de la biblioteca.
dir=$(dirname "$(readlink -f "$0")")
exec "$dir/biblioteca" descargar --temporal "${BIBLIOTECA_TEMP:-$HOME/.cache/biblioteca-ia}" "$@"
