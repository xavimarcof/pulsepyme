#!/usr/bin/env bash
# Lo que pregunta instalar.sh: sin permiso no instala nada. En un contenedor sin Docker ni Python, con órdenes
# de mentira en lugar de las que descargarían o instalarían algo.
set -euo pipefail
cd "$(dirname "$0")/.."
docker run --rm -i -v "$PWD/instalar.sh:/instalar.sh:ro" debian:trixie bash <<'DENTRO'
set -uo pipefail
mkdir /falsas
cat >/falsas/curl <<'F'
#!/bin/bash
while [ $# -gt 0 ]; do [ "$1" != -o ] || echo 'touch /tocado' >"$2"; shift; done
F
printf '#!/bin/bash\ntouch /tocado\nexit 1\n' >/falsas/apt-get
printf '#!/bin/bash\n' >/falsas/systemctl
chmod +x /falsas/*
export PATH=/falsas:$PATH
va(){ # va si|no NOMBRE TECLAS OPCIONES…   ¿Llega a instalar algo? TECLAS vacío: no hay teclado
  local espera=$1 nombre=$2 teclas=$3 hecho=no; shift 3
  rm -f /tocado
  if [ "$teclas" ]; then printf '%b' "$teclas" | script -qec "bash /instalar.sh $*" /dev/null >/salida 2>&1
  else setsid bash /instalar.sh "$@" </dev/null >/salida 2>&1; fi
  [ ! -e /tocado ] || hecho=si
  [ "$hecho" = "$espera" ] || { cat /salida; echo "MAL: $nombre"; exit 1; }
  echo "bien  $nombre"
}
va no 'sin teclado no instala Docker'              ''     --local
va no 'sin teclado no elige por ti'                ''
va no 'sin teclado no instala Python'              ''     --local --sin-docker
va no 'si dices que no, no instala Docker'         'n\n'  --local
va no 'si dices que no, no instala Python'         'n\n'  --local --sin-docker
va si 'si dices que sí, instala Docker'            's\n'  --local
va si 'con Intro, que es lo que se propone, también' '\n' --local
va si 'eligiendo 1 y diciendo que sí'              '1\ns\n'
va si 'con --si no pregunta'                       ''     --local --si
va si 'con --si no pregunta, tampoco sin Docker'   ''     --local --sin-docker --si
# El huso: el del equipo, o el de España si está en hora universal, se escriba como se escriba.
eval "$(sed -n '/^huso(){/,/^}/p' /instalar.sh)"
for caso in /UTC=Europe/Madrid Etc/UTC=Europe/Madrid UTC=Europe/Madrid America/Bogota=America/Bogota Atlantic/Canary=Atlantic/Canary; do
  echo "${caso%%=*}" >/etc/timezone
  [ "$(huso)" = "${caso#*=}" ] || { echo "MAL: con ${caso%%=*} pone $(huso)"; exit 1; }
done
echo 'bien  la hora de España si el equipo está en hora universal'
DENTRO
echo 'Todo bien.'
