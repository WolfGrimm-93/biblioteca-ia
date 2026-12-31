#!/bin/sh
# Se ejecuta una vez en cada servidor: la web se enciende al conectar el disco y al reiniciar.
#   sudo sh instalar-autoarranque.sh                web visible en la red (sin contraseña, solo lectura)
#   sudo sh instalar-autoarranque.sh --solo-local   web solo en el propio servidor
#   sudo sh instalar-autoarranque.sh --quitar       desinstala
set -eu

name=biblioteca-ia
mount_point=/mnt/biblioteca
# SYSTEMD_DIR permite generar las unidades en otra carpeta para revisarlas, sin instalar nada.
units=${SYSTEMD_DIR:-/etc/systemd/system}
live=1
[ "$units" = /etc/systemd/system ] || live=0

if [ "$live" = 1 ] && [ "$(id -u)" != 0 ]; then
    echo "Ejecútalo con sudo." >&2
    exit 1
fi

host=0.0.0.0
case "${1:-}" in
    "") ;;
    --solo-local) host=127.0.0.1 ;;
    --quitar)
        systemctl disable --now "$name.service" 2>/dev/null || true
        systemctl stop mnt-biblioteca.mount 2>/dev/null || true
        rm -f "$units/$name.service" "$units/mnt-biblioteca.mount"
        systemctl daemon-reload
        [ "$live" = 0 ] || sh "$(dirname "$(readlink -f "$0")")/salud-disco.sh" --quitar
        echo "Autoarranque desinstalado."
        exit 0
        ;;
    *) echo "Opción desconocida: $1" >&2; exit 1 ;;
esac

# El disco se identifica por el UUID del sistema de archivos donde está este script.
dir=$(dirname "$(readlink -f "$0")")
uuid=$(findmnt -no UUID -T "$dir")
top=$(findmnt -no TARGET -T "$dir")
if [ -z "$uuid" ] || [ "$top" = / ]; then
    echo "Ejecuta el script desde la carpeta del disco, con el disco montado." >&2
    exit 1
fi
inside=${dir#"$top"}
device=$(systemd-escape --path --suffix=device "/dev/disk/by-uuid/$uuid")

cat > "$units/mnt-biblioteca.mount" <<UNIT
[Unit]
Description=Disco de la biblioteca de modelos

[Mount]
What=/dev/disk/by-uuid/$uuid
Where=$mount_point
UNIT

cat > "$units/$name.service" <<UNIT
[Unit]
Description=Web de la biblioteca de modelos
RequiresMountsFor=$mount_point
BindsTo=$device
After=$device

[Service]
ExecStart="$mount_point$inside/biblioteca" web --host $host --puerto 8600
# Corre como el dueño de la carpeta para poder guardar el historial de equipos.
User=$(stat -c %u "$dir")
Group=$(stat -c %g "$dir")
Restart=on-failure
RestartSec=5

[Install]
WantedBy=$device
UNIT

if [ "$live" = 1 ]; then
    systemctl daemon-reload
    systemctl enable "$name.service"
    systemctl restart "$name.service"
    sleep 2
    if ! systemctl is-active --quiet "$name.service"; then
        echo "No arrancó. Revisa: journalctl -u $name" >&2
        exit 1
    fi
fi
echo "Listo. Web en el puerto 8600 (escucha en $host)."

# El análisis de salud del disco necesita root: se instala aquí para no pedir otro paso.
if [ "$live" = 1 ]; then
    sh "$dir/salud-disco.sh" || echo "Aviso: la web está lista, pero el análisis de salud del disco no se activó." >&2
fi
