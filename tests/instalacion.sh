#!/usr/bin/env bash
# La instalación entera como la hace cualquiera: instalar.sh, abrir el enlace, copiar, recuperar, cambiar de
# puerto, actualizar y quitarlo. Con un registro de Docker propio, para no descargar la imagen publicada.
#   tests/instalacion.sh IMAGEN
# Usa el contenedor y el volumen «pulsepyme»: no se ejecuta donde ya haya una instalación.
set -euo pipefail
imagen=${1:-pulsepyme:prueba} puerto=${PUERTO:-12541} otro=$((${PUERTO:-12541} + 1)) registro=$((${PUERTO:-12541} + 2))
cd "$(dirname "$0")/.."
! docker container inspect pulsepyme >/dev/null 2>&1 && ! docker volume inspect pulsepyme >/dev/null 2>&1 ||
  { echo 'Aquí ya hay una instalación de PulsePyme.' >&2; exit 1; }
D=$(mktemp -d)
fin(){
  docker rm -fv pulsepyme pulsepyme-registro >/dev/null 2>&1 || true
  docker volume rm pulsepyme >/dev/null 2>&1 || true
  docker network rm pulsepyme_default >/dev/null 2>&1 || true
  docker rmi "localhost:$registro/pulsepyme:latest" >/dev/null 2>&1 || true
  rm -rf "$D"
}
trap fin EXIT
mal(){ echo "MAL: $*" >&2; docker logs pulsepyme 2>&1 | tail -30 >&2 || true; exit 1; }
bien(){ echo "bien  $*"; }
pagina(){ curl -s -o /dev/null -m 10 -w '%{http_code}' "$1" || true; }
# Contesta a lo que pregunta la orden, como si se escribiera en el teclado.
teclea(){ local que=$1; shift; printf '%b' "$que" | script -qec "$(printf '%q ' "$@")" /dev/null; }

docker run -d --name pulsepyme-registro -p "127.0.0.1:$registro:5000" registry:3 >/dev/null
nombre=localhost:$registro/pulsepyme m=$D/pulsepyme
# Los sitios se le dicen solo a instalar.sh: la orden tiene que acordarse sin ayuda, como en un equipo de verdad.
instala(){ PULSEPYME_IMAGEN=$nombre PULSEPYME_CASA=$D/casa PULSEPYME_ORDEN=$m bash instalar.sh "$@"; }
docker tag "$imagen" "$nombre:latest"
for i in 1 2 3 4 5 6 7 8 9 10; do docker push -q "$nombre:latest" >/dev/null 2>&1 && break; sleep 1; done

inicio=$(date +%s)
instala --local "$puerto" --si >"$D/salida" || { cat "$D/salida"; mal 'no se instala'; }
bien "instalado en $(($(date +%s) - inicio)) s"
enlace=$(grep -o "http://localhost:$puerto/crm/unirse/[^ ]*" "$D/salida") || { cat "$D/salida"; mal 'no da el enlace'; }
[ "$(pagina "$enlace")" = 200 ] || mal 'el enlace no se abre'
bien 'el enlace se abre'
instala --local "$puerto" --si >"$D/salida2" 2>&1 && mal 'deja instalar encima' || bien 'no se instala encima de lo que hay'
[ "$(stat -c %a "$D/casa/ajustes.env")" = 600 ] || bash -c "ls -l $D/casa"
"$m" estado | grep 'bien  CRM' >/dev/null || mal 'el estado no va'
bien 'estado'
python3 tests/estrenar.py "$enlace" >"$D/cuenta" || mal 'no se puede estrenar'
bien 'estrenado: cuenta creada y dentro'
"$m" copia "$D/copia.age" >/dev/null; [ -s "$D/copia.age" ] || mal 'la copia está vacía'
head -c 21 "$D/copia.age" | grep 'age-encryption.org/v1' >/dev/null || mal 'la copia no es age'
clave=$("$m" clave | tr -d '\r' | grep -oE '([0-9A-Z]{5}-){5}[0-9A-Z]{5}') || mal 'no enseña la clave'
[ "$("$m" copias | wc -l)" = 1 ] || mal 'no aparece en la lista'
bien 'copia, lista y clave'
"$m" direccion "http://localhost:$otro" >/dev/null
[ "$(pagina "http://localhost:$otro/crm/acceso")" = 200 ] && [ "$(pagina "http://localhost:$puerto/crm/acceso")" = 000 ] || mal 'no cambia de dirección'
bien 'cambio de dirección'
"$m" direccion http://crm.example.com >/dev/null 2>&1 && mal 'admite http fuera de este equipo' || bien 'no admite una dirección sin cifrar'
"$m" actualizar >"$D/act"; grep -q 'Ya tenías la última' "$D/act" || { cat "$D/act"; mal 'no actualiza'; }
rellena(){ ! grep -q '^\(CASA\|IMAGEN\)=.*__' "$m" && [ "$(stat -c %a "$m")" = 755 ]; }
rellena || mal 'la orden nueva no sabe dónde está'
bien 'actualizar'
# Desde la beta 1 o la 2, que dejan la orden nueva sin rellenar.
sed -i 's/orden | rellena >/orden | cat >/' "$m"
"$m" actualizar >"$D/act" 2>&1 || { cat "$D/act"; mal 'no se actualiza desde la beta 1'; }
rellena && "$m" estado | grep 'bien  CRM' >/dev/null || mal 'la orden no se rellena sola'
bien 'actualizar desde la beta 1'
# Una versión que no arranca: se vuelve sola a la de antes.
docker build -q -t "$nombre:latest" - >/dev/null <<F
FROM $imagen
ENTRYPOINT ["sh", "-c", "[ \"\$0\" = orden ] && exec pulsepyme orden; exit 1"]
F
docker push -q "$nombre:latest" >/dev/null
"$m" actualizar >"$D/act" 2>&1 && mal 'da por buena una versión que no arranca'
grep -q 'todo está como antes' "$D/act" && "$m" estado | grep 'bien  CRM' >/dev/null || { cat "$D/act"; mal 'no vuelve a la de antes'; }
python3 tests/estrenar.py --entrar "http://localhost:$otro" <"$D/cuenta" || mal 'no se entra después de volver'
docker tag "$imagen" "$nombre:latest"; docker push -q "$nombre:latest" >/dev/null
bien 'una versión que no arranca no te deja sin CRM'
# En otro servidor: sin nada, solo con la copia y su clave.
docker compose --project-directory "$D/casa" -f "$D/casa/compose.yaml" down -v >/dev/null 2>&1
rm -rf "$D/casa" "$D/pulsepyme"
instala --local "$otro" --si >/dev/null
"$m" estado | grep 'Nadie lo ha estrenado' >/dev/null || mal 'el segundo servidor no está vacío'
teclea "RECUPERAR\n$clave\n" "$m" restaurar "$D/copia.age" >"$D/rec" || { cat "$D/rec"; mal 'no se recupera'; }
! "$m" estado | grep 'Nadie lo ha estrenado' >/dev/null || mal 'no ha vuelto lo que había'
python3 tests/estrenar.py --entrar "http://localhost:$otro" <"$D/cuenta" || mal 'no se entra con la cuenta de antes'
bien 'recuperado en otro servidor, y se entra con la misma cuenta'
teclea '2\nBORRAR\n' "$m" desinstalar >/dev/null
! docker volume inspect pulsepyme >/dev/null 2>&1 && [ ! -e "$m" ] && [ ! -e "$D/casa" ] || mal 'no se quita del todo'
bien 'desinstalado, sin dejar nada'
echo 'Todo bien.'
