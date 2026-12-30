# Arquitectura

Para quien va a cambiar el código. Dice cómo encajan las piezas y dónde se toca cada cosa.

- [De un vistazo](#de-un-vistazo) · [Los procesos](#los-procesos) · [Los sockets](#los-sockets) · [Una petición, de principio a fin](#una-petición-de-principio-a-fin)
- [Las tres capas](#las-tres-capas) · [Dónde se toca cada cosa](#dónde-se-toca-cada-cosa) · [Los datos](#los-datos) · [El trabajo de fondo](#el-trabajo-de-fondo)
- [Antes de cambiar nada](#antes-de-cambiar-nada) · [Cómo se hace…](#cómo-se-hace) · [Las pruebas](#las-pruebas)

Los módulos con más miga tienen su propio documento: [correo](interno/correo.md), [equipo y permisos](interno/permisos.md), [importación](interno/importacion.md) e [inteligencia artificial](interno/ia.md).

## De un vistazo

Es **un solo programa en Rust**. Las páginas se escriben en el servidor y funcionan sin JavaScript; el poco que hay va suelto, sin empaquetar. Los datos están en [redb](https://github.com/cberner/redb), una base de clave y valor que es un archivo. No hace falta ni servidor web ni base de datos aparte. Los dos operarios de correo son guiones de Python que van dentro del ejecutable.

Cuatro decisiones explican casi todo lo demás:

1. **El proceso que tiene los datos no tiene red.** Lo que haya que pedir fuera lo hace otro proceso, que no tiene los datos.
2. **Un solo hilo atiende a todos.** No hay dos peticiones a medias a la vez, así que comprobar y guardar es seguro sin cerrojos. A cambio, lo que ocupa el hilo para a todo el mundo.
3. **Los permisos se miran en el servidor y lo que no tiene regla no existe.** Una dirección nueva sin su regla contesta 404 a todos.
4. **La inteligencia artificial propone y una persona confirma.** Ni un modelo ni un conector tienen con qué enviar, firmar, facturar o cobrar.

## Los procesos

`pulsepyme`, sin nada detrás, es el **arranque** (`src/launch.rs`): prepara la carpeta de datos y las claves, pone en marcha a los demás, los levanta si se caen y hace los trabajos de cada día. Todos son el mismo ejecutable con otra palabra detrás, y todos corren con el mismo usuario: lo que separa a unos de otros es el encierro que se pone cada uno al empezar.

```mermaid
flowchart LR
  navegador([Navegador]) -->|https| puerta
  app([Aplicación con MCP]) -->|https| puerta

  subgraph equipo [Tu equipo]
    puerta[Puerta]
    crm[CRM<br>sin internet]
    arranque[Arranque]
    buzones[Operario de buzones]
    google[Operario de Google]
    lector[Lector de hojas<br>sin internet]
    ia[Una consulta a la IA]
    aviso[Un aviso al móvil]
    puerta -->|web.sock, mcp.sock| crm
    crm --> buzones
    crm --> google
    crm --> lector
    crm -->|provider.sock, push.sock, hooks.sock, whatsapp.sock| arranque
    arranque --> ia
    arranque --> aviso
    arranque --> otros[Un aviso a otro programa]
    arranque --> wa[Un mensaje de WhatsApp]
  end

  buzones --> correo([Servidores de correo])
  google --> gmail([Gmail y Google Calendar])
  ia --> modelo([El proveedor de IA])
  aviso --> movil([Servicio de avisos])
  otros --> flujo([n8n, Make, Zapier…])
  wa --> meta([Meta])
```

| Proceso | Orden | Qué hace | Qué puede tocar | A internet |
|---|---|---|---|---|
| **Arranque** | `pulsepyme` | Vigila a los demás y hace las copias | Todo lo de la instalación. No se encierra, pero tampoco escucha a nadie de fuera | no |
| **Puerta** | `puerta` | Pone el https, frena a quien insiste y pasa las peticiones | Su carpeta `https/` y los sockets `web` y `mcp` | sí |
| **CRM** | `serve` | Las pantallas, los datos y los permisos | La carpeta `crm/`, los sockets y sus tres claves | **no** |
| **Buzones** | `operario-buzones` | IMAP, POP3, SMTP y el acceso de Microsoft (`buzones/conector.py`) | Su carpeta y su clave | sí |
| **Google** | `operario-google` | Gmail con el botón de Google, y el calendario de cada persona (`google/connector.py`) | Su carpeta y su clave | sí |
| **Consulta a la IA** | `provider-worker` | Una petición a un proveedor, y se acaba. Hasta 6 a la vez | Nada | sí |
| **Aviso al móvil** | `push-worker` | Un aviso, y se acaba. Hasta 4 a la vez | La clave de los avisos | sí |
| **Aviso a otro programa** | `hook-worker` | Entrega un webhook, y se acaba. Hasta 2 a la vez | Nada | sí |
| **Mensaje de WhatsApp** | `whatsapp-worker` | Una petición a Meta, y se acaba. Hasta 4 a la vez | Nada | sí |
| **Novedades** | `novedades` | Una vez al día, pregunta a GitHub cuál es la última versión | La carpeta de los sockets, para dejarlo escrito | sí |
| **Lector de hojas** | `import-worker` | Lee un Excel o un CSV y se acaba. Lo lanza el CRM, y hereda su encierro | Lo del CRM, con tope de memoria, de CPU y de tamaño | **no** |

El encierro está en `launch/jail.rs`: [landlock](https://landlock.io) para los archivos y seccomp para la red. Un proceso sin red solo puede abrir sockets Unix, y se lo impide el núcleo. Con un núcleo que no conozca landlock se sigue sin él; seccomp es obligatorio. Cada proceso arranca con el entorno vacío y recibe solo lo suyo.

Si uno se cae, el arranque lo levanta con una pausa cada vez más larga. La puerta y el CRM son imprescindibles: si uno de los dos cae tres veces seguidas sin aguantar ni veinte segundos, se para todo y se dice por qué. También se vigila que conteste: si el CRM lleva cinco minutos sin responder, el arranque lo para y lo levanta (`services.rs`).

**Si falla el disco**, `redb` no vuelve a leer ni a escribir hasta que se abre de nuevo. `disk.rs` lo detecta, contesta con una página que lo explica y, en cuanto se puede escribir otra vez, sale para que el arranque lo levante. Con menos de 50 MB libres no deja guardar nada, para no llegar a eso.

## Los sockets

Están en la carpeta de marcha (`PULSEPYME_EN_MARCHA`), que solo puede abrir el usuario del programa.

| Socket | Quién llama | Quién contesta | Para qué |
|---|---|---|---|
| `web.sock` | Puerta | CRM | Las personas, los avisos de otros programas a un agente y los de Meta (`/crm/hooks/…`) |
| `mcp.sock` | Puerta | CRM | Los conectores (`/mcp`) y la firma a distancia (`/firma`) |
| `admin.sock` | Las órdenes del servidor y las copias | CRM | Estado, enlace para entrar y el contenido de la copia. Pide la clave de servicio |
| `copias.sock` | CRM | Arranque | Ver, hacer y descargar copias desde Ajustes. Pide la clave de servicio |
| `provider.sock` | CRM | Arranque | Una consulta a la IA: lanza un `provider-worker` |
| `push.sock` | CRM | Arranque | Un aviso: lanza un `push-worker` |
| `hooks.sock` | CRM | Arranque | Un aviso a otro programa: lanza un `hook-worker` |
| `whatsapp.sock` | CRM | Arranque | Una petición a Meta: lanza un `whatsapp-worker` |
| `buzones/buzones.sock` | CRM | Operario de buzones | [Correo](interno/correo.md#el-protocolo-de-los-operarios) |
| `google/google.sock` | CRM | Operario de Google | Correo, con el mismo protocolo, y [el calendario](interno/correo.md#el-calendario) |

Con `mcp.sock` no se llega a ninguna pantalla: es otro reparto de rutas (`server::remote`), con otras cabeceras.

## Una petición, de principio a fin

1. **La puerta** (`door.rs`) la recibe. Si la dirección no es suya, 404. Si esa IP ha gastado su cupo, 429. Quita las cabeceras con las que alguien podría hacerse pasar por otro y le pasa el resto al CRM, por su socket.
2. **La guarda** (`guard.rs`) está delante de todas las pantallas. Mira, por este orden: que el origen sea el de la instalación (en un `POST`, siempre), quién es, si su cuenta y su sesión siguen valiendo y qué pide esa dirección según `perms::route`. **Sin regla, 404.** Lo que se deniega al escribir queda anotado.
3. **La persona viaja con la tarea.** Desde ahí, cualquier función puede preguntar `team::can(módulo, acción)` sin que nadie se lo pase.
4. **La pantalla** (`pages`) lee lo que llega, pide a la lógica y pinta. La lógica vuelve a mirar el permiso, ahora sobre el registro concreto. Lo que la persona no ve no existe para ella: 404, no 403.
5. **La respuesta** sale con su política de contenido. Una página solo ejecuta los guiones cuya huella está apuntada en `guard::policy`.

Si algo se rechaza, el formulario vuelve con todo lo que se había escrito (`web::wrong`). Y un correo a medias no se pierde ni cuando ha caducado la sesión.

## Las tres capas

Cada módulo separa tres cosas, y la dependencia va en un solo sentido:

| Capa | Dónde | Qué hace |
|---|---|---|
| **Pantallas** | `pages.rs` o `pages/` | Lo que se recibe y lo que se pinta |
| **Lógica** | el archivo del módulo | Qué se puede hacer y qué pasa al hacerlo. No sabe de HTML ni de HTTP |
| **Datos** | `store.rs` o `store/` | Leer y guardar en la base |

Un módulo pequeño puede ser un solo archivo mientras no mezcle datos y pantallas. Lo que es pantalla por naturaleza está en una lista: `web`, `ui`, `guard`, `server`, `door`, `brand` y `main`.

`tests/capas.rs` lee los archivos y falla si:

- quien toca la base también pinta o contesta, o un archivo de una capa hace lo de otra;
- la lógica o los datos usan una pantalla. De `web` y `ui` solo pueden usar `web::esc`, `web::amount`, `web::money` y `ui::date`;
- se pinta algo fuera de `pages`;
- una pantalla lee las fichas sin mirar permisos (`stored_contacts`);
- alguien abre un correo con `mailparse::parse_mail` en vez de con `mail::mime`;
- «hoy» sale de la hora de Londres y no de la del sitio.

Otra dependencia que conviene respetar, aunque ninguna prueba la vigila: el directorio de personas (`org`) no conoce a los módulos a los que afecta. Lo que pasa después de cambiar a alguien está en `people/effects.rs`.

## Dónde se toca cada cosa

Donde se cita un módulo, incluye su carpeta. Cada archivo empieza diciendo qué es.

| Si quieres cambiar… | Está en |
|---|---|
| **El arranque, los procesos y las órdenes** | `launch`: `services` (qué procesos hay), `jail` (qué puede cada uno), `keys`, `settings` (las variables), `jobs` (lo de cada día), `copies` (las copias), `command` (lo que se escribe en la terminal) |
| **El https y el freno** | `door`: `certs`, `limits`, `slow` |
| **Qué dirección lleva a qué pantalla** | `server.rs`, y `mail.rs`, `people.rs` e `import.rs` para las suyas |
| **Quién entra** | `auth` (contraseña, código y sesión), `org/entry.rs` (dominios y empresas de fuera) |
| **Quién puede qué** | `perms.rs` (el catálogo, los perfiles y la regla de cada dirección), `team.rs` (las preguntas), `org` (personas, roles y equipos), `people` (sus pantallas) |
| **Las fichas** | `contacts` (qué es), `cards.rs` (cómo cambia), `activities` (seguimientos), `web` (sus páginas), `directory.rs` (el índice en memoria) |
| **Presupuestos, catálogo y contratos** | `sales.rs`, `docs`, `signing` (firma a distancia), `pdf` |
| **Facturas, cobros y centro de mando** | `dashboard`: `facturas`, `work`, `panel`, `control` (empresa y límites de la IA) |
| **Proyectos** | `dashboard/kanban` |
| **Correo** | `mail`, y los operarios en `buzones/` y `google/` |
| **Traer y llevarse datos** | `import` |
| **WhatsApp** | `whatsapp`: `inbox` (lo que manda Meta), `wire` (lo que se le pide), `templates`, `setup` (la conexión) |
| **La agenda fuera** | `calendario` (la dirección de solo lectura), `calendario/google.rs` (en los dos sentidos) |
| **La IA** | `ia` (claves, orden y relevo), `chat` (el asistente), `bots` (los agentes), `bots/provider` (cómo se habla con cada proveedor), `approvals` (lo que queda por revisar) |
| **Los conectores** | `mcp` (claves y permisos), `agent.rs` (las herramientas) |
| **La primera vez, los niveles y la ayuda** | `estreno`, `nivel`, `ejemplo` (la empresa inventada), `manual.rs` y los textos de `manual/` |
| **El disco lleno o dañado** | `disk.rs`: abre las bases, mira el sitio que queda y para las escrituras a tiempo |
| **Las copias** | `backup.rs` (qué lleva), `launch/copies.rs` (cómo se guarda y se comprueba), `copias` (su pantalla) |
| **Los avisos del móvil** | `iphone` (a quién y de qué), `push.rs` (cómo se mandan) |
| **La pinta** | `style.css`, `ui.rs` (marco, iconos y piezas), `brand.rs` ([logotipos](logotipos.md)) |
| **Cómo se busca y cómo se dice una fecha** | `search.rs`, `dates.rs`. Uno solo para todo el programa |

## Los datos

Todo está en la carpeta de datos (`PULSEPYME_DATOS`):

| Qué | Contenido | En la copia |
|---|---|---|
| `crm/crm.redb` | Todo lo del CRM menos el correo | Sí, menos los móviles que reciben avisos |
| `crm/mail.redb` | Cuentas, mensajes, envíos y reglas de correo | Sí, menos los cambios que faltan por aplicar en el proveedor |
| `crm/access.redb` | Contraseñas (su huella), códigos y claves de los conectores | Sí |
| `crm/agents.enc`, `crm/ia.enc`, `crm/whatsapp.enc` | Los agentes, las claves de IA con su orden y las de Meta. Cifrados | Sí |
| `crm/project-files/` | Los archivos de los proyectos | Sí |
| `crm/mail-adjuntos/` | Adjuntos del correo. Los recibidos se vuelven a pedir al proveedor; **los de un borrador solo están aquí** | No |
| `crm/import-tmp/` | Archivos a medio importar. Se vacía al arrancar | No |
| `buzones/`, `google/` | Lo de cada operario: accesos cifrados y diario de envíos | Sí |
| `claves/` | Las claves con las que se cifra lo anterior | Sí, menos la de servicio, que se crea sola |
| `https/` | El certificado | No |
| `copias/` | Las copias | — |

Cada valor de la base es un JSON, salvo los PDF, las fotos y el índice de cambios.

| Tabla de `crm.redb` | Contenido | Se define en |
|---|---|---|
| `contactos` | La ficha entera: oportunidades, presupuestos, contratos, seguimientos e historial | `contacts/store.rs` |
| `contact_versions` | Qué fichas han cambiado hace poco, para poner al día el índice en memoria | `directory.rs` |
| `productos` | El catálogo | `sales.rs` |
| `dashboard` | Un solo registro: empresa, facturas, borradores, proyectos, cobros, límites y bajas del correo comercial | `dashboard/store.rs` |
| `invoice_pdf` | Los PDF originales de las facturas | `dashboard/facturas/archive/store.rs` |
| `org_v1`, `org_audit_v1`, `org_avatar_v1` | Personas, roles y equipos; el registro de actividad; las fotos | `org.rs` |
| `importaciones`, `importaciones_diario`, `importaciones_mapas`, `facturas_historicas` | Qué se importó, cómo deshacerlo, las columnas recordadas y las facturas de otros programas | `import/records.rs` |
| `iphone_push` | Los móviles que reciben avisos | `iphone/store.rs` |
| `whatsapp`, `whatsapp_mensajes`, `whatsapp_archivos`, `whatsapp_indice`, `whatsapp_estado` | Las conversaciones, sus mensajes y archivos, cómo se encuentran y cómo va la conexión | `whatsapp/store.rs` |
| `calendario_google`, `avisar` | Qué se sabe ya en Google Calendar, y de qué se ha avisado a otros programas | `calendario/google/store.rs`, `avisar/store.rs` |

En `mail.redb` (`mail/store.rs`): `cuentas`, `mensajes`, `cuerpos`, `salida` y `estado`, que van en la copia; `texto` y `claves`, que se rehacen al restaurar; y `pendientes`. En `access.redb`: `auth_v1` y `remote_mcp`.

**Solo en memoria**, y se pierde al reiniciar: las sesiones, los códigos de firma ya entregados, las conversaciones con el asistente, las importaciones a medias y el «Deshacer» del correo.

**Un campo nuevo** lleva `#[serde(default)]`, para leer lo que se guardó sin él, y `skip_serializing_if`, para no escribirlo vacío. **Un estado guardado** («Aceptado», «Ganada»…) se define con `states!` y uno que se pide en un formulario, con `choices!` (`states.rs`): con ellos una errata no compila, y un valor de una versión más nueva se conserva tal cual. El texto de un estado que ya existe no se cambia nunca: es lo que está guardado.

## El trabajo de fondo

| Qué | Cada cuánto | Dónde |
|---|---|---|
| Bandeja de salida | 2 s | `mail/sync.rs`, `mail/compose/deliver.rs` |
| Cambios que faltan por aplicar en el proveedor | 6 s | `mail/sync.rs` |
| Sincronizar los buzones que lo tengan puesto | Se mira cada 5 s; de 5 a 60 minutos por cuenta, dos a la vez | `mail/sync.rs` |
| Correos devueltos y revisión con IA de lo que llega | Seguido, mientras haya cola | `mail/bounce.rs`, `mail/review.rs` |
| Agentes programados | Se mira cada 10 s | `bots.rs` |
| Avisos al móvil | 90 s | `iphone.rs` |
| Avisos a otros programas | 20 s | `avisar.rs` |
| Google Calendar | 60 s | `calendario/google.rs` |
| Archivos y plantillas de WhatsApp | 15 s; las plantillas, cada hora | `whatsapp.rs` |
| Importaciones abandonadas | 10 minutos; caducan a las 2 horas | `import/wizard.rs` |
| Copia de seguridad | Cada día, a las 03:15 si no se elige otra hora | `launch/jobs.rs` |
| ¿Hay una versión nueva? | Una vez al día | `launch/news.rs` |
| El certificado | Se renueva cuando le queda un tercio | `door/certs.rs` |

Las tres últimas son del arranque y de la puerta; las demás, del CRM.

## Antes de cambiar nada

Romper una de estas no siempre da un error a la vista.

1. **Entre comprobar y guardar no hay ningún `.await`.** Es lo que evita que dos peticiones se pisen. Las fichas y la bandeja de salida comprueban además dentro de la misma escritura; el registro `dashboard` (facturas, cobros, proyectos) no, y ahí esta regla es la única protección. Lo que tenga que esperar, como recibir un archivo, va antes de leer.
2. **Una sola escritura abierta por base.** Abrir otra dentro de la primera cuelga el programa. `cards::change` y `org::record` abren la suya: se llaman después de guardar. Para anotar en el registro de actividad dentro de una que ya está abierta, `org::note`. Tomar dos veces un `Mutex` también lo cuelga.
3. **Lo que ocupa el hilo para a todos.** Lo pesado va a un proceso aparte o a `spawn_blocking`, y desde ahí la base solo se lee.
4. **`tokio::spawn` pierde a la persona.** Dentro, `team::can` contesta que no a todo, pero `web::money` enseña los importes, porque no sabe a quién ocultárselos. Lo que haga falta de ella se recoge antes.
5. **Los presupuestos y los seguimientos de una ficha ni se reordenan ni se borran**, solo se añaden al final. Su posición está en los enlaces y en el número del presupuesto, que es la clave de su factura y de su proyecto.
6. **La huella de un contrato cubre el presupuesto entero, tal como se guarda** (`docs.rs`). Un campo nuevo en `Quote` o en `Line` que se escriba vacío, otro orden de los campos u otro texto de estado invalidan todos los contratos, también los firmados. Ahí, `skip_serializing_if` no es opcional.
7. **Una factura registrada no cambia de número, de fecha ni de importe.** Su total puede ser algún céntimo distinto del del presupuesto: vale el del documento emitido. Se le anotan el vencimiento, los cobros y su PDF, y se rectifica con un abono por el total. Lo registrado por error se puede retirar mientras no tenga nada de eso ni conste como cobrado.
8. **Quien no puede ver algo no debe poder deducirlo**: ni por un total, ni por un contador, ni por un mensaje de error, ni porque salga al buscarlo. Un importe se pinta con `web::money`; una suma, si `team::sums` lo permite.
9. **Nada de fuera se pinta sin `web::esc`.** La única excepción es el cuerpo de un correo, que limpia `mail/clean.rs` y se enseña en un marco aislado.
10. **El correo de un presupuesto entra en la salida antes de marcarlo como enviado** (`compose::queue`), sin esperas en medio. Están en bases distintas y no se pueden guardar a la vez. Si todo se para justo ahí, la salida retiene ese correo; al revés, quedaría «Enviado» un presupuesto que nadie ha mandado.
11. **Quien escriba en `contactos` llama a `directory::mark` en la misma escritura.** Si no, las listas enseñan datos viejos.
12. **Un formulario enviado dos veces se atiende una.** Lo hace `web/once.rs` con los que contestan con una redirección. El que cambia algo que otra persona puede haber cambiado lleva además la huella de lo que enseñaba (`web::edits`, o `rev` en facturas, cobros y proyectos).
13. **Una petición se abandona si el navegador se va**, en cualquier `.await`. Lo que ya se ha mandado fuera y hay que apuntar va en un `tokio::spawn` al que se espera, como los mensajes de WhatsApp.
14. **Lo que cambia en una ficha pasa por `cards::change`**, que mira el permiso con la ficha delante y deja el apunte en el historial. Lo que cambia en el equipo, por `org::apply`.

## Cómo se hace…

- **Una pantalla nueva.** El manejador en `pages`, la ruta en `server.rs` (o en `mail.rs`, `people.rs` o `import.rs`) y su regla en `perms.rs`: hay una prueba que lo exige. Para que salga en el menú, `ui.rs`. Si lleva guion propio, `guard::policy`. Y su apartado en `manual/`.
- **Un formulario.** `method=post`, cada campo dentro de su `<label>` y con sus límites escritos (`required`, `maxlength`…). Si se puede rechazar por algo más, `web::wrong`. Un campo que casi nadie usa, dentro de `ui::more`.
- **Algo que elimina o anula.** Un `<details>` que diga qué pasa, una casilla «Confirmo…» y el botón con `class=danger`. Siempre igual.
- **Un buscador.** `ui::finder` para el formulario y `search::Query` para decidir qué sale: así las tildes, el orden de las palabras y el formato de un teléfono dan igual en todas partes. Solo se le pasan los textos que la persona ve.
- **Una operación nueva en una ficha.** Un valor en `states::Op`, su permiso en `cards::op_need`, su caso en `cards::run` y su formulario. Si falta algo no avisa el compilador: contesta «Revisa los campos obligatorios».
- **Que además la haga un conector.** `team::may_change`, la herramienta en `agent.rs`, y `SCOPES`, `permitted` e `invoke` en `mcp`.
- **Un estado nuevo.** Una línea en su `states!`. El compilador señala los `match` que enumeran los casos, pero no los `==` ni los `_`: búscalos por el nombre del tipo.
- **Un dato nuevo en una ficha.** El campo en `contacts.rs`; después, `contacts::Action`, `cards.rs` y `web/card.rs`. Si es sensible, su `perms::Field`; si sale en las listas, `directory::Row`; si se importa o se exporta, `import/fields.rs`, `import/records.rs` e `import/export/gather.rs`.
- **Una tabla nueva.** Se define en el `store.rs` de su módulo y se crea en `store::open`. Para que entre en la copia, en `backup.rs`: el campo en `Snapshot`, leerlo, restaurarlo y **subir `FORMAT`**. Sin eso, un programa anterior la restauraría sin esos datos y sin avisar.
- **Avisar de algo en el móvil.** En `iphone::events`, que decide qué ve cada persona. El aviso solo dice de qué clase es, nunca un dato.
- **Dejar algo anotado en el registro de actividad.** Un valor en `org::Action` y `org::record`, después de guardar.
- **Cambiar algo que se ve.** También su apartado de `manual/`, que es lo que contesta el asistente. Si cambia un nombre citado entre «», una prueba lo señala; si cambia lo que hace, no.

### Los niveles

Cada persona ve el programa en Sencillo, Intermedio o Experto (`nivel.rs`). **No es un permiso**: lo que no sale en el menú está en «Más», y un error, un aviso o un importe pendiente se ven siempre. Lo que la empresa ya usa tampoco se esconde. Cambia el menú, los campos plegados, la ayuda de cada pantalla (que es el primer párrafo de su apartado en `manual/`) y cómo contesta el asistente.

## Las pruebas

Todas usan empresas inventadas en carpetas temporales. Ninguna sale a la red. Cada guion explica al principio cómo se lanza; casi todos los de Python prueban el ejecutable que se diga en `BIN`.

| Qué | Dónde |
|---|---|
| Las de Rust: lógica, permisos de cada dirección, capas y manual | `cargo test` |
| El recorrido completo de una empresa | `smoke.py` |
| Permisos de cada perfil en cada pantalla | `tests/permisos.py` |
| La entrada y la primera vez | `tests/acceso.py`, `tests/estreno.cjs` |
| Correo | `tests/correo/prueba_*.py`, `buzones/prueba_conector.py`, `google/test_connector.py` |
| Integraciones y relevo entre proveedores de IA | `tests/integraciones/prueba_*.py` |
| Importar y exportar | `tests/importacion.py` |
| Que aguanta con miles de fichas | `tests/fichas.py` |
| Que la instalación y la actualización funcionen, con Docker y sin él, y el https | `tests/instalacion.sh`, `tests/limpio.sh`, `tests/https.sh` |
| Cómo se ve, en varios anchos y temas, con Chromium | `tests/visual.cjs`, `tests/mobile.cjs` y los `visual.cjs` de cada carpeta |
