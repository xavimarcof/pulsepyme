# Configuración

Casi todo se cambia desde el navegador, en **Ajustes**. Aquí está solo lo que el programa tiene que saber antes de arrancar.

Con `instalar.sh` se escribe en `/opt/pulsepyme/ajustes.env` (o `~/.pulsepyme/ajustes.env`) y se aplica con `pulsepyme iniciar`. Sin Docker, en `/etc/pulsepyme.env`, y se aplica con `sudo pulsepyme reiniciar`. Con Compose, en `environment:`.

| Variable | Para qué | Si no se pone |
|---|---|---|
| `PULSEPYME_DIRECCION` | La dirección con la que se abre. Decide casi todo lo demás: con `http://localhost:…` es una prueba en tu ordenador; con un dominio o una IP, un servidor con https | `http://localhost:8080` |
| `PULSEPYME_HTTPS` | `automatico`: pide y renueva el certificado. `otro`: lo pone el servidor web que tienes delante | `automatico` |
| `PULSEPYME_ACCESO` | `tailscale`: solo se entra desde tu red privada | Cualquiera con su cuenta |
| `PULSEPYME_DATOS` | La carpeta con todo lo que hay que conservar | `/datos` en Docker, `/var/lib/pulsepyme` con systemd, `~/.local/share/pulsepyme` a mano |
| `PULSEPYME_COPIAS_HORA` | A qué hora se hace la copia de cada día | `03:15` |
| `PULSEPYME_COPIAS_DIAS` | Cuántos días se guardan. Las tres últimas no se borran nunca | `30` |
| `PULSEPYME_AVISO_VERSIONES` | `no` para que no mire si hay una versión nueva | Mira una vez al día |
| `TZ` | El huso horario, como `Europe/Madrid` | El del equipo; si está en UTC, `Europe/Madrid` |

## Para casos especiales

| Variable | Para qué |
|---|---|
| `PULSEPYME_ESCUCHA` | Dónde escucha sin cifrar, como `127.0.0.1:8080` o `[::]:80` |
| `PULSEPYME_ESCUCHA_HTTPS` | Dónde escucha cifrado. Por defecto, `[::]:443` |
| `PULSEPYME_EN_MARCHA` | La carpeta de los sockets. Conviene que esté en memoria |
| `PULSEPYME_ACME` | La dirección de otra autoridad de certificados, por ejemplo la de tu empresa |
| `PULSEPYME_ACME_CA` | El certificado raíz con el que se comprueba esa autoridad, si no es pública |
| `CRM_MAIL_CLAMD` | El socket de ClamAV, para analizar los adjuntos que llegan |

## Una IA en tu propio equipo

Con Ollama, LM Studio, llama.cpp o cualquier programa que hable como OpenAI, lo que preguntas no sale de tu red. Se conecta en **Ajustes → Integraciones**, como los demás; en vez de una clave, pide su dirección:

| Programa | Dirección |
|---|---|
| Ollama | `http://localhost:11434/v1` |
| LM Studio | `http://localhost:1234/v1` |
| llama.cpp | `http://localhost:9931/v1` |

- **Si PulsePyme está en Docker**, `localhost` es el propio contenedor. En su lugar va `host.docker.internal`, y es lo que te propone. Con `instalar.sh` y con `compose.yaml` ya funciona; con `docker run` en Linux, añade `--add-host host.docker.internal:host-gateway`.
- **El programa tiene que escuchar en algo más que `127.0.0.1`** si lo llama un contenedor en Linux u otro equipo. En Ollama se cambia con `OLLAMA_HOST`.
- **Ollama no pide contraseña.** Si lo abres a tu red, lo puede usar cualquiera que esté en ella.
- **Con `http://`, solo en este equipo o en tu red.** Uno que esté en internet necesita `https://`.
- **Los de reserva también cuentan.** Si tienes otro proveedor conectado y el tuyo falla, contesta el otro. Para que nada salga, deja solo el tuyo.

## Qué sale a internet

Nada de lo que hay en tu CRM sale sin que tú conectes algo. Por su cuenta, el programa solo hace dos cosas: pide el certificado del https y mira una vez al día cuál es la última versión publicada en GitHub. No manda estadísticas ni nada que identifique tu instalación.

Al conectar un buzón habla con tu proveedor de correo; al conectar una IA, con esa IA; con los avisos del móvil activados, con el servicio de avisos de tu navegador, y lo que va dentro va cifrado de tu CRM a tu móvil.

## La orden `pulsepyme`

La que deja `instalar.sh` en el equipo, con Docker o sin él, sirve para todo lo que no se hace desde el navegador. Sin Docker lleva `sudo` delante. `pulsepyme ayuda` las enseña todas.

| Orden | Qué hace | Si lo montaste a mano con Compose |
|---|---|---|
| `estado` | Cómo va cada pieza y cuándo fue la última copia | `docker compose exec pulsepyme pulsepyme estado` |
| `enlace` | Un enlace para estrenarlo, o para volver a entrar si has perdido el acceso | `… pulsepyme enlace` |
| `copia`, `copias`, `clave` | Hacer una copia, ver las que hay y ver la clave que las abre | `… pulsepyme copia` |
| `restaurar` | Dejarlo todo como estaba en una copia | `docker compose stop` y `docker compose run --rm pulsepyme restaurar …` |
| `actualizar` | Copia, descarga y pone la última versión. Si no arranca, vuelve a la que tenías | `docker compose exec pulsepyme pulsepyme copia` y luego `docker compose pull && docker compose up -d`. Así no hay vuelta atrás automática |
| `direccion` | Cambiar la dirección con la que se abre | Cambia `PULSEPYME_DIRECCION` y `docker compose up -d` |
| `salud` | Contesta bien o mal, para vigilarlo desde fuera | `… pulsepyme salud` |
| `parar`, `iniciar`, `reiniciar`, `registro`, `desinstalar` | Lo que dicen | `docker compose stop`, `start`, `restart`, `logs`, `down` |
