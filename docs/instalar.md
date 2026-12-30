# Instalar PulsePyme

Hay tres maneras. Elige por lo que quieres hacer, no por lo que sabes: las tres acaban en un enlace que se abre en el navegador, y desde ahí todo se hace con el ratón.

| Quiero… | Cómo | Qué hace falta |
|---|---|---|
| **Probarlo** | En mi ordenador | Docker Desktop, o Linux |
| **Usarlo en mi empresa** | En un servidor propio | Un servidor con Linux e IP pública. El más pequeño de cualquier proveedor sobra: 1 procesador y 1 GB de memoria |
| **Meterlo en lo que ya tengo** | Detrás de mi servidor web, con Compose o sin Docker | Saber lo que haces |

## Probarlo en tu ordenador

**En Mac o en Linux**, abre una terminal y pega esto:

```bash
curl -fsSL https://raw.githubusercontent.com/xavimarcof/pulsepyme/main/instalar.sh | bash
```

Te pregunta para qué lo quieres. Elige **1**. En Mac tienes que tener abierto [Docker Desktop](https://www.docker.com/products/docker-desktop); en Linux, si no tienes Docker, te ofrece instalarlo.

Al terminar te da un enlace. Ábrelo y sigue los pasos: tu nombre, tu contraseña y qué quieres ver en pantalla. Puedes empezar con una empresa de ejemplo, para trastear sin miedo, y borrarla después.

Solo se puede abrir desde tu ordenador. Nadie de tu red ni de internet llega.

### Windows

1. Instala [Docker Desktop](https://www.docker.com/products/docker-desktop) y ábrelo.
2. Abre **PowerShell** y pega:

```powershell
docker run -d --name pulsepyme --restart unless-stopped -p 127.0.0.1:8080:8080 -v pulsepyme:/datos --read-only --tmpfs /tmp --tmpfs /run/pulsepyme:uid=10001,gid=10001,mode=700 --cap-drop ALL --security-opt no-new-privileges ghcr.io/xavimarcof/pulsepyme
docker exec pulsepyme pulsepyme enlace
```

La segunda línea te da el enlace. Si dice que no está en marcha, espera unos segundos y repítela.

Si usas WSL, dentro de Linux funciona también la orden de una línea de arriba.

## Usarlo de verdad, en un servidor

Entra en tu servidor y pega la misma línea:

```bash
curl -fsSL https://raw.githubusercontent.com/xavimarcof/pulsepyme/main/instalar.sh | bash
```

Elige **2**. Te pide la dirección con la que se abrirá:

- **Si tienes un dominio**, por ejemplo `tuempresa.com`: entra en el panel donde lo compraste, crea un registro **A** llamado `crm` con la IP del servidor, y escribe `crm.tuempresa.com`.
- **Si no tienes ninguno**, pulsa Intro. Se abrirá con la IP del servidor, también con https. Cuando tengas dominio, se cambia con `pulsepyme direccion crm.tuempresa.com`.

El https lo pone y lo renueva solo, con [Let's Encrypt](https://letsencrypt.org/es/). Necesita que los puertos **80 y 443** estén abiertos: muchos proveedores tienen un cortafuegos en su panel web, aparte del servidor.

Lo primero que tienes que hacer después de entrar: **apunta la clave de las copias** (Ajustes → Copias de seguridad) en un sitio que no sea ese servidor.

### Si algo no va

| Qué ves | Qué es |
|---|---|
| El navegador no llega | Los puertos 80 y 443 están cerrados en el panel de tu proveedor, o el dominio apunta a otro sitio |
| «Preparando tu CRM» y no avanza | No consigue el certificado. La propia página dice por qué, y también `pulsepyme estado` |
| «El puerto 80 ya lo usa otro programa» | Ya hay un servidor web. Sigue leyendo |
| «El CRM no puede leer ni guardar» o «No queda sitio» | El disco está lleno. Haz sitio y vuelve solo. Mira también `pulsepyme estado` |
| No arranca y dice que los datos están dañados | [Restaura una copia](copias.md#recuperar-una) |
| Se te ha pasado el enlace | `pulsepyme enlace` te da otro |

## Detrás de un servidor web que ya tienes

Elige **3** o usa `--detras`. PulsePyme escucha en `127.0.0.1:8080` y el https lo pones tú:

```bash
curl -fsSL https://raw.githubusercontent.com/xavimarcof/pulsepyme/main/instalar.sh | bash -s -- --detras https://crm.tuempresa.com
```

**nginx**

```nginx
server {
    server_name crm.tuempresa.com;
    listen 443 ssl;
    http2 on;
    # ssl_certificate y ssl_certificate_key, los tuyos
    client_max_body_size 64m;
    location / {
        proxy_pass http://127.0.0.1:8080;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        # Las preguntas a la IA pueden tardar.
        proxy_read_timeout 300s;
        proxy_request_buffering off;
    }
}
```

**Caddy**

```caddy
crm.tuempresa.com {
    reverse_proxy 127.0.0.1:8080
}
```

`X-Forwarded-For` hace falta para que el freno contra quien prueba contraseñas distinga a unos de otros. Solo se mira la última dirección de la lista, que es la que pone tu servidor.

## Con Docker Compose

Descarga [`compose.yaml`](../compose.yaml), cambia la dirección y los puertos como explica dentro y:

```bash
docker compose up -d
docker compose exec pulsepyme pulsepyme enlace
```

## Sin Docker

En Linux con systemd, en un PC o en ARM:

```bash
curl -fsSL https://raw.githubusercontent.com/xavimarcof/pulsepyme/main/instalar.sh | bash -s -- --sin-docker
```

Instala un solo ejecutable en `/usr/local/lib/pulsepyme`, un servicio llamado `pulsepyme`, los ajustes en `/etc/pulsepyme.env` y los datos en `/var/lib/pulsepyme`. Comprueba que lo descargado es lo publicado antes de instalarlo. Deja también la orden `pulsepyme`, con lo mismo que la de Docker: `sudo pulsepyme estado`, `sudo pulsepyme actualizar`…

A mano es lo mismo: descarga el ejecutable de [la última versión](https://github.com/xavimarcof/pulsepyme/releases/latest) y ejecútalo. Sin configurar nada, se abre en `http://localhost:8080` y guarda los datos en `~/.local/share/pulsepyme`. Para conectar buzones necesita Python 3 con el módulo `cryptography`; lo demás va dentro.

## En una red de Tailscale

Si prefieres que no se llegue desde internet, con `PULSEPYME_ACCESO=tailscale` y la dirección de tu red (`https://equipo.tu-red.ts.net`) quien llama es quien dice Tailscale, y además pide contraseña y código. Publícalo con `tailscale serve --bg 8080`. **El puerto, solo en este equipo**: el instalador ya lo hace; si escribes tú el `compose.yaml`, que ponga `127.0.0.1:8080:8080`. Si no, cualquiera de tu red podría decir que es otra persona. **No pongas delante otro servidor web**: se creería la identidad que le mandara cualquiera.

## Actualizar

```bash
pulsepyme actualizar
```

Hace una copia, descarga la última versión y la pone. Si no llega a arrancar, vuelve sola a la que tenías. Ajustes avisa cuando hay una.

Para pasar a una concreta, `pulsepyme actualizar 0.1.0`. No se puede ir a una anterior a la que tienes. Si instalaste con `--version`, `pulsepyme actualizar` te lleva también a la última; en las betas 1 a 4 se quedaba en esa: pon antes `VERSION=latest` en `ajustes.env`.

Con Compose a mano no hay copia ni vuelta atrás automáticas. Hazla tú antes: `docker compose exec pulsepyme pulsepyme copia`, y luego `docker compose pull && docker compose up -d`.

Los datos se convierten solos al formato nuevo. Una vez que la nueva ha arrancado, volver a la anterior no está garantizado: para eso está la copia que se hace justo antes.

## Desde otro sitio

El instalador descarga de GitHub. Para usar una copia en tu red o una versión tuya, ponle delante una de estas variables:

- `PULSEPYME_IMAGEN`: otra imagen de Docker, sin la versión. Se recuerda para las actualizaciones.
- `PULSEPYME_DESCARGA`: la dirección de una carpeta con los ejecutables y su `SHA256SUMS`, sin Docker. No se recuerda: hay que decirla también al actualizar.
- `PULSEPYME_PROYECTO`: otro repositorio con sus versiones publicadas.

Lo que venga de ahí se ejecuta con permisos de administración, y las huellas salen del mismo sitio que el programa: no te protegen de quien lo controle. Usa solo sitios tuyos. El instalador dice de dónde descarga cuando no es el de siempre.

## Cambiar de servidor

En el viejo: `pulsepyme copia mudanza.age` y `pulsepyme clave`. En el nuevo, instala y luego `pulsepyme restaurar mudanza.age`. Te pide la clave. Si cambia la dirección, `pulsepyme direccion`.

## Quitarlo

`pulsepyme desinstalar`. Te pregunta si quieres conservar los datos.
