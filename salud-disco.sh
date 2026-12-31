#!/bin/sh
# Salud del disco (SMART) cada 15 días. Se instala una vez en cada equipo.
#   sudo sh salud-disco.sh            instala la tarea y hace el primer análisis
#   sudo sh salud-disco.sh --quitar   desinstala
set -eu

name=biblioteca-salud
helper=/usr/local/lib/$name.sh
units=/etc/systemd/system
every=15

# Modo análisis: lo ejecuta systemd desde la copia propiedad de root.
if [ "${1:-}" = --analizar ]; then
    uuid=$2 inside=$3 force=${4:-}
    top=$(findmnt -rno TARGET -S "UUID=$uuid" | head -n 1)
    [ -n "$top" ] || exit 0 # disco no conectado: se reintenta al día siguiente
    dir=$(printf '%b' "$top")$inside
    out="$dir/data/health.json"
    if [ "$force" != --forzar ] && [ -n "$(find "$out" -mtime -$every 2>/dev/null)" ]; then
        exit 0
    fi
    part=$(readlink -f "/dev/disk/by-uuid/$uuid")
    parent=$(lsblk -no PKNAME "$part" | head -n 1)
    device=${parent:+/dev/$parent}
    device=${device:-$part}
    # smartctl usa el código de salida como avisos: no es un fallo del script.
    report=$(smartctl -j -i -H -A "$device") || true
    case $report in
        *'"smart_status"'*) ;;
        *) report=$(smartctl -j -i -H -A -d sat "$device") || true ;;
    esac
    [ -n "$report" ] || { echo "smartctl no devolvió datos" >&2; exit 1; }
    # Se escribe como el dueño de la carpeta, nunca como root, porque la carpeta es suya.
    owner=$(stat -c %u "$dir") group=$(stat -c %g "$dir")
    printf '{"checked_at":%s,"smart":%s}\n' "$(date +%s)" "$report" |
        setpriv --reuid="$owner" --regid="$group" --clear-groups \
            sh -c 'cat > "$1.new" && mv "$1.new" "$1"' sh "$out"
    exit 0
fi

[ "$(id -u)" = 0 ] || { echo "Ejecútalo con sudo." >&2; exit 1; }

if [ "${1:-}" = --quitar ]; then
    systemctl disable --now "$name.timer" 2>/dev/null || true
    rm -f "$units/$name.timer" "$units/$name.service" "$helper"
    systemctl daemon-reload
    echo "Análisis de salud desinstalado."
    exit 0
fi

command -v smartctl >/dev/null || { echo "Falta smartctl: instala el paquete smartmontools." >&2; exit 1; }
self=$(readlink -f "$0")
dir=$(dirname "$self")
uuid=$(findmnt -no UUID -T "$dir")
top=$(findmnt -no TARGET -T "$dir")
if [ -z "$uuid" ] || [ "$top" = / ]; then
    echo "Ejecuta el script desde la carpeta del disco, con el disco montado." >&2
    exit 1
fi
inside=${dir#"$top"}

# El script que corre como root se copia fuera del disco.
install -D -o root -g root -m 755 "$self" "$helper"
cat > "$units/$name.service" <<UNIT
[Unit]
Description=Análisis de salud del disco de la biblioteca

[Service]
Type=oneshot
ExecStart=$helper --analizar $uuid "$inside"
UNIT
cat > "$units/$name.timer" <<UNIT
[Unit]
Description=Revisa a diario si toca analizar el disco (cada $every días)

[Timer]
OnCalendar=daily
OnBootSec=5min
Persistent=true

[Install]
WantedBy=timers.target
UNIT
systemctl daemon-reload
systemctl enable --now "$name.timer"
"$helper" --analizar "$uuid" "$inside" --forzar
echo "Listo. El disco se analizará cada $every días. Abre el icono de salud en la web."
