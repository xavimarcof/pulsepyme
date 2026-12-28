#!/usr/bin/env bash
# La orden «pulsepyme» de este equipo, instalado sin Docker. Va dentro del programa y se renueva en cada
# actualización: no la edites. Lo que se puede cambiar está en /etc/pulsepyme.env.
set -euo pipefail
umask 077

AJUSTES=/etc/pulsepyme.env
CASA=/usr/local/lib/pulsepyme
PROGRAMA=$CASA/bin/pulsepyme
DATOS=/var/lib/pulsepyme
PROYECTO=__PROYECTO__

fallo(){ printf '\n%s\n' "$*" >&2; exit 1; }
valor(){ sed -n "s/^$1=//p" "$AJUSTES" 2>/dev/null | tail -n1; }
pon(){ # pon NOMBRE VALOR: lo cambia si está, y si no, lo añade
  { grep -v "^$1=" "$AJUSTES" || true; printf '%s=%s\n' "$1" "$2"; } >"$AJUSTES.nuevo"
  chmod 644 "$AJUSTES.nuevo"
  mv -f "$AJUSTES.nuevo" "$AJUSTES"
}
pregunta(){ # pregunta TEXTO: lee del teclado aunque la entrada venga de otro sitio
  local r
  { read -r -p "$1" r </dev/tty; } 2>/dev/null || fallo 'Hace falta un teclado para contestar.'
  printf '%s' "$r"
}
# El programa, como lo arranca el servicio: con su usuario, sus carpetas y sus ajustes.
dentro(){
  (
    while IFS= read -r linea; do
      case $linea in
        [A-Z]*=\"*\") linea=${linea%\"}; export "${linea%%=*}=${linea#*=\"}";;
        [A-Z]*=*) export "${linea?}";;
      esac
    done <"$AJUSTES"
    export STATE_DIRECTORY=$DATOS RUNTIME_DIRECTORY=/run/pulsepyme HOME=$DATOS
    cd /
    exec runuser -u pulsepyme -- "$PROGRAMA" "$@"
  )
}
listo(){
  local i
  for i in $(seq 1 60); do
    ! dentro salud >/dev/null 2>&1 || return 0
    sleep 1
  done
  journalctl -u pulsepyme -n 20 --no-pager >&2 || true
  fallo 'PulsePyme no ha arrancado. Arriba tienes sus últimos avisos.'
}
pon_servicio(){
  local unidad=/etc/systemd/system/pulsepyme.service
  "$PROGRAMA" orden servicio >"$unidad.nuevo" || { rm -f "$unidad.nuevo"; return 1; }
  chmod 644 "$unidad.nuevo"
  mv -f "$unidad.nuevo" "$unidad"
  systemctl daemon-reload
}
# Lo que pide una persona se hace siempre: systemd se niega a arrancar lo que se ha reiniciado varias veces
# en pocos segundos, y al volver de una versión rota eso dejaba el CRM parado.
arranca(){ systemctl reset-failed pulsepyme 2>/dev/null || true; systemctl restart pulsepyme; }
aplica(){ systemctl enable pulsepyme >/dev/null 2>&1; arranca; listo; }

# ── Las órdenes ──

copia_a(){ # copia_a ARCHIVO
  dentro copia - >"$1.parte" && [ -s "$1.parte" ] || { rm -f "$1.parte"; fallo 'No se ha podido hacer la copia.'; }
  mv -f "$1.parte" "$1"
}
direccion(){
  local d=${1:-}
  [ "$d" ] || { valor PULSEPYME_DIRECCION; return; }
  case $d in
    http://localhost|http://localhost:*|https://*) ;;
    http://*) fallo 'Fuera de este ordenador, la dirección tiene que empezar por https://';;
    *) d=https://$d;;
  esac
  # El programa la comprueba antes de cambiar nada.
  PULSEPYME_DIRECCION=$d PULSEPYME_HTTPS=$(valor PULSEPYME_HTTPS) PULSEPYME_DATOS=$DATOS "$PROGRAMA" comprobar >/dev/null || exit 1
  pon PULSEPYME_DIRECCION "$d"
  aplica
  echo "Ahora se abre en $d"
}
# De una versión no se vuelve a otra anterior: los datos ya están en el formato nuevo.
no_atras(){ # no_atras LA_QUE_HAY LA_NUEVA
  [ "$1" ] && [ "$2" ] && [ "$1" != "$2" ] || return 0
  # Con «~», la 1.0-beta va antes que la 1.0.
  [ "$(printf '%s\n' "$1" "$2" | tr - '~' | sort -V 2>/dev/null | head -n1)" != "$(tr - '~' <<<"$2")" ] ||
    fallo "La $2 es anterior a la $1, que es la que tienes. No se ha cambiado nada."
}
version_pedida(){ # vX.Y.Z o X.Y.Z; sin nada, la última
  local v=${1:-latest}
  v=${v#v}
  case $v in latest) ;; [0-9]*.[0-9]*.[0-9]*) case $v in *[!0-9A-Za-z.-]*) fallo "No es una versión: $v";; esac;; *) fallo "No es una versión: $v. Se escribe como 0.1.0";; esac
  printf '%s' "$v"
}
actualizar(){
  local archivo tmp antes despues quiero base
  quiero=$(version_pedida "${1:-}") || exit 1
  if [ "$quiero" = latest ]; then base=$PROYECTO/releases/latest/download; else base=$PROYECTO/releases/download/v$quiero; fi
  base=${PULSEPYME_DESCARGA:-$base}
  case $(uname -m) in x86_64|amd64) archivo=pulsepyme-linux-amd64;; *) archivo=pulsepyme-linux-arm64;; esac
  antes=$("$PROGRAMA" version | cut -d' ' -f2)
  echo 'Antes de nada, una copia…'
  dentro copia >/dev/null || fallo 'Sin copia no se actualiza. Mira qué pasa con: sudo pulsepyme estado'
  echo 'Descargando…'
  tmp=$(mktemp -d)
  # shellcheck disable=SC2064
  trap "rm -rf '$tmp'" EXIT
  curl -fsSL "$base/$archivo" -o "$tmp/$archivo" && curl -fsSL "$base/SHA256SUMS" -o "$tmp/SHA256SUMS" || fallo 'No se ha podido descargar. No se ha cambiado nada.'
  [ "$(grep -c " $archivo\$" "$tmp/SHA256SUMS")" = 1 ] && (cd "$tmp" && grep " $archivo\$" SHA256SUMS | sha256sum -c --quiet - >/dev/null 2>&1) ||
    fallo 'La descarga no coincide con la publicada. No se ha cambiado nada.'
  install -m 755 "$tmp/$archivo" "$PROGRAMA.nuevo"
  despues=$("$PROGRAMA.nuevo" version 2>/dev/null | cut -d' ' -f2 || true)
  (no_atras "$antes" "$despues") || { rm -f "$PROGRAMA.nuevo"; exit 1; }
  cp -p "$PROGRAMA" "$PROGRAMA.antes"
  mv -f "$PROGRAMA.nuevo" "$PROGRAMA"
  if ! (pon_servicio && aplica); then
    echo 'La versión nueva no arranca. Se vuelve a la que tenías…' >&2
    mv -f "$PROGRAMA.antes" "$PROGRAMA"
    pon_servicio; aplica
    fallo "Sigues con la $antes, y todo está como antes."
  fi
  rm -f "$PROGRAMA.antes"
  "$PROGRAMA" orden nativa >"$0.nueva" && chmod 755 "$0.nueva" && mv -f "$0.nueva" "$0"
  despues=$("$PROGRAMA" version | cut -d' ' -f2)
  if [ "$antes" = "$despues" ]; then echo "Ya tenías $([ "$quiero" != latest ] || printf 'la última, ')la $despues."; else echo "Actualizado: de la $antes a la $despues."; fi
}
restaurar(){
  local archivo=${1:-} paso=''
  [ "$archivo" ] || fallo 'Di qué copia: un archivo, o un nombre de los que salen en «pulsepyme copias»'
  if [ -f "$archivo" ]; then
    # El programa no puede leer en la carpeta de nadie: se le deja una copia en la suya.
    paso=$(mktemp -d "$DATOS/.restaurar.XXXXXX")
    cp "$archivo" "$paso/copia"; chown -R pulsepyme: "$paso"
    archivo=$paso/copia
  else
    dentro copias | grep -F "$archivo ·" >/dev/null || fallo "No está ni en esta carpeta ni en la lista: $archivo"
  fi
  echo 'Se va a dejar todo como estaba en esa copia. Lo que hay ahora se aparta, no se borra.'
  if [ "$(pregunta 'Escribe RECUPERAR para seguir > ')" != RECUPERAR ]; then rm -rf "$paso"; fallo 'No se ha tocado nada.'; fi
  systemctl stop pulsepyme
  install -d -m 700 -o pulsepyme -g pulsepyme /run/pulsepyme
  if ! dentro restaurar "$archivo"; then
    rm -rf "$paso"; arranca; fallo 'No se ha recuperado nada. PulsePyme sigue como estaba.'
  fi
  rm -rf "$paso"
  aplica
  echo 'En marcha.'
}
desinstalar(){
  echo 'Se va a quitar PulsePyme de este equipo.'
  echo '  1  Quitar el programa y dejar los datos, por si vuelves'
  echo '  2  Quitarlo todo, también los datos'
  local que
  que=$(pregunta 'Escribe 1 o 2 > ')
  case $que in
    1) ;;
    2) [ "$(pregunta 'Se borran los clientes, los presupuestos, el correo y las copias. Escribe BORRAR > ')" = BORRAR ] || fallo 'No se ha tocado nada.';;
    *) fallo 'No se ha tocado nada.';;
  esac
  systemctl disable --now pulsepyme >/dev/null 2>&1 || true
  rm -f /etc/systemd/system/pulsepyme.service
  systemctl daemon-reload
  rm -rf "$CASA"
  if [ "$que" = 2 ]; then
    rm -rf "$DATOS" "$AJUSTES"
    userdel pulsepyme 2>/dev/null || true
    echo 'Borrado.'
  else
    echo "Los datos siguen en $DATOS; los ajustes, en $AJUSTES."
  fi
  rm -f "$0"
}
ayuda(){
  cat <<'FIN'
pulsepyme, el CRM de este equipo.

  pulsepyme estado              cómo va y cuándo fue la última copia
  pulsepyme enlace              un enlace para estrenarlo o para volver a entrar si has perdido el acceso
  pulsepyme actualizar [X.Y.Z]  pasa a la última versión, o a la que digas (antes hace una copia)
  pulsepyme direccion [URL]     dice con qué dirección se abre, o la cambia
  pulsepyme copia [ARCHIVO]     hace una copia ahora; con un nombre, la deja en ese archivo
  pulsepyme copias              las copias que hay
  pulsepyme clave               la clave que abre las copias: apúntala fuera de aquí
  pulsepyme restaurar COPIA     deja todo como estaba en esa copia: un archivo, o un nombre de la lista
  pulsepyme parar | iniciar | reiniciar
  pulsepyme registro            los avisos del programa
  pulsepyme desinstalar
FIN
}

case ${1:-ayuda} in
  estado|copias|clave|enlace|salud|copia|restaurar|direccion|actualizar|aplicar|iniciar|parar|reiniciar|desinstalar)
    [ "$(id -u)" = 0 ] || fallo "Ponle «sudo» delante: sudo pulsepyme $1";;
esac
case ${1:-ayuda} in
  estado|copias|clave|enlace|salud) dentro "$@";;
  copia) if [ "${2:-}" = - ]; then dentro copia -; elif [ "${2:-}" ]; then copia_a "$2"; echo "Copia en $2"; else dentro copia; fi;;
  restaurar) restaurar "${2:-}";;
  direccion) direccion "${2:-}";;
  actualizar) actualizar "${2:-}";;
  aplicar) pon_servicio; aplica;;
  iniciar) aplica; echo "En marcha: $(valor PULSEPYME_DIRECCION)/crm";;
  parar) systemctl stop pulsepyme; echo 'Parado.';;
  reiniciar) arranca; listo; echo 'En marcha.';;
  registro) journalctl -u pulsepyme -n 200 -f;;
  desinstalar) desinstalar;;
  version) "$PROGRAMA" version;;
  *) ayuda;;
esac
