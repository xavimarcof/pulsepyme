#!/usr/bin/env bash
# Instala PulsePyme, un CRM para pequeñas empresas y autónomos.
#
#   curl -fsSL https://raw.githubusercontent.com/xavimarcof/pulsepyme/main/instalar.sh | bash
#
# Pregunta para qué lo quieres y lo deja en marcha. Para quien prefiere no contestar:
#
#   --local [PUERTO]     probarlo en este ordenador
#   --dominio DIRECCION  en un servidor, con un dominio o con su IP, y el https puesto
#   --detras URL         detrás de un servidor web que ya tienes; escucha en 127.0.0.1:8080 (o en --puerto)
#   --sin-docker         en vez de un contenedor, un servicio de systemd (Linux)
#   --version X.Y.Z      una versión concreta, en vez de la última
#   --si                 no pregunta nada: acepta instalar lo que falte
set -euo pipefail
umask 022

# De dónde se descarga. Se cambia para probar una versión propia o desde una copia dentro de tu red: lo que venga
# de ahí se ejecuta con permisos de administración, así que se dice al empezar.
PROYECTO=${PULSEPYME_PROYECTO:-https://github.com/xavimarcof/pulsepyme}
IMAGEN=${PULSEPYME_IMAGEN:-ghcr.io/xavimarcof/pulsepyme}

if [ -t 1 ]; then N=$(printf '\033[1m') F=$(printf '\033[0m') G=$(printf '\033[2m'); else N='' F='' G=''; fi
di(){ printf '%s\n' "$*"; }
fallo(){ printf '\n%s\n' "$*" >&2; exit 1; }
hay(){ command -v "$1" >/dev/null 2>&1; }
# Deja la respuesta en $R. No se llama dentro de $(…): ahí «fallo» no pararía la instalación.
pregunta(){
  R=''
  [ ! "$si" ] || return 0
  { read -r -p "$1" R </dev/tty; } 2>/dev/null ||
    fallo 'No hay teclado para contestar y no se ha instalado nada. Di cómo lo quieres (--local, --dominio…) y añade --si para aceptar lo que haga falta instalar.'
}
# El huso del equipo. Casi todos los servidores vienen en UTC, y las horas saldrían mal.
huso(){
  local h
  h=$( (cat /etc/timezone 2>/dev/null || readlink /etc/localtime 2>/dev/null | sed 's|.*zoneinfo/||') | head -n1)
  case ${h#/} in Etc/*) ;; */*) printf '%s' "$h"; return;; esac
  printf 'Europe/Madrid'
}
# Con permisos de administración, vengan de donde vengan.
raiz(){ if [ "$(id -u)" = 0 ]; then "$@"; elif hay sudo; then sudo "$@"; else fallo 'Hacen falta permisos de administración para esto, y no está sudo.'; fi; }

principal(){
modo='' direccion='' puerto='' version=latest si='' nativo=''
while [ $# -gt 0 ]; do
  case $1 in
    --local) modo=local; case ${2:-} in ''|--*) ;; *) puerto=$2; shift;; esac;;
    --dominio) modo=servidor direccion=${2:-}; [ "$direccion" ] || fallo 'Falta la dirección'; shift;;
    --detras) modo=detras direccion=${2:-}; [ "$direccion" ] || fallo 'Falta la dirección'; shift;;
    --puerto) puerto=${2:-}; shift;;
    --version) version=${2:-}; [ "$version" ] || fallo 'Falta la versión'; version=${version#v}; shift;;
    --sin-docker) nativo=1;;
    --si) si=1;;
    -h|--help|--ayuda) sed -n '2,16p' "$0" 2>/dev/null | sed 's/^# \{0,1\}//'; exit 0;;
    *) fallo "No conozco la opción $1";;
  esac
  shift
done
case $puerto in *[!0-9]*) fallo 'El puerto es un número';; esac

di "${N}PulsePyme${F} · instalación"
for otro in "${PULSEPYME_PROYECTO:-}" "${PULSEPYME_IMAGEN:-}" "${PULSEPYME_DESCARGA:-}"; do
  [ ! "$otro" ] || di "Ojo: se descarga de $otro, no del sitio de PulsePyme."
done
sistema=$(uname -s)
[ "$sistema" = Linux ] || [ "$sistema" = Darwin ] || fallo "En este sistema se instala con Docker Desktop: $PROYECTO#windows"
[ ! "$nativo" ] || [ "$sistema" = Linux ] || fallo 'Sin Docker solo funciona en Linux.'

[ "$modo" ] || elige
[ "$modo" != servidor ] || con_dominio
puerto=${puerto:-8080}
[ "$modo" != local ] || direccion=http://localhost:$puerto
[ "$modo" = servidor ] && libres 80 443 || libres "$puerto"

if [ "$nativo" ]; then instala_nativo; else instala_docker; fi
}
elige(){
  di "
¿Para qué lo quieres?

  ${N}1${F}  Probarlo en este ordenador
     ${G}Se abre en http://localhost:8080, solo desde aquí. Se quita sin dejar rastro.${F}
  ${N}2${F}  Usarlo de verdad, en un servidor
     ${G}Se abre desde cualquier sitio, con https. Hace falta un servidor con IP pública.${F}
  ${N}3${F}  Ponerlo detrás de un servidor web que ya tengo
     ${G}nginx, Caddy, Traefik… El https lo pones tú.${F}
"
  pregunta 'Escribe 1, 2 o 3 > '
  case $R in
    1|'') modo=local;;
    2) modo=servidor;;
    3)
      modo=detras
      pregunta 'Dirección con la que se abrirá (https://crm.tuempresa.com) > '
      direccion=$R
      [ "$direccion" ] || fallo 'Sin dirección no se puede seguir.';;
    *) fallo 'Escribe 1, 2 o 3.';;
  esac
}
publica(){ # ¿Es una IP a la que se llega desde internet?
  case $1 in
    ''|10.*|127.*|169.254.*|192.168.*|0.*|100.6[4-9].*|100.[7-9][0-9].*|100.1[01][0-9].*|100.12[0-7].*) return 1;;
    172.1[6-9].*|172.2[0-9].*|172.3[01].*) return 1;;
    *.*.*.*) return 0;;
    *) return 1;;
  esac
}
mi_ip(){
  local ip=''
  if hay ip; then ip=$(ip -4 route get 1.1.1.1 2>/dev/null | sed -n 's/.* src \([0-9.]*\).*/\1/p' | head -n1); fi
  # Detrás de un traductor de direcciones, el servidor no sabe cuál es la suya: se pregunta fuera.
  publica "$ip" || ip=$(curl -4 -fsS --max-time 8 https://icanhazip.com 2>/dev/null | tr -d '[:space:]' || true)
  if publica "$ip"; then printf '%s' "$ip"; fi
}
con_dominio(){
  local ip suya
  ip=$(mi_ip)
  if [ ! "$direccion" ]; then
    di "
¿Con qué dirección se va a abrir?

  Si tienes un dominio, escribe la que quieras: crm.tuempresa.com
  ${G}Antes, en el panel del dominio, crea un registro A con ese nombre y la IP ${ip:-de este servidor}.${F}"
    [ ! "$ip" ] || di "
  Si no tienes ninguno, pulsa Intro y se abrirá en https://$ip
  ${G}Lleva https igual. Podrás poner un dominio después con «pulsepyme direccion».${F}"
    di
    pregunta 'Dirección > '
    direccion=${R:-$ip}
    [ "$direccion" ] || fallo 'No se sabe la IP de este servidor. Escribe un dominio.'
  fi
  direccion=${direccion#https://} direccion=${direccion%/}
  case $direccion in *[!0-9.]*) ;; *) direccion=https://$direccion; return;; esac
  # Avisar ahora ahorra esperar a un certificado que no va a llegar.
  suya=$( (hay getent && getent ahostsv4 "$direccion" || true) | awk '{print $1; exit}')
  if hay getent && [ ! "$suya" ]; then
    di "
$direccion todavía no lleva a ningún sitio. Crea en tu dominio un registro A que apunte a ${ip:-este servidor}.
Se puede instalar ya: en cuanto el dominio funcione, pondrá el https solo."
  elif [ "$suya" ] && [ "$ip" ] && [ "$suya" != "$ip" ]; then
    di "
$direccion apunta a $suya, y este servidor es $ip. Si no hay nada en medio, cámbialo en el panel de tu dominio."
  fi
  if [ ! "$suya" ] || [ "$suya" != "$ip" ]; then
    pregunta '¿Seguimos? [S/n] > '
    case $R in [nN]*) fallo 'No se ha instalado nada.';; esac
  fi
  direccion=https://$direccion
}
libres(){
  local p
  # Lo que ya está puesto se actualiza, y sus puertos los usa él.
  [ ! "$nativo" ] || [ ! -e /usr/local/lib/pulsepyme/bin/pulsepyme ] || return 0
  for p in "$@"; do
    if (exec 3<>"/dev/tcp/127.0.0.1/$p") 2>/dev/null; then
      if hay docker && docker ps --format '{{.Names}} {{.Ports}}' 2>/dev/null | grep "^pulsepyme .*:$p->" >/dev/null; then continue; fi
      if [ "$p" = 80 ] || [ "$p" = 443 ]; then
        fallo "El puerto $p ya lo usa otro programa, quizá un servidor web. Ponlo detrás de él: elige la opción 3, o usa --detras https://…"
      fi
      fallo "El puerto $p está ocupado. Elige otro: --puerto 8090"
    fi
  done
}

# ── Con Docker ──

docker_listo(){
  if ! hay docker; then
    [ "$sistema" = Linux ] || fallo 'Instala antes Docker Desktop (https://www.docker.com/products/docker-desktop), ábrelo y repite esta orden.'
    di '
Hace falta Docker, que es donde se ejecuta, y no está instalado.'
    [ "$si" ] || di 'Si no lo quieres, di que no y repite la orden con --sin-docker.'
    pregunta '¿Lo instalo con su instalador oficial (get.docker.com)? [S/n] > '
    case $R in [nN]*) fallo 'Instala Docker y repite, o usa --sin-docker.';; esac
    guion=$(mktemp)
    curl -fsSL https://get.docker.com -o "$guion" || fallo 'No se ha podido descargar Docker.'
    raiz sh "$guion" >/dev/null || fallo 'Docker no se ha podido instalar.'
    rm -f "$guion"
    raiz systemctl enable --now docker >/dev/null 2>&1 || true
  fi
  D=docker
  if ! docker info >/dev/null 2>&1; then
    if [ "$sistema" = Linux ] && raiz docker info >/dev/null 2>&1; then
      D='raiz docker'
    else
      fallo 'Docker está instalado, pero no en marcha. Ábrelo y repite esta orden.'
    fi
  fi
  $D compose version >/dev/null 2>&1 || fallo 'A tu Docker le falta «docker compose». Instala el paquete docker-compose-plugin (o docker-compose-v2) y repite.'
}
instala_docker(){
  docker_listo
  # Quien usa Docker sin ser root se lo queda en su carpeta; un servidor, en la del sistema.
  if [ "$D" = docker ] && [ "$(id -u)" != 0 ]; then
    casa=${PULSEPYME_CASA:-$HOME/.pulsepyme} orden=${PULSEPYME_ORDEN:-$HOME/.local/bin/pulsepyme} con=''
  else
    casa=${PULSEPYME_CASA:-/opt/pulsepyme} orden=${PULSEPYME_ORDEN:-/usr/local/bin/pulsepyme} con=raiz
  fi
  if [ -e "$casa/ajustes.env" ]; then
    fallo "Ya está instalado en $casa. Para actualizarlo: pulsepyme actualizar"
  fi
  # Antes de la 28, Docker dejaba llegar desde la red local a lo que se abría solo para este equipo.
  if [ "$modo" != servidor ]; then
    vieja=$($D version -f '{{.Server.Version}}' 2>/dev/null | cut -d. -f1)
    case $vieja in
      ''|*[!0-9]*) ;;
      *) [ "$vieja" -ge 28 ] || di "
Tu Docker es el $vieja. Con los anteriores al 28, alguien de tu misma red podría llegar a lo que solo debería
abrirse desde este equipo. Actualízalo cuando puedas.";;
    esac
  fi
  di "
Descargando…"
  $D pull -q "$IMAGEN:$version" >/dev/null || fallo 'No se ha podido descargar. Comprueba la conexión y repite.'
  https=''; [ "$modo" != detras ] || https=otro
  $D run --rm -e "PULSEPYME_DIRECCION=$direccion" -e "PULSEPYME_HTTPS=$https" "$IMAGEN:$version" comprobar >/dev/null || exit 1
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  $D run --rm "$IMAGEN:$version" orden | sed "s|__CASA__|$casa|; s|__IMAGEN__|$IMAGEN|" >"$tmp/orden"
  [ -s "$tmp/orden" ] || fallo 'La descarga ha llegado incompleta. Repite.'
  cat >"$tmp/ajustes" <<FIN
# Los ajustes de esta instalación. Después de cambiar algo: pulsepyme iniciar
# Todos están explicados en $PROYECTO/blob/main/docs/configuracion.md
PULSEPYME_DIRECCION=$direccion
PULSEPYME_HTTPS=$https
PUERTO=$puerto
VERSION=$version
TZ=$(huso)
FIN
  $con mkdir -p "$casa" "$(dirname "$orden")"
  $con chmod 700 "$casa"
  $con cp "$tmp/ajustes" "$casa/ajustes.env"
  $con cp "$tmp/orden" "$orden"
  $con chmod 755 "$orden"
  di 'Arrancando…'
  $con "$orden" aplicar
  acaba "$con" "$orden"
}
# ── Sin Docker ──

instala_nativo(){
  hay systemctl || fallo 'Sin Docker hace falta systemd.'
  case $(uname -m) in x86_64|amd64) arq=amd64;; aarch64|arm64) arq=arm64;; *) fallo "No hay ejecutable para $(uname -m).";; esac
  if [ "$version" = latest ]; then base=$PROYECTO/releases/latest/download; else base=$PROYECTO/releases/download/v$version; fi
  base=${PULSEPYME_DESCARGA:-$base}
  if [ -e /usr/local/lib/pulsepyme/bin/pulsepyme ] && [ -e /etc/pulsepyme.env ]; then
    di "Ya estaba instalado: se pone $([ "$version" = latest ] && echo 'la última versión' || echo "la $version") y se dejan los ajustes como están."
    raiz env PULSEPYME_DESCARGA="$base" /usr/local/bin/pulsepyme actualizar
    return
  fi
  if ! python3 -I -c 'import cryptography.fernet' 2>/dev/null || [ ! -d /usr/share/zoneinfo/Europe ]; then
    di '
Faltan Python 3 y su módulo de cifrado, que se usan para conectar el correo.'
    pregunta '¿Los instalo? [S/n] > '
    case $R in [nN]*) fallo 'Instala python3, python3-cryptography y tzdata, y repite.';; esac
    if hay apt-get; then raiz apt-get update -qq && raiz env DEBIAN_FRONTEND=noninteractive apt-get install -y -qq python3 python3-cryptography tzdata >/dev/null
    elif hay dnf; then raiz dnf install -y -q python3 python3-cryptography tzdata
    elif hay pacman; then raiz pacman -S --noconfirm --needed python python-cryptography tzdata
    elif hay zypper; then raiz zypper -n install python3 python3-cryptography timezone
    else fallo 'Instala python3 con el módulo cryptography y tzdata, y repite.'; fi
  fi
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  di '
Descargando…'
  for f in "pulsepyme-linux-$arq" SHA256SUMS; do
    curl -fsSL "$base/$f" -o "$tmp/$f" || fallo "No se ha podido descargar $f."
  done
  [ "$(grep -c " pulsepyme-linux-$arq\$" "$tmp/SHA256SUMS")" = 1 ] && (cd "$tmp" && grep " pulsepyme-linux-$arq\$" SHA256SUMS | sha256sum -c --quiet -) ||
    fallo 'La descarga no coincide con la publicada. No se ha instalado nada.'
  # Se prueba ya en su sitio: en muchos servidores no se puede ejecutar nada desde la carpeta temporal.
  programa=/usr/local/lib/pulsepyme/bin/pulsepyme
  raiz install -d -m 755 /usr/local/lib/pulsepyme "${programa%/*}"
  raiz install -m 755 "$tmp/pulsepyme-linux-$arq" "$programa"
  https=''; [ "$modo" != detras ] || https=otro
  PULSEPYME_DIRECCION=$direccion PULSEPYME_HTTPS=$https PULSEPYME_DATOS=/var/lib/pulsepyme "$programa" comprobar >/dev/null || { raiz rm -f "$programa"; exit 1; }
  {
    echo '# Los ajustes de PulsePyme. Después de cambiar algo: sudo pulsepyme reiniciar'
    echo "# Todos están explicados en $PROYECTO/blob/main/docs/configuracion.md"
    echo "PULSEPYME_DIRECCION=$direccion"
    echo "PULSEPYME_HTTPS=$https"
    [ "$modo" != detras ] || echo "PULSEPYME_ESCUCHA=127.0.0.1:$puerto"
    echo "TZ=$(huso)"
  } >"$tmp/env"
  "$programa" orden nativa >"$tmp/orden"
  # Si ya estuvo instalado, sus ajustes y sus datos siguen ahí y se dejan como están.
  [ -e /etc/pulsepyme.env ] || raiz install -m 644 "$tmp/env" /etc/pulsepyme.env
  id pulsepyme >/dev/null 2>&1 || raiz useradd --system --no-create-home --shell /usr/sbin/nologin pulsepyme
  raiz install -m 755 "$tmp/orden" /usr/local/bin/pulsepyme
  di 'Arrancando…'
  raiz /usr/local/bin/pulsepyme aplicar
  acaba raiz /usr/local/bin/pulsepyme
}
acaba(){ # acaba CON ORDEN
  $1 "$2" enlace
  if [ "$modo" = servidor ]; then
    di "Si el navegador dice que no llega, abre los puertos 80 y 443 en el cortafuegos de tu proveedor. Cómo va el https:
  pulsepyme estado
"
  fi
  di "Guarda también la clave de las copias, fuera de este equipo:  pulsepyme clave
Todo lo que puedes hacer desde aquí:                         pulsepyme ayuda"
  case :$PATH: in *:"$(dirname "$2")":*) ;; *) di "
La orden está en $2. Para escribirla sin la ruta, añade esa carpeta a tu PATH.";; esac
}
# Todo dentro de una función: si la descarga se corta a medias, no se ejecuta nada.
principal "$@"
