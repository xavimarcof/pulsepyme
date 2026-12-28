#!/usr/bin/env bash
# La orden «pulsepyme» de este equipo. La deja instalar.sh y se renueva en cada actualización: no la edites.
# Lo que se puede cambiar está en ajustes.env, en su misma carpeta.
set -euo pipefail
umask 077

CASA=${PULSEPYME_CASA:-__CASA__}
IMAGEN=${PULSEPYME_IMAGEN:-__IMAGEN__}
# Pone la carpeta y la imagen en una orden recién sacada del programa. «_[_]» es «__»: escrito así, no se cambia
# a sí mismo al pasar por aquí.
rellena(){ sed "s|_[_]CASA__|$CASA|; s|_[_]IMAGEN__|$IMAGEN|"; }
# La orden de la beta 1 y la de la beta 2 dejaban esta sin rellenar al actualizar. Se rellena ella, con lo que
# dice el contenedor.
case $CASA$IMAGEN in *_[_]*)
  de(){ docker inspect -f "$1" pulsepyme 2>/dev/null || true; }
  case $CASA in _[_]*) CASA=$(de '{{index .Config.Labels "com.docker.compose.project.working_dir"}}');; esac
  case $IMAGEN in _[_]*) IMAGEN=$(de '{{.Config.Image}}') IMAGEN=${IMAGEN%:*};; esac
  CASA=${CASA:-/opt/pulsepyme} IMAGEN=${IMAGEN:-ghcr.io/xavimarcof/pulsepyme}
  if rellena <"$0" >"$0.nueva" 2>/dev/null; then chmod 755 "$0.nueva" && mv -f "$0.nueva" "$0"; fi;;
esac
AJUSTES=$CASA/ajustes.env

fallo(){ printf '\n%s\n' "$*" >&2; exit 1; }
valor(){ sed -n "s/^$1=//p" "$AJUSTES" 2>/dev/null | tail -n1; }
pon(){ # pon NOMBRE VALOR: lo cambia si está, y si no, lo añade
  local nuevo=$AJUSTES.nuevo
  { grep -v "^$1=" "$AJUSTES" 2>/dev/null || true; printf '%s=%s\n' "$1" "$2"; } >"$nuevo"
  mv -f "$nuevo" "$AJUSTES"
}
compose(){ docker compose --project-directory "$CASA" -f "$CASA/compose.yaml" "$@"; }
dentro(){ compose exec -T pulsepyme pulsepyme "$@"; }
pregunta(){ # pregunta TEXTO: lee del teclado aunque la entrada venga de otro sitio
  local r
  { read -r -p "$1" r </dev/tty; } 2>/dev/null || fallo 'Hace falta un teclado para contestar.'
  printf '%s' "$r"
}

# ── Escribir la configuración ──

puertos(){
  # Detrás de otro (tu servidor web o Tailscale) solo se escucha en este equipo: quien manda ahí las visitas es
  # quien dice de dónde vienen y de quién son.
  case $(valor PULSEPYME_ACCESO):$(valor PULSEPYME_HTTPS):$1 in
    tailscale:*|*:otro:*|*:http://*) printf '      - "127.0.0.1:%s:8080"\n' "$(valor PUERTO)";;
    *) printf '      - "80:8080"\n      - "443:8443"\n';;
  esac
}
escribe(){
  local d version
  d=$(valor PULSEPYME_DIRECCION) version=$(valor VERSION)
  cat >"$CASA/compose.yaml.nuevo" <<FIN
# Lo escribe la orden «pulsepyme» a partir de ajustes.env: si cambias algo aquí, se pierde. Para añadir
# cosas tuyas, crea compose.propio.yaml y úsalo con «docker compose -f».
name: pulsepyme
services:
  pulsepyme:
    image: $IMAGEN:${version:-latest}
    container_name: pulsepyme
    restart: unless-stopped
    env_file: ajustes.env
    ports:
$(puertos "$d")
    volumes:
      - datos:/datos
    extra_hosts: ["host.docker.internal:host-gateway"]
    read_only: true
    tmpfs:
      - /tmp
      - /run/pulsepyme:uid=10001,gid=10001,mode=700
    cap_drop: [ALL]
    security_opt: ["no-new-privileges:true"]
    stop_grace_period: 20s
    logging:
      options: { max-size: 10m, max-file: "3" }
volumes:
  datos:
    name: pulsepyme
FIN
  mv -f "$CASA/compose.yaml.nuevo" "$CASA/compose.yaml"
}
listo(){
  local i
  for i in $(seq 1 90); do
    case $(docker inspect -f '{{.State.Health.Status}}' pulsepyme 2>/dev/null) in
      healthy) return 0;;
    esac
    [ "$(docker inspect -f '{{.State.Restarting}}' pulsepyme 2>/dev/null)" != true ] || break
    sleep 1
  done
  compose logs --tail 20 >&2 || true
  fallo 'PulsePyme no ha arrancado. Arriba tienes sus últimos avisos.'
}
aplica(){ escribe; compose up -d --quiet-pull --remove-orphans >/dev/null 2>"$CASA/ultimo-error" || { cat "$CASA/ultimo-error" >&2; fallo 'Docker no ha podido ponerlo en marcha.'; }; rm -f "$CASA/ultimo-error"; listo; }

# ── Las órdenes ──

copia_a(){ # copia_a ARCHIVO
  dentro copia - >"$1.parte" && [ -s "$1.parte" ] || { rm -f "$1.parte"; fallo 'No se ha podido hacer la copia.'; }
  mv -f "$1.parte" "$1"
}
direccion(){
  local d=${1:-}
  [ "$d" ] || { valor PULSEPYME_DIRECCION; return; }
  case $d in
    http://localhost:*) pon PUERTO "${d##*:}";;
    http://localhost) pon PUERTO 80;;
    http://*) fallo 'Fuera de este ordenador, la dirección tiene que empezar por https://';;
    https://*) ;;
    *) d=https://$d;;
  esac
  # El programa la comprueba antes de cambiar nada.
  docker run --rm -e "PULSEPYME_DIRECCION=$d" -e "PULSEPYME_HTTPS=$(valor PULSEPYME_HTTPS)" "$IMAGEN:$(valor VERSION)" comprobar >/dev/null || exit 1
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
  local antes despues tenia quiero vieja
  quiero=$(version_pedida "${1:-}") || exit 1
  # La que se puso al instalar con --version no ata: «actualizar» pasa a la última.
  vieja=$(valor VERSION) vieja=${vieja:-latest}
  tenia=$(docker inspect -f '{{.Image}}' pulsepyme 2>/dev/null) || fallo 'PulsePyme no está en marcha. Ponlo con: pulsepyme iniciar'
  antes=$(dentro version 2>/dev/null | cut -d' ' -f2 || true)
  echo 'Antes de nada, una copia…'
  dentro copia >/dev/null || fallo 'Sin copia no se actualiza. Mira qué pasa con: pulsepyme estado'
  echo 'Descargando…'
  docker pull -q "$IMAGEN:$quiero" >/dev/null || fallo 'No se ha podido descargar. No se ha cambiado nada.'
  no_atras "$antes" "$(docker run --rm "$IMAGEN:$quiero" version 2>/dev/null | cut -d' ' -f2 || true)"
  # La orden nueva viene con la versión nueva y es la que sigue.
  cp -p "$0" "$0.antes"
  pon VERSION "$quiero"
  renueva
  if ! PULSEPYME_CASA=$CASA "$0" aplicar; then
    echo 'La versión nueva no arranca. Se vuelve a la que tenías…' >&2
    pon VERSION "$vieja"
    docker tag "$tenia" "$IMAGEN:$vieja"
    mv -f "$0.antes" "$0"
    PULSEPYME_CASA=$CASA "$0" aplicar
    fallo "Sigues con la $antes, y todo está como antes."
  fi
  rm -f "$0.antes"
  despues=$(dentro version | cut -d' ' -f2)
  if [ "$antes" = "$despues" ]; then echo "Ya tenías $([ "$quiero" != latest ] || printf 'la última, ')la $despues."; else echo "Actualizado: de la $antes a la $despues."; fi
}
renueva(){
  local nueva=$0.nueva
  docker run --rm "$IMAGEN:$(valor VERSION)" orden | rellena >"$nueva"
  [ -s "$nueva" ] && chmod 755 "$nueva" && mv -f "$nueva" "$0"
}
restaurar(){
  local archivo=${1:-} carpeta
  [ "$archivo" ] || fallo 'Di qué copia: un archivo, o un nombre de los que salen en «pulsepyme copias»'
  # El programa no tiene permiso para leer en tus carpetas: se le deja una copia donde solo llegan él y tú.
  rm -rf "$CASA/.restaurar"
  mkdir "$CASA/.restaurar"
  carpeta=$CASA/.restaurar/copia
  mkdir -m 755 "$carpeta"
  if [ -f "$archivo" ]; then
    install -m 644 "$archivo" "$carpeta/copia"
    archivo=/copia/copia
  else
    dentro copias | grep -F "$archivo ·" >/dev/null || fallo "No está ni en esta carpeta ni en la lista: $archivo"
  fi
  echo 'Se va a dejar todo como estaba en esa copia. Lo que hay ahora se aparta, no se borra.'
  [ "$(pregunta 'Escribe RECUPERAR para seguir > ')" = RECUPERAR ] || fallo 'No se ha tocado nada.'
  compose stop >/dev/null 2>&1
  if ! docker run --rm -it --read-only --tmpfs /tmp --tmpfs /run/pulsepyme:uid=10001,mode=700 --cap-drop ALL \
      --env-file "$AJUSTES" -v pulsepyme:/datos -v "$carpeta:/copia:ro" "$IMAGEN:$(valor VERSION)" restaurar "$archivo"; then
    rm -rf "$CASA/.restaurar"; compose start >/dev/null; fallo 'No se ha recuperado nada. PulsePyme sigue como estaba.'
  fi
  rm -rf "$CASA/.restaurar"
  aplica
  echo 'En marcha.'
}
desinstalar(){
  echo 'Se va a quitar PulsePyme de este equipo.'
  echo '  1  Quitar el programa y dejar los datos, por si vuelves'
  echo '  2  Quitarlo todo, también los datos'
  case $(pregunta 'Escribe 1 o 2 > ') in
    1) compose down >/dev/null; echo "Los datos siguen en el volumen de Docker «pulsepyme»; la configuración, en $CASA.";;
    2)
      [ "$(pregunta 'Se borran los clientes, los presupuestos, el correo y las copias. Escribe BORRAR > ')" = BORRAR ] || fallo 'No se ha tocado nada.'
      compose down -v >/dev/null
      rm -f "$CASA/ajustes.env" "$CASA/compose.yaml"; rmdir "$CASA" 2>/dev/null || true
      echo 'Borrado.';;
    *) fallo 'No se ha tocado nada.';;
  esac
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
  estado|copias|enlace|salud) dentro "$@";;
  clave) compose exec pulsepyme pulsepyme clave;;
  copia) if [ "${2:-}" = - ]; then dentro copia -; elif [ "${2:-}" ]; then copia_a "$2"; echo "Copia en $2"; else dentro copia; fi;;
  restaurar) restaurar "${2:-}";;
  direccion) direccion "${2:-}";;
  actualizar) actualizar "${2:-}";;
  aplicar) aplica;;
  iniciar) aplica; echo "En marcha: $(valor PULSEPYME_DIRECCION)/crm";;
  parar) compose stop >/dev/null; echo 'Parado.';;
  reiniciar) compose restart >/dev/null; listo; echo 'En marcha.';;
  registro) compose logs --tail 200 -f;;
  desinstalar) desinstalar;;
  version) dentro version;;
  *) ayuda;;
esac
