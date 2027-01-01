# Correo, por dentro

Para quien vaya a cambiar el correo o escribir un operario nuevo. Cómo se conecta está en [conectar el correo](../correo.md); cómo se usa, en [el manual](../../manual/08-correo.md).

El CRM no tiene red. Pide cada cosa a un **operario**, que es quien habla con el proveedor y quien guarda las contraseñas, y conserva lo que le contesta en su propia base (`mail.redb`). El operario no guarda ningún mensaje.

| Si quieres cambiar… | Está en `src/mail/` |
|---|---|
| La bandeja y la lectura | `pages`, `store/list.rs`, `open.rs` |
| Lo que se guarda | `store/model.rs`, `store.rs`, `store/ingest.rs` |
| Cuándo y cómo se descarga | `sync.rs`, `sync/pass.rs` |
| Escribir, programar y enviar | `compose`: `draft`, `check` (qué falta), `deliver` (sale), `outbox` (se para o se reintenta) |
| El presupuesto que lleva un correo | `compose/carried.rs` |
| Marcar, mover, deshacer | `act.rs` |
| Correos devueltos | `bounce` |
| La ficha de quien escribe | `link`, `intake.rs` |
| Conectar y retirar un buzón | `connect`, `retire`, `setup` |
| Reglas y categorías | `rules` |
| La IA | `rules/ai.rs` (a petición), `review.rs` (lo que llega) |
| Limpiar el HTML ajeno | `clean.rs`, `mime.rs`, `files/inspect.rs` |
| Hablar con los operarios | `provider.rs` |

## El protocolo de los operarios

Hay dos, y hablan igual:

| Para | Socket | Programa |
|---|---|---|
| Gmail con el botón de Google | `$CRM_GOOGLE_DIR/google.sock` | `google/connector.py` |
| Todo lo demás, y Gmail con contraseña de aplicación | `$CRM_BUZONES_DIR/buzones.sock` | `buzones/conector.py` |

Lo que añade el de buzones (alta, prueba de conexión, acceso de Microsoft, destinos permitidos) está en [buzones/PROTOCOLO.md](../../buzones/PROTOCOLO.md).

**Una petición JSON por conexión.** El CRM escribe, cierra su mitad, y el operario contesta un único JSON y cierra. Toda petición lleva `"v":2`. La respuesta es `{"ok":true,…}` o `{"ok":false,"error":"<código>",…}`:

| Código | Qué significa |
|---|---|
| `auth` | Credencial rechazada o retirada. La cuenta pasa a «Volver a conectar» |
| `scope` | Falta un permiso |
| `limit` | El proveedor pide calma. Puede traer `"retry":<segundos>` |
| `network` | El proveedor no responde. **Nunca significa que los mensajes ya no estén** |
| `account` | Cuenta desconocida |
| `gone` | Ese mensaje ya no existe allí |
| `large`, `invalid`, `unsupported`, `partial` | Pesa demasiado, no vale, no se puede, a medias |
| `config` | Falta registrar la aplicación |
| `storage` | El operario no puede escribir |
| `busy` | Está con otra cosa. Se vuelve a pedir |

### El mensaje

```json
{"pid":"id en el proveedor","thread":"su hilo, o vacío","folder":"inbox|sent|drafts|archive|spam|trash|folder",
 "path":"carpeta real (IMAP) o etiquetas (Gmail)","unread":true,"starred":false,"answered":false,
 "date":1766300000,"from":{"n":"Nombre","a":"ana@example.org"},"to":[{"n":"","a":""}],"cc":[],"bcc":[],
 "subject":"","mid":"Message-ID sin <>","irt":"In-Reply-To sin <>","refs":["References sin <>"],
 "text":"texto","html":"HTML original","atts":[{"pid":"id","name":"a.pdf","mime":"application/pdf","size":1234,"cid":"","inline":false}],
 "size":12345,"cut":false,"reply_to":"","bulk":false,"meta":false,"snippet":""}
```

- `bulk`: correo masivo o automático, según sus cabeceras (`List-Unsubscribe`, `Precedence`, `Auto-Submitted`). `List-Post` no cuenta: la dirección de una empresa puede ser un grupo.
- `meta`: solo vienen el estado y, quizá, las cabeceras. El CRM no toca el contenido que ya tiene.
- `cut`: el cuerpo está recortado o no viene. Se pide con `body` cuando alguien lo abre.
- `folder` a secas: una carpeta que no es ninguna de las conocidas. Su nombre va en `path`.

### Las operaciones

| `op` | Petición | Respuesta |
|---|---|---|
| `accounts` | — | `accounts:[{address,state:"ok"\|"reauth",scopes,caps}]` |
| `sync` | `account, cursor, window` (días; 0 = todo), `limit` (hasta 100), `bodies, finish?` | `messages, gone:[pid], cursor, more, reset, total` |
| `body` | `account, pid, path` | `message` entero: hasta 1 MB de texto y 2 MB de HTML |
| `attachment` | `account, pid, path, att, max` | `data` (base64), `size` |
| `raw` | `account, pid, path, max` | `data` (base64 del original) |
| `send` | `account, key, from_name, to, cc, bcc, subject, text, html, mid, atts, reply, forward, keep?` | `id, thread, confirmed`; con error, `sent:"no"\|"unknown"` |
| `modify` | `account, items:[{pid,path}], unread?, starred?, move?` o `move_path?` | `done, moved:[{pid,new_pid,path}]` |
| `check` | `account, mid` | `found, id` |
| `client_get`, `client_set`, `client_drop` | La aplicación registrada en Google o en Microsoft | |

Tres reglas que un operario no puede saltarse:

- **`sync` no inventa borrados.** Con el cursor vacío empieza la primera lectura, de lo más reciente a lo más antiguo; mientras `more` sea verdad se le vuelve a llamar con el cursor que dio. Después solo da lo nuevo. En `gone` va únicamente lo que el proveedor ha dicho expresamente que ya no está. Si el cursor ha caducado, `reset:true`, y el CRM no borra nada.
- **`send` es de una sola vez por `key`.** El operario apunta la clave en un diario antes de empezar. Una repetida no envía otra vez: devuelve lo que pasó o, si no se sabe, `unconfirmed`.
- **`sent:"no"` solo si consta que lo han rechazado.** Cualquier otra cosa es `unknown`: el envío queda «Por comprobar» y nadie lo repite por su cuenta. Si han rechazado a un destinatario concreto, `refused:[{"a","code","text"}]`.

`caps` dice qué puede cada cuenta (`flags`, `moves`, `archive`, `trash`, `spam`, `raw`, `attachments`…). Lo que no pueda se queda en el CRM, y la pantalla lo dice.

### El calendario

Solo el operario de Google. Va por persona y no por buzón: cada una puede conectar otra cuenta. `user` es su número en el CRM.

| `op` | Petición | Respuesta |
|---|---|---|
| `cal_links` | — | `links:[{user,google,state}]` |
| `cal_start` | `user, session` | La dirección de Google. Al volver, `finish` contesta `calendar:true` |
| `cal_pull` | `user, cursor, title, zone` | `events, cursor, whole` (es la lista entera, no solo lo nuevo) |
| `cal_push` | `user, items` (hasta 50). La descripción solo se escribe al crearla; con `renote` se renuevan nuestras líneas y se respeta lo demás | `done:[{ok,etag}\|{ok:false,error}]`, en el mismo orden; lo que no cabe en el tiempo se queda fuera |
| `cal_off` | `user, force?` | `cleared`: si se ha podido borrar de Google |

El permiso es `calendar.app.created`: el operario crea un calendario y no ve ningún otro. Si la persona lo borra, `cal_pull` da `lost` una vez y el siguiente lo hace de nuevo.

## Conectar y retirar

- **La contraseña pasa por el CRM una sola vez**, camino del operario, que la guarda cifrada. Lo que se está dando de alta caduca a la hora y solo lo ve la sesión que lo empezó.
- **Al cambiar la conexión**, la contraseña guardada solo se aprovecha si no cambian el servidor, el puerto, el usuario ni el cifrado. Si no, bastaría con cambiar el servidor para llevársela.
- **La aplicación de Google o de Microsoft** es de quien instala. Una vez guardada, el CRM solo puede leer su identificador, nunca el secreto. Si se cambia, sus cuentas pasan a «Volver a conectar».
- **Al retirar un buzón** (`retire.rs`) se elige entre conservar su correo o eliminarlo del CRM. Del proveedor no se borra nada. Si se corta, sigue al arrancar.
- **Al volver a conectarlo**, cada mensaje conservado recupera su sitio, sin duplicarse.

Lo que puede hacer cada tipo de buzón está en [conectar el correo](../correo.md#qué-puede-hacer-cada-tipo-de-buzón).

## Descargar

- **La automática nace siempre de una decisión de alguien** en esa cuenta (`allowed`, en `sync.rs`): cada 5, 15, 30 o 60 minutos. La salida y los cambios pendientes no dependen de eso.
- Dos cuentas a la vez, y una sola lectura por cuenta. Una que nadie puede leer no se sincroniza.
- **Una avería no borra nada.** Se reintenta cada vez más tarde, de 1 minuto a 1 hora.
- Un mensaje movido desde otro programa conserva su ficha, sus etiquetas y sus notas. Se reconoce si «desaparece» y «aparece» llegan en la misma lectura.
- De varios cambios sobre el mismo mensaje (leído, no leído, leído) solo se manda el último. Si uno falla ocho veces, se abandona.

## Enviar

Todo pasa por la **bandeja de salida**: borrador → programado → enviando → enviado, no enviado o por comprobar. `Store::move_out` cambia el estado dentro de una escritura que comprueba el anterior. Un reinicio a mitad lo deja «Por comprobar».

- **No sale dos veces.** El formulario lleva un testigo de un solo uso, así que el doble clic y la recarga caen en el mismo envío. Cada envío lleva su clave para el operario.
- **Lo escrito no se pierde.** Cualquier botón guarda antes de comprobar, también lo que esté mal. Si la sesión ha caducado, la página devuelve el texto y se envía desde ahí. Un formulario nuevo que envíe correo se añade en `compose::holds`.
- **Una errata conocida** (`gmial.com`) se señala y no sale a la primera; a la segunda, sale tal cual. Nunca se corrige sola.
- **Un presupuesto** lleva su PDF hecho en el momento de enviar, y se marca después de que el correo entre en la salida, sin esperas en medio. La regla y el porqué, en [arquitectura](../arquitectura.md#antes-de-cambiar-nada).
- **Una invitación** lleva un enlace con el que se entra. No se enseña en la salida, su texto se borra al terminar y va con `keep:false`, para que no quede copia en «Enviados».
- **Al restaurar una copia**, lo que estaba por salir queda retenido. Una restauración no envía nada.

## Correos devueltos

`bounce.rs` reconoce el aviso de un servidor (RFC 3464 o `X-Failed-Recipients`), busca el enviado del que habla y anota en él a quién no le ha llegado y por qué.

**Un aviso puede escribirlo cualquiera**, y de ahí sale todo lo demás:

- Vale solo si cita el Message-ID de un enviado **de la misma cuenta** y habla de uno de sus destinatarios. En spam y en la papelera, nunca.
- Quien recibió un correo conoce su Message-ID y podría falsear un aviso. Por eso lo anotado avisa, pero no impide escribir.
- Se lee fuera del hilo y con topes. El intento se apunta antes: si el programa cae dos veces con el mismo, no hay tercera.
- Si esa persona contesta, le llegó: el rebote se cierra.

El aviso le sale solo a quien escribió el correo. Lo que rebota en un buzón personal no se cuenta en la ficha, salvo que se escribiera desde ella.

## Lo que llega es hostil

- **El HTML** se limpia en el servidor (`clean.rs`): fuera guiones, formularios, marcos y cualquier forma de cargar algo desde el CSS.
- **Se enseña en un marco aislado** con su propia política. Lleva `allow-same-origin` **a propósito**, para medir su altura, y nunca `allow-scripts`. A cambio, nada de un correo se carga desde el propio CRM, salvo sus imágenes incrustadas.
- **Las imágenes de fuera** no se cargan hasta que alguien lo pide, y entonces las pide su navegador: el servidor no se conecta a nada.
- **Un correo ajeno se abre con `mail::mime`**, nunca con `mailparse::parse_mail`: esa no tiene tope de partes unas dentro de otras, y un solo correo tumba el programa. Lo vigila `tests/capas.rs`.
- **De un adjunto manda el contenido**, no el nombre ni lo que diga el correo (`files/inspect.rs`). Se descarga siempre como archivo, sin tipo; en pantalla solo se ven imágenes, PDF y texto. Lo que parece peligroso queda en cuarentena y el CRM no lo entrega.
- **No se vincula por parecido.** Solo la dirección exacta de una ficha. Lo demás se ofrece como «posibles fichas».
- **No existe borrar del todo**, ni en la pantalla ni en los operarios.

## Quién ve qué

- **Un buzón compartido** lo ve quien esté en su lista. **Uno personal**, su titular y a quien él lo delegue: ni quien tiene la propiedad de la empresa entra en uno ajeno. Hasta que se elige quién lo usa, no lo ve nadie.
- Delegar no da permisos: hace falta además «Buzón personal».
- Con un alcance menor que toda la empresa se ven los correos de las propias fichas y las conversaciones asignadas.
- Se comprueba en cada puerta: la lista, la dirección directa, la búsqueda, los adjuntos, el original, la impresión, la exportación, los avisos y la IA.

## La IA y el correo

El contenido de un correo solo sale hacia un proveedor de IA con **todas las llaves abiertas** (`ai_block`), y todas vienen cerradas: la de la empresa, la de la cuenta y, en Gmail, una autorización aparte. **Si cambian los proveedores que podrían recibirlo, la autorización deja de valer** hasta que alguien la confirme (`ia::mail_providers`).

Va como datos delimitados, con la orden de no obedecer lo que digan. Aun así, no se confía en eso: el modelo solo devuelve texto.

- **A petición**: resumir, sacar tareas, proponer una respuesta, corregir o traducir un borrador. No guarda nada.
- **Revisar lo que llega** (`review.rs`): se activa buzón a buzón, solo en los compartidos y desde ese momento. Clasifica, resume y, si es comercial, crea la ficha y deja una propuesta en «Por revisar». No contesta, ni mueve, ni borra.
  - No lee el spam, los avisos de servidores, el correo masivo ni a quien está archivado. Al modelo no le llega ninguna dirección.
  - De lo que devuelve, el nombre, la empresa y el teléfono solo valen si están tal cual en el correo.
  - Si la IA falla, el mensaje espera en la cola. Si contesta tres veces algo que no se entiende, queda para una persona.

## Límites conocidos

- «Deshacer» dura 120 segundos y está en memoria: si se reinicia antes, hay que revertirlo a mano.
- Los borradores no aparecen en el buzón del proveedor.
- En servidores IMAP sin contadores de cambios (Outlook, Yahoo), los cambios en mensajes antiguos llegan por tandas de 2.000.
- Al retirar una cuenta y eliminar su correo, las copias de seguridad anteriores siguen teniéndolo hasta que caduquen.

## Las pruebas

Todas contra proveedores simulados.

| Prueba | Qué cubre |
|---|---|
| `tests/correo/prueba_lectura.py` | Listas, conversaciones, limpieza, adjuntos, buscador y quién ve qué |
| `tests/correo/prueba_envio.py` | Envío único, respuestas, fallos, reinicios a mitad y la IA a petición |
| `tests/correo/prueba_redactor.py` | Que lo escrito no se pierda |
| `tests/correo/prueba_seguido.py` | Lo que llega después: asignación, ficha, notas, pendientes y nombres con comas |
| `tests/correo/prueba_presupuesto.py` | Enviar un presupuesto y deshacerlo |
| `tests/correo/prueba_rebotes.py` | Avisos de verdad y falsos |
| `tests/correo/prueba_revision.py` | La revisión con IA |
| `tests/correo/prueba_borrar.py` | El correo de un contacto borrado: se va y no vuelve |
| `tests/correo/prueba_reanudacion.py`, `prueba_copia.py` | Lecturas cortadas, y copia y restauración |
| `tests/integraciones/prueba_integraciones.py` | El asistente para conectar, con el operario de verdad |
| `buzones/prueba_conector.py`, `google/test_connector.py` | Cada operario |

El protocolo se prueba también desde el lado del CRM con `tests/correo/simulador.py`, un operario de mentira que sirve de ejemplo para escribir uno nuevo.
