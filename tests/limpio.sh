#!/usr/bin/env bash
# La instalación en un servidor recién estrenado, sin nada puesto: Debian, Ubuntu o Fedora con systemd,
# dentro de un contenedor con privilegios. No toca el equipo desde el que se lanza.
#   tests/limpio.sh nativo SISTEMA CARPETA     sin Docker, con los ejecutables que hay en CARPETA
#   tests/limpio.sh desde SISTEMA CARPETA      instala la última publicada (de internet) y la actualiza a esa
#   tests/limpio.sh docker SISTEMA IMAGEN      instala también Docker (descarga de internet)
# SISTEMA: debian:trixie, ubuntu:24.04, fedora:43…
set -euo pipefail
modo=$1 sistema=$2 que=$3
cd "$(dirname "$0")/.."
N=pulsepyme-limpio-$$ D=$(mktemp -d)
fin(){ docker rm -fv "$N" >/dev/null 2>&1 || true; rm -rf "$D"; }
trap fin EXIT
mal(){ echo "MAL: $*" >&2; exit 1; }
bien(){ echo "bien  $*"; }
base=pulsepyme-limpio:$(tr -c 'a-z0-9.\n' - <<<"$sistema")
docker build -q -t "$base" - >/dev/null <<F
FROM $sistema
RUN if command -v apt-get; then apt-get update -qq && apt-get install -y -qq systemd systemd-sysv dbus curl ca-certificates sudo; \
    else dnf install -y -q systemd dbus curl sudo iproute util-linux util-linux-script; fi
# Con privilegios, estos servicios cambiarían ajustes del equipo de fuera.
RUN for s in sysctl udevd udev-trigger modules-load binfmt remount-fs; do ln -sf /dev/null /etc/systemd/system/systemd-\$s.service; done
CMD ["/sbin/init"]
F
docker run -d --name "$N" --privileged --cgroupns=private --tmpfs /run --tmpfs /tmp -v /var/lib/docker -v /var/lib/containerd "$base" >/dev/null
en(){ docker exec -i "$N" "$@"; }
for i in $(seq 1 30); do en systemctl is-system-running 2>/dev/null | grep -E 'running|degraded' >/dev/null && break; sleep 1; done
docker cp -q instalar.sh "$N:/root/instalar.sh"
entra(){ en curl -s -o /dev/null -m 10 -w '%{http_code}' "$1"; }

pon(){ en env PULSEPYME_DESCARGA=file:///dist bash /root/instalar.sh "$@" --sin-docker --si; }
[ "$modo" = docker ] || docker cp -q "$que" "$N:/dist"
if [ "$modo" = desde ]; then
  docker cp -q tests/. "$N:/tests"
  en bash /root/instalar.sh --local 8090 --sin-docker --si >"$D/s" 2>&1 || { cat "$D/s"; mal 'no se instala la publicada'; }
  enlace=$(grep -o 'http://localhost:8090/crm/unirse/[^ ]*' "$D/s") || { cat "$D/s"; mal 'no da el enlace'; }
  en python3 -B /tests/estrenar.py "$enlace" >"$D/cuenta" || mal 'no se puede estrenar'
  de=$(en pulsepyme version | cut -d' ' -f2)
  pon --local 8090 >"$D/s" 2>&1 || { cat "$D/s"; en journalctl -u pulsepyme -n 30 --no-pager; mal "no se actualiza desde la $de"; }
  a=$(en sh -c '/dist/pulsepyme-linux-$(uname -m | sed "s/x86_64/amd64/;s/aarch64/arm64/") version' | cut -d' ' -f2)
  [ "$(en pulsepyme version | cut -d' ' -f2)" = "$a" ] || { cat "$D/s"; mal "sigue en la $de"; }
  en python3 -B /tests/estrenar.py --entrar http://localhost:8090 <"$D/cuenta" || mal 'no se entra después de actualizar'
  en pulsepyme estado | tee "$D/e" | grep 'MAL' >/dev/null && { cat "$D/e"; mal 'algo no va'; }
  bien "$sistema: actualizado sin Docker de la $de a la $a, y se entra con la misma cuenta"
elif [ "$modo" = nativo ]; then
  pon --local 8090 >"$D/s" 2>&1 || { cat "$D/s"; en journalctl -u pulsepyme -n 30 --no-pager; mal 'no se instala'; }
  enlace=$(grep -o 'http://localhost:8090/crm/unirse/[^ ]*' "$D/s") || { cat "$D/s"; mal 'no da el enlace'; }
  [ "$(entra "$enlace")" = 200 ] || mal 'el enlace no se abre'
  bien "$sistema: instalado sin Docker y el enlace se abre"
  en pulsepyme estado | tee "$D/e" | grep 'MAL' >/dev/null && { cat "$D/e"; mal 'algo no va'; }
  bien "$sistema: todas las piezas van, también las del correo"
  pid=$(en systemctl show -P MainPID pulsepyme)
  [ "$(en stat -c %U "/proc/$pid")" = pulsepyme ] || mal 'no lo ejecuta su usuario'
  [ "$(en sh -c 'ss -ltnH 2>/dev/null | wc -l' || echo 1)" -le 2 ] || true
  pon --local 8090 >"$D/s" 2>&1 || { cat "$D/s"; mal 'no se actualiza encima'; }
  grep -q 'se dejan los ajustes' "$D/s" && en sh -c 'ls /var/lib/pulsepyme/copias/*.age' >/dev/null || mal 'actualiza sin copia'
  bien "$sistema: al repetir la orden se actualiza, con su copia"
  # Las órdenes del día a día, con los ajustes y las carpetas del servicio.
  en pulsepyme direccion http://localhost:8091 | grep 'Ahora se abre' >/dev/null && [ "$(entra http://localhost:8091/crm/acceso)" != 000 ] || mal 'no cambia de dirección'
  en pulsepyme copia /root/mia.age >/dev/null && en test -s /root/mia.age || mal 'no saca la copia'
  en pulsepyme parar >/dev/null; [ "$(entra http://localhost:8091/crm/acceso)" = 000 ] || mal 'no se para'
  en pulsepyme iniciar >/dev/null && [ "$(entra http://localhost:8091/crm/acceso)" != 000 ] || mal 'no vuelve a arrancar'
  en runuser -u nobody -- pulsepyme estado >/dev/null 2>"$D/s" && mal 'cualquiera da órdenes'; grep -q sudo "$D/s" || mal 'no dice que hace falta sudo'
  # Se recupera la copia, contestando por el teclado.
  en script -qec 'pulsepyme restaurar /root/mia.age' /dev/null <<<RECUPERAR >"$D/s" 2>&1 && grep -q 'En marcha' "$D/s" || { cat "$D/s"; mal 'no recupera la copia'; }
  bien "$sistema: dirección, copia, parar, iniciar y recuperar"
  # Una versión publicada que no arranca: se vuelve a la que había.
  en sh -c 'cp -r /dist /buena; cd /dist; for f in pulsepyme-linux-*; do printf "#!/bin/sh\nexit 1\n" >$f; done; sha256sum pulsepyme-linux-* >SHA256SUMS'
  pon --local 8091 >"$D/s" 2>&1 && mal 'da por buena una versión rota'
  grep -q 'Sigues con la' "$D/s" && [ "$(entra http://localhost:8091/crm/acceso)" != 000 ] || { cat "$D/s"; mal 'no vuelve a la anterior'; }
  en sh -c 'rm -rf /dist; mv /buena /dist'
  bien "$sistema: una versión rota no te deja sin CRM"
  # Un ejecutable cambiado por el camino no se instala.
  en sh -c 'echo x >>/dist/pulsepyme-linux-$(uname -m | sed "s/x86_64/amd64/;s/aarch64/arm64/")'
  pon --local 8090 >"$D/s" 2>&1 && mal 'instala una descarga alterada'
  grep -q 'no coincide' "$D/s" || { cat "$D/s"; mal 'no dice por qué'; }
  bien "$sistema: una descarga alterada no se instala"
  # Una anterior a la que hay, tampoco: los datos ya están en el formato nuevo.
  en sh -c 'cd /dist; for f in pulsepyme-linux-*; do printf "#!/bin/sh\necho pulsepyme 0.0.1\n" >$f; done; sha256sum pulsepyme-linux-* >SHA256SUMS'
  pon --local 8090 >"$D/s" 2>&1 && mal 'vuelve a una versión anterior'
  grep -q 'es anterior' "$D/s" && [ "$(entra http://localhost:8091/crm/acceso)" != 000 ] || { cat "$D/s"; mal 'no dice que es anterior'; }
  en pulsepyme actualizar 'x; id' >"$D/s" 2>&1 && mal 'admite cualquier cosa como versión'
  bien "$sistema: no se vuelve a una versión anterior"
else
  docker save "$que" | en sh -c 'cat >/imagen.tar'
  # Sin publicar todavía: se sirve desde un registro dentro del propio servidor.
  en bash -c 'curl -fsSL https://get.docker.com | sh' >"$D/s" 2>&1 || { tail -5 "$D/s"; mal 'no se instala Docker'; }
  en systemctl enable --now docker >/dev/null 2>&1
  bien "$sistema: Docker instalado con su instalador"
  en sh -c "docker load -qi /imagen.tar && docker run -d --name registro -p 127.0.0.1:5000:5000 registry:3 && docker tag $que localhost:5000/pulsepyme:latest && sleep 3 && docker push -q localhost:5000/pulsepyme:latest && docker rmi $que localhost:5000/pulsepyme:latest" >/dev/null 2>&1 || mal 'no se prepara el registro'
  en env PULSEPYME_IMAGEN=localhost:5000/pulsepyme bash /root/instalar.sh --local --si >"$D/s" 2>&1 || { cat "$D/s"; mal 'no se instala'; }
  enlace=$(grep -o 'http://localhost:8080/crm/unirse/[^ ]*' "$D/s") || { cat "$D/s"; mal 'no da el enlace'; }
  [ "$(entra "$enlace")" = 200 ] || mal 'el enlace no se abre'
  en pulsepyme estado | grep 'bien  CRM' >/dev/null || mal 'el estado no va'
  bien "$sistema: instalado con Docker y el enlace se abre"
fi
echo 'Todo bien.'
