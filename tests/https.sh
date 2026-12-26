#!/usr/bin/env bash
# El https que se pone solo, de principio a fin, contra Pebble: la misma autoridad de certificados que usa
# Let's Encrypt para sus pruebas. Todo en una red de Docker aparte; no sale nada a internet.
#   tests/https.sh IMAGEN
set -euo pipefail
imagen=${1:-mostrador:prueba}
R=mostrador-https-$$ D=$(mktemp -d)
fin(){
  docker rm -fv "$R-crm" "$R-pebble" "$R-dns" >/dev/null 2>&1 || true
  docker network rm "$R" >/dev/null 2>&1 || true
  rm -rf "$D"
}
trap fin EXIT
mal(){ echo "MAL: $*" >&2; docker logs "$R-crm" 2>&1 | tail -20 >&2; docker logs "$R-pebble" 2>&1 | tail -20 >&2; exit 1; }
bien(){ echo "bien  $*"; }

docker network create --subnet 10.213.77.0/24 "$R" >/dev/null
# La raíz de Pebble cambia en cada arranque; la que protege su propia dirección, no.
docker create --name "$R-saca" ghcr.io/letsencrypt/pebble:latest >/dev/null
docker cp -q "$R-saca:/test/certs/pebble.minica.pem" "$D/ca.pem"
docker rm "$R-saca" >/dev/null
cat >"$D/pebble.json" <<'F'
{"pebble":{"listenAddress":"0.0.0.0:14000","managementListenAddress":"0.0.0.0:15000",
 "certificate":"test/certs/localhost/cert.pem","privateKey":"test/certs/localhost/key.pem",
 "httpPort":8080,"tlsPort":8443,"ocspResponderURL":"","externalAccountBindingRequired":false,
 "retryAfter":{"authz":1,"order":1},
 "profiles":{"default":{"description":"90 días","validityPeriod":7776000},
             "shortlived":{"description":"6 días","validityPeriod":518400}}}}
F
chmod -R a+rX "$D"
docker run -d --name "$R-dns" --network "$R" --ip 10.213.77.3 ghcr.io/letsencrypt/pebble-challtestsrv:latest \
  -defaultIPv6 "" -defaultIPv4 10.213.77.10 >/dev/null
docker run -d --name "$R-pebble" --network "$R" --ip 10.213.77.2 --network-alias pebble -e PEBBLE_VA_NOSLEEP=1 \
  -v "$D/pebble.json:/pebble.json:ro" ghcr.io/letsencrypt/pebble:latest \
  -config /pebble.json -dnsserver 10.213.77.3:8053 -strict >/dev/null

arranca(){ # arranca DIRECCION
  docker rm -fv "$R-crm" >/dev/null 2>&1 || true
  docker run -d --name "$R-crm" --network "$R" --ip 10.213.77.10 --add-host crm.prueba.example:10.213.77.10 \
    --read-only --tmpfs /tmp --tmpfs /run/mostrador:uid=10001,gid=10001,mode=700 --cap-drop ALL \
    --security-opt no-new-privileges:true \
    -v "$D/ca.pem:/etc/ssl/pebble.pem:ro" -e MOSTRADOR_ACME=https://pebble:14000/dir \
    -e MOSTRADOR_ACME_CA=/etc/ssl/pebble.pem -e MOSTRADOR_DIRECCION="$1" -e MOSTRADOR_AVISO_VERSIONES=no \
    "$imagen" >/dev/null
}
pide(){ curl -sS -m 10 --cacert "$D/raiz.pem" --connect-to "::10.213.77.10:$1" "${@:2}"; }
# Todavía no hay ninguna cuenta: lo que se abre es la página que dice cómo sacar el enlace.
abre(){ pide 8443 "$1/crm/acceso" | grep 'mostrador enlace' >/dev/null; }
prueba(){ # prueba NOMBRE DIRECCION DIAS
  local i dias
  arranca "$2"
  for i in $(seq 1 60); do
    docker logs "$R-crm" 2>&1 | grep '^Certificado de .* listo' >/dev/null && break
    [ "$i" != 60 ] || mal "$1: no ha llegado el certificado"
    sleep 1
  done
  # La cadena completa: raíz de Pebble, intermedio y el nuestro.
  docker run --rm --network "$R" -v "$D/ca.pem:/ca.pem:ro" alpine:3.23 \
    wget -qO- --ca-certificate=/ca.pem https://pebble:15000/roots/0 >"$D/raiz.pem" 2>/dev/null ||
    curl -sSk https://10.213.77.2:15000/roots/0 >"$D/raiz.pem"
  for i in $(seq 1 60); do
    [ "$(docker exec "$R-crm" mostrador salud 2>&1)" ] || break
    sleep 1
  done
  abre "$2" || mal "$1: no se abre por https"
  bien "$1: se abre por https con el certificado comprobado"
  [ "$(pide 8080 -o /dev/null -w '%{http_code} %{redirect_url}' "http://${2#https://}/crm?a=1")" = "308 $2/crm?a=1" ] ||
    mal "$1: el puerto 80 no lleva al https"
  bien "$1: el puerto 80 lleva al https"
  dias=$(docker exec "$R-crm" cat /datos/https/certificado.pem | openssl x509 -noout -enddate | cut -d= -f2)
  dias=$((($(date -d "$dias" +%s) - $(date +%s)) / 86400 + 1))
  # Sin pedir modalidad, Pebble elige una al azar.
  [ "$dias" = "$3" ] || [ "$3" = 90 ] || mal "$1: dura $dias días y tenía que durar $3"
  bien "$1: dura $dias días"
  sleep 6
  { docker exec "$R-crm" mostrador estado || true; } 2>/dev/null | grep 'bien  Certificado HTTPS' >/dev/null || mal "$1: el estado no lo cuenta"
  # Al volver a arrancar se usa el que ya hay.
  docker restart "$R-crm" >/dev/null
  for i in $(seq 1 30); do
    abre "$2" 2>/dev/null && break
    sleep 1
  done
  [ "$(docker logs "$R-crm" 2>&1 | grep -c '^Certificado de .* listo')" = 1 ] || mal "$1: ha pedido otro al reiniciar"
  bien "$1: al reiniciar no pide otro"
}
prueba dominio https://crm.prueba.example 90
prueba ip https://10.213.77.10 6

# Un dominio que lleva a otro sitio: se dice qué hay que arreglar, en la página y en el estado.
docker rm -fv "$R-crm" >/dev/null
docker run -d --name "$R-crm" --network "$R" --ip 10.213.77.11 --add-host crm.prueba.example:10.213.77.11 \
  -v "$D/ca.pem:/etc/ssl/pebble.pem:ro" -e MOSTRADOR_ACME=https://pebble:14000/dir \
  -e MOSTRADOR_ACME_CA=/etc/ssl/pebble.pem -e MOSTRADOR_DIRECCION=crm.prueba.example "$imagen" >/dev/null
for i in $(seq 1 60); do
  pagina=$(curl -sS -m 5 -H 'Host: crm.prueba.example' http://10.213.77.11:8080/crm 2>/dev/null || true)
  case $pagina in *"registro A"*|*"puerto 80"*) break;; esac
  [ "$i" != 60 ] || { echo "$pagina"; mal 'no explica por qué no hay certificado'; }
  sleep 1
done
bien 'sin certificado, la página dice qué hay que arreglar'
echo 'Todo bien.'
