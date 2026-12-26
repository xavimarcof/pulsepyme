#!/usr/bin/env bash
# La orden «mostrador» de este equipo, instalado sin Docker. Va dentro del programa y se renueva en cada
# actualización: no la edites. Lo que se puede cambiar está en /etc/mostrador.env.
set -euo pipefail
umask 077

AJUSTES=/etc/mostrador.env
CASA=/usr/local/lib/mostrador
PROGRAMA=$CASA/bin/mostrador
DATOS=/var/lib/mostrador
DESCARGA=${MOSTRADOR_DESCARGA:-__PROYECTO__/releases/latest/download}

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
    export STATE_DIRECTORY=$DATOS RUNTIME_DIRECTORY=/run/mostrador HOME=$DATOS
    cd /
    exec runuser -u mostrador -- "$PROGRAMA" "$@"
  )
}
listo(){
  local i
  for i in $(seq 1 60); do
    ! dentro salud >/dev/null 2>&1 || return 0
    sleep 1
  done
  journalctl -u mostrador -n 20 --no-pager >&2 || true
  fallo 'Mostrador no ha arrancado. Arriba tienes sus últimos avisos.'
}
pon_servicio(){
  local unidad=/etc/systemd/system/mostrador.service
  "$PROGRAMA" orden servicio >"$unidad.nuevo" || { rm -f "$unidad.nuevo"; return 1; }
  chmod 644 "$unidad.nuevo"
  mv -f "$unidad.nuevo" "$unidad"
  systemctl daemon-reload
}
aplica(){ systemctl enable mostrador >/dev/null 2>&1; systemctl restart mostrador; listo; }

# ── Las órdenes ──

copia_a(){ # copia_a ARCHIVO
  dentro copia - >"$1.parte" && [ -s "$1.parte" ] || { rm -f "$1.parte"; fallo 'No se ha podido hacer la copia.'; }
  mv -f "$1.parte" "$1"
}
direccion(){
  local d=${1:-}
  [ "$d" ] || { valor MOSTRADOR_DIRECCION; return; }
  case $d in
    http://localhost|http://localhost:*|https://*) ;;
    http://*) fallo 'Fuera de este ordenador, la dirección tiene que empezar por https://';;
    *) d=https://$d;;
  esac
  # El programa la comprueba antes de cambiar nada.
  MOSTRADOR_DIRECCION=$d MOSTRADOR_HTTPS=$(valor MOSTRADOR_HTTPS) MOSTRADOR_DATOS=$DATOS "$PROGRAMA" comprobar >/dev/null || exit 1
  pon MOSTRADOR_DIRECCION "$d"
  aplica
  echo "Ahora se abre en $d"
}
actualizar(){
  local archivo tmp antes despues
  case $(uname -m) in x86_64|amd64) archivo=mostrador-linux-amd64;; *) archivo=mostrador-linux-arm64;; esac
  antes=$("$PROGRAMA" version | cut -d' ' -f2)
  echo 'Antes de nada, una copia…'
  dentro copia >/dev/null || fallo 'Sin copia no se actualiza. Mira qué pasa con: sudo mostrador estado'
  echo 'Descargando la última versión…'
  tmp=$(mktemp -d)
  # shellcheck disable=SC2064
  trap "rm -rf '$tmp'" EXIT
  curl -fsSL "$DESCARGA/$archivo" -o "$tmp/$archivo" && curl -fsSL "$DESCARGA/SHA256SUMS" -o "$tmp/SHA256SUMS" || fallo 'No se ha podido descargar.'
  [ "$(grep -c " $archivo\$" "$tmp/SHA256SUMS")" = 1 ] && (cd "$tmp" && grep " $archivo\$" SHA256SUMS | sha256sum -c --quiet - >/dev/null 2>&1) ||
    fallo 'La descarga no coincide con la publicada. No se ha cambiado nada.'
  cp -p "$PROGRAMA" "$PROGRAMA.antes"
  install -m 755 "$tmp/$archivo" "$PROGRAMA.nuevo" && mv -f "$PROGRAMA.nuevo" "$PROGRAMA"
  if ! (pon_servicio && aplica); then
    echo 'La versión nueva no arranca. Se vuelve a la que tenías…' >&2
    mv -f "$PROGRAMA.antes" "$PROGRAMA"
    pon_servicio; aplica
    fallo "Sigues con la $antes, y todo está como antes."
  fi
  rm -f "$PROGRAMA.antes"
  "$PROGRAMA" orden nativa >"$0.nueva" && chmod 755 "$0.nueva" && mv -f "$0.nueva" "$0"
  despues=$("$PROGRAMA" version | cut -d' ' -f2)
  if [ "$antes" = "$despues" ]; then echo "Ya tenías la última, la $despues."; else echo "Actualizado: de la $antes a la $despues."; fi
}
restaurar(){
  local archivo=${1:-} paso=''
  [ "$archivo" ] || fallo 'Di qué copia: un archivo, o un nombre de los que salen en «mostrador copias»'
  if [ -f "$archivo" ]; then
    # El programa no puede leer en la carpeta de nadie: se le deja una copia en la suya.
    paso=$(mktemp -d "$DATOS/.restaurar.XXXXXX")
    cp "$archivo" "$paso/copia"; chown -R mostrador: "$paso"
    archivo=$paso/copia
  else
    dentro copias | grep -F "$archivo ·" >/dev/null || fallo "No está ni en esta carpeta ni en la lista: $archivo"
  fi
  echo 'Se va a dejar todo como estaba en esa copia. Lo que hay ahora se aparta, no se borra.'
  if [ "$(pregunta 'Escribe RECUPERAR para seguir > ')" != RECUPERAR ]; then rm -rf "$paso"; fallo 'No se ha tocado nada.'; fi
  systemctl stop mostrador
  install -d -m 700 -o mostrador -g mostrador /run/mostrador
  if ! dentro restaurar "$archivo"; then
    rm -rf "$paso"; systemctl start mostrador; fallo 'No se ha recuperado nada. Mostrador sigue como estaba.'
  fi
  rm -rf "$paso"
  aplica
  echo 'En marcha.'
}
desinstalar(){
  echo 'Se va a quitar Mostrador de este equipo.'
  echo '  1  Quitar el programa y dejar los datos, por si vuelves'
  echo '  2  Quitarlo todo, también los datos'
  local que
  que=$(pregunta 'Escribe 1 o 2 > ')
  case $que in
    1) ;;
    2) [ "$(pregunta 'Se borran los clientes, los presupuestos, el correo y las copias. Escribe BORRAR > ')" = BORRAR ] || fallo 'No se ha tocado nada.';;
    *) fallo 'No se ha tocado nada.';;
  esac
  systemctl disable --now mostrador >/dev/null 2>&1 || true
  rm -f /etc/systemd/system/mostrador.service
  systemctl daemon-reload
  rm -rf "$CASA"
  if [ "$que" = 2 ]; then
    rm -rf "$DATOS" "$AJUSTES"
    userdel mostrador 2>/dev/null || true
    echo 'Borrado.'
  else
    echo "Los datos siguen en $DATOS; los ajustes, en $AJUSTES."
  fi
  rm -f "$0"
}
ayuda(){
  cat <<'FIN'
mostrador, el CRM de este equipo.

  mostrador estado              cómo va y cuándo fue la última copia
  mostrador enlace              un enlace para estrenarlo o para volver a entrar si has perdido el acceso
  mostrador actualizar          pasa a la última versión (antes hace una copia)
  mostrador direccion [URL]     dice con qué dirección se abre, o la cambia
  mostrador copia [ARCHIVO]     hace una copia ahora; con un nombre, la deja en ese archivo
  mostrador copias              las copias que hay
  mostrador clave               la clave que abre las copias: apúntala fuera de aquí
  mostrador restaurar COPIA     deja todo como estaba en esa copia: un archivo, o un nombre de la lista
  mostrador parar | iniciar | reiniciar
  mostrador registro            los avisos del programa
  mostrador desinstalar
FIN
}

case ${1:-ayuda} in
  estado|copias|clave|enlace|salud|copia|restaurar|direccion|actualizar|aplicar|iniciar|parar|reiniciar|desinstalar)
    [ "$(id -u)" = 0 ] || fallo "Ponle «sudo» delante: sudo mostrador $1";;
esac
case ${1:-ayuda} in
  estado|copias|clave|enlace|salud) dentro "$@";;
  copia) if [ "${2:-}" = - ]; then dentro copia -; elif [ "${2:-}" ]; then copia_a "$2"; echo "Copia en $2"; else dentro copia; fi;;
  restaurar) restaurar "${2:-}";;
  direccion) direccion "${2:-}";;
  actualizar) actualizar;;
  aplicar) pon_servicio; aplica;;
  iniciar) aplica; echo "En marcha: $(valor MOSTRADOR_DIRECCION)/crm";;
  parar) systemctl stop mostrador; echo 'Parado.';;
  reiniciar) systemctl restart mostrador; listo; echo 'En marcha.';;
  registro) journalctl -u mostrador -n 200 -f;;
  desinstalar) desinstalar;;
  version) "$PROGRAMA" version;;
  *) ayuda;;
esac
