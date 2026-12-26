# Operario «buzones»: IMAP, SMTP, POP3 y OAuth de Microsoft

Contrato entre el CRM (Rust, sin red) y el operario universal de correo (`buzones/conector.py`,
proceso aparte con red). Amplía el [protocolo de los operarios](../docs/interno/correo.md#el-protocolo-de-los-operarios): mismas reglas,
mismos errores y mismo mensaje normalizado `Incoming`. Aquí solo se describe lo que añade o precisa.

- Socket: `$RUNTIME_DIRECTORY/buzones.sock` (0660). El CRM lo busca en `$CRM_BUZONES_DIR/buzones.sock`.
- Una petición JSON por conexión con `"v":2`; el cliente cierra su mitad; una respuesta JSON y cierre.
- El operario guarda TODO lo secreto (contraseñas, tokens) cifrado en `$STATE_DIRECTORY`, con la clave
  en `$CREDENTIALS_DIRECTORY/buzones.key` (Fernet), nunca junto a los datos. Ninguna respuesta,
  registro o error contiene un secreto, ni siquiera recortado. Escribe siempre un archivo nuevo y le
  cambia el nombre, salvo el diario de envíos (`enviados.diario`), al que añade líneas con fsync: al
  leerlo se salta la que haya quedado a medias.
- `$CRM_ORIGIN` es el origen del CRM: de él sale la dirección de retorno de Microsoft.
- Sin registros de peticiones. Los errores internos se registran solo con el código y el nombre de
  la operación, nunca con el contenido.

## Destinos permitidos (SSRF)

Se aplica a CADA conexión (no solo al dar de alta la cuenta):

1. El servidor es un nombre DNS (no una IP literal), con punto, sin `localhost`, `.local`, `.internal`,
   `.lan`, `.home.arpa`, `.ts.net` ni nombres de una sola etiqueta.
2. Puertos: entrada IMAP 993 (tls) o 143 (starttls); POP3 995 o 110; SMTP 465 o 587. Ningún otro.
3. Se resuelve una vez, se exige que TODAS las direcciones sean públicas (IPv4 e IPv6: ni privadas,
   loopback, enlace local, CGNAT 100.64/10, documentación, multicast, reservadas, IPv4 mapeadas o
   embebidas en IPv6 no públicas, 6to4/NAT64/Teredo) y se conecta a esa misma IP ya comprobada
   (sin volver a resolver: evita DNS rebinding). SNI y verificación del certificado con el nombre.
4. TLS ≥ 1.2, certificados y nombre siempre verificados con las CA del sistema. No hay opción de
   desactivarlo. Con `starttls`, si el servidor no lo anuncia o falla, se corta: nunca se envía una
   credencial sin cifrar. Se descartan los datos recibidos antes de TLS (inyección STARTTLS).

Las pruebas inyectan el resolutor, el contexto TLS y el conector por código (parámetros del
constructor). NO existe variable de entorno ni opción de configuración que relaje lo anterior.

## Errores

Los de v2 (`auth scope limit network account gone large invalid unsupported partial config busy`) y:
`host` (destino no permitido), `dns` (el nombre no existe), `refused` (no acepta la conexión),
`timeout`, `tls` (certificado no válido o caducado, o nombre distinto), `starttls` (no ofrece
cifrado), `draft` (alta caducada o de otra sesión), `state` (autorización OAuth caducada o ajena),
`disabled` (el proveedor tiene desactivado el protocolo o SMTP AUTH), `sender` (remitente rechazado),
`storage` (no se puede escribir en el diario: el envío no ha empezado).
En `sync`/`body`/… los errores de conexión se devuelven como `network` con `"why"` = código fino;
en `test` se devuelven los finos.

## Cuenta

```json
{"address":"hola@example.org","brand":"hostinger","auth":"password|oauth",
 "in":{"proto":"imap|pop3","host":"imap.hostinger.com","port":993,"tls":"tls|starttls","user":"hola@example.org","method":"auto|plain|login"},
 "out":{"host":"smtp.hostinger.com","port":465,"tls":"tls","user":"…","method":"auto|plain|login"},
 "sent":"auto|append|server"}
```

`out` puede ser `null` (solo recibir). `sent`: qué hacer con la copia en Enviados: `server` (la guarda
el proveedor), `append` (la guarda el operario por IMAP), `auto` (tras enviar, busca el Message-ID en
Enviados y solo la añade si no aparece; recuerda lo aprendido por cuenta).

## Operaciones de alta (exigen `session`: huella opaca de la sesión del CRM)

| `op` | Petición | Respuesta |
|---|---|---|
| `detect` | `email` | `brand` («» si no se sabe), `by:"dominio"\|"mx"\|""`, `mx:[…]` (máx. 5) |
| `draft` | `session, account:<Cuenta>, password?, out_password?` (vacía = la misma), `draft?` (para sustituir), `edit?`: dirección ya conectada cuya conexión se va a cambiar | `draft` (id de 43 caracteres). Contraseña omitida al sustituir o editar = se conserva la guardada **solo si host, puerto, usuario y cifrado de ese sentido no cambian**; si cambian, `invalid` con `"field":"password"` |
| `draft_get` | `session, draft` | la Cuenta sin secretos, `has_password`, `checks` de la última prueba, `tested` (epoch), `folders` |
| `account_get` | `session, account` | la Cuenta conectada sin secretos y `has_password`, para editar su conexión |
| `draft_drop` | `session, draft` | `{}` |
| `test` | `session, draft` **o** `account` (una ya conectada) | `checks:[{"key":…,"state":"ok\|warn\|fail\|skip","why":"código","ms":n}]`, `ok` global en `passed`, `folders:[{path,name,role,count}]`, `caps`, `total` (mensajes en la entrada) |
| `test_send` | `session, draft\|account, to, from_name` | envía UN mensaje de prueba fijo; máximo 3 por alta/cuenta y hora. Solo a petición expresa |
| `commit` | `session, draft` | exige que la última prueba tenga la entrada autenticada y que nada haya cambiado desde entonces; guarda la cuenta (o sustituye su conexión) y borra el alta. `address, caps, folders` |
| `oauth_start` | `session, brand:"microsoft", email, edit?` | `url` de autorización (PKCE S256, `state` de un uso, 10 min) · `config` si no hay cliente registrado |
| `oauth_finish` | `session, state, code` | crea un alta con los tokens: `draft, address` · `account` si se eligió otra cuenta |
| `remove` | `account` | borra credenciales y estado de la cuenta (no toca el proveedor). Conserva el diario de envíos |

Claves de `checks`, en orden: `in_dns in_connect in_tls in_auth in_folders in_receive out_dns
out_connect out_tls out_auth`. Si una falla, las siguientes de su sentido son `skip`. `test` nunca
envía correo. Altas: caducan a la hora; máximo 20 vivas. `test`: máximo 10 por alta y 10 minutos
(`limit`), para que el CRM no sirva para probar contraseñas.

## La aplicación de Microsoft

Es de quien instala el CRM. Llega por el socket desde Ajustes → Integraciones y se guarda cifrada en
`microsoft.enc`. No se anota en ningún registro y solo se puede volver a leer el identificador.

| `op` | Petición | Respuesta |
|---|---|---|
| `client_get` | `brand:"microsoft"` | `ready`, `id`, `tenant`, `redirect` (la dirección de retorno que hay que registrar), `accounts` (cuántas entran con ella) |
| `client_set` | `brand:"microsoft", id, secret, tenant?` | `{}`. Secreto vacío = el que ya había, si `id` no cambia. `tenant` vacío = `common`. `invalid` con `"field":"id\|secret\|tenant"` |
| `client_drop` | `brand:"microsoft"` | `{}` |

Con otra aplicación, o sin ninguna, las cuentas que entraban con ella pasan a `reauth`. El conector de
Google tiene las mismas tres operaciones, sin `brand` ni `tenant` y con `modify` (si se puede pedir
`gmail.modify`), y guarda la suya en `client.enc`.

## Operaciones de correo

`accounts` añade por cuenta `proto, brand, auth, sent`. `folders {account}` → `folders:[{path,name,role,
count}]` (roles `inbox sent drafts archive spam trash` o «»; por SPECIAL-USE y, si no, por nombres
conocidos en español e inglés).

`sync {account, cursor, window, limit, bodies, folders:[rutas]|[], finish?, budget?}`:

- `folders` vacía = todas las que tengan sentido (no `\Noselect`; no «All Mail» virtuales). Las carpetas
  sin función conocida entregan `folder:"folder"` y `path` = su nombre legible.
- Primera lectura: de más reciente a más antiguo, entrada primero y luego enviados, resto. `total` =
  mensajes que entran en la ventana (contados con SEARCH) y `done` = entregados de ellos;
  `exact:true` si el total es fiable.
- `finish:true`: da por terminada la primera lectura (el usuario la cancela); desde ahí, incremental.
- Incremental con UIDVALIDITY, UIDNEXT, y HIGHESTMODSEQ/CONDSTORE/QRESYNC (VANISHED) si están; si no,
  comparando marcas y lista de UID (acotado a los 2.000 más recientes por carpeta y pasada, por turnos).
- UIDVALIDITY distinta: `reset:true` y `renumbered:[{"path":…,"prefix":"hash.uidvalidity."}]`; no se
  informa de ninguna eliminación. Un fallo a mitad entrega lo leído con el cursor en ese punto.
- `gone` solo con prueba positiva: VANISHED, o ausencia del UID en un `UID SEARCH` correcto de la
  carpeta con la misma UIDVALIDITY. Una carpeta que ahora aparece vacía o inexistente habiendo
  tenido mensajes no genera `gone` en esa pasada.
- `quota_retry` como en Gmail cuando el proveedor limita (`[LIMIT]`, `[OVERQUOTA]`, `[INUSE]`, `[THROTTLED]`, 421/450/454).

`pid`: IMAP `h.v.u` (h = 10 hex de SHA-256 de la ruta en bruto, v = UIDVALIDITY, u = UID). POP3 `u.` +
24 hex de SHA-256 del UIDL. ASCII, sin `|`. `path` = ruta legible (la entrada, `INBOX`).

`modify`: además de `move:"inbox|archive|trash|spam"` admite `move_path`. MOVE (o COPY + \Deleted +
UID EXPUNGE solo de esos UID; sin UIDPLUS no se mueve: `unsupported`). Nunca EXPUNGE general ni borrado.
Devuelve el `new_pid` con COPYUID. POP3: `unsupported`.

`send`: como v2, más `from` (alias; por defecto la dirección). Diario persistente por `key`: se anota
«empezado» con fsync antes de DATA. Rechazo en MAIL/RCPT/DATA con 4xx/5xx = `sent:"no"`; corte tras
terminar DATA = `unknown`. Un destinatario rechazado de varios: no se envía a ninguno (`sent:"no"`,
`"rejected":[…]`, y en `refused` lo que ha dicho el servidor de cada uno: `[{"a":dirección,"code":550,
"text":"5.1.1 User unknown"}]`). Bcc solo en el sobre. Mensaje MIME correcto con Message-ID = `mid`, Date, In-Reply-To
y References. Con `keep:false` no deja copia en Enviados: es para lo que no debe quedarse escrito en ningún
buzón, como el enlace de una invitación. `check {account, mid}`: busca en Enviados por cabecera.

POP3: `sync` por UIDL; sin UIDL, `unsupported` con `"why":"uidl"` (y la prueba lo dice en
`in_receive`). Nunca DELE: esa orden no existe en el código. Todo entra como `inbox`, `unread:true`; la
ausencia de un UIDL no genera `gone` (el correo local se conserva). Con `sent:"append"` no aplica.

`caps`: las de v2 más `folders`, `pop3` y `note`.

## Límites

Hilos: 4 peticiones a la vez, una de sincronización o cambio por cuenta (`busy`), una sola pesada
(adjuntos/originales/envíos) a la vez. Conexión 10 s, operación 20 s, `sync` 25 s de presupuesto,
`test` 45 s. Literal IMAP ≤ 30 MB; línea ≤ 1 MB; respuesta de `sync` ~2–4 MB. Hasta 100
cuentas. Conexiones: se abren y cierran por operación (sin IDLE).
