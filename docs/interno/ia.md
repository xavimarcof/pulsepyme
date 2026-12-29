# Inteligencia artificial, por dentro

Para quien vaya a cambiar cómo se pregunta a un modelo, añadir un proveedor o tocar lo que se le enseña. Cómo se conecta y cuánto gasta está en [el manual](../../manual/09-ia.md).

Tres reglas mandan sobre todo lo demás:

1. **La IA propone y una persona confirma.** El modelo solo devuelve texto. No tiene herramientas.
2. **Le llega solo lo que puede ver quien pregunta.** Un agente programado, los módulos que diga su configuración. El correo, nunca sin permiso expreso.
3. **El CRM no sale a internet.** Pregunta otro proceso, que recibe la clave y el texto y no tiene nada más.

| Archivo | Qué hay |
|---|---|
| `src/ia/proveedores.json` | Todos los proveedores, con sus direcciones, modelos, ayudas y avisos. Los campos, en [ESQUEMAS](../../buzones/ESQUEMAS.md) |
| `ia.rs` | Las claves, el orden y para qué se usa cada una |
| `ia/relevo.rs` | A quién se pregunta y quién contesta si uno no puede |
| `ia/fallos.rs` | Qué significa cada error de cada proveedor |
| `ia/direccion.rs` | La dirección de cada uno y si cobra |
| `bots/provider.rs` | El proceso que pregunta: `pulsepyme provider-worker` |
| `bots/provider/place.rs` | A qué direcciones se puede llamar |
| `chat.rs` | El asistente |
| `bots.rs` | Los agentes programados |
| `mail/rules/ai.rs`, `mail/review.rs` | La IA del [correo](correo.md#la-ia-y-el-correo) |
| `dashboard/control.rs` | Los topes del día y del mes |

## Una pregunta, de principio a fin

Todo texto se pide con `ia::relevo::ask`. Mira a quién le toca, reserva el consumo, abre `provider.sock` y espera. El arranque lanza un proceso para esa petición; ese proceso pregunta, contesta `{"text"}` o `{"error","until"}` y se acaba. **Lo que diga el proveedor no pasa de ahí**: el CRM solo recibe un motivo de una lista cerrada (`ia::KeyState`).

La única petición que no pasa por el relevo es la de un agente con su propia clave.

## El relevo

La empresa ordena hasta seis proveedores. Contesta el primero que puede.

- La primera clave que se conecta entra sola en la lista. Las demás, cuando alguien las pone: así nadie recibe datos sin que se haya decidido.
- Una función con proveedor propio (el asistente, los agentes, clasificar el correo o redactar) empieza por el suyo y sigue por la lista.
- Un agente con clave propia **no se releva**: quien la puso decidió a dónde van sus datos.
- Si solo queda uno posible, se le pregunta aunque esté en pausa: esperar no ayuda.
- Si están todos en pausa, se hace un último intento con el que antes vuelva. Lo que se repite solo (la revisión del correo, los agentes) no insiste: gastaría el tope del día para nada.
- Cada proveedor tiene 92 segundos. Pasados dos minutos desde el principio ya no se prueba con otro.

| Qué ha pasado | Se le vuelve a preguntar |
|---|---|
| Sin cuota (`limit`) | A la hora que diga; si no la dice, a los 15 minutos |
| Sin saldo (`credit`) | A la hora que diga; si no la dice, en una hora |
| Clave rechazada (`auth`) | A las 6 horas |
| Modelo desconocido (`model`) | A los 30 minutos, solo con ese modelo |
| No responde (`network`) | A los 2 minutos |
| Respuesta que no se entiende (`format`) | En la siguiente: no hay pausa |

La hora que dice el proveedor se respeta entre 30 segundos y 6 horas: puede haberse recargado antes. Las pausas acaban también al probar la conexión con éxito o al cambiar la clave. El orden, las pausas y las claves están en `ia.enc`, cifrado con `claves/pulsepyme-agents`. El cofre (`vault.rs`) es el mismo que guarda las claves de WhatsApp.

Los proveedores no se ponen de acuerdo en cómo decir que no. OpenAI contesta 429 sin saldo; Anthropic, 400; Perplexity, 401; OpenRouter puede dar un error con un 200. Las excepciones están en `fallos.rs`.

## El gasto

- **Cada intento cuenta**, también el que falla y el del relevo, y se reserva antes de preguntar.
- De fábrica: 100 peticiones al día, 5 euros al mes y un céntimo por petición. El tope del día es para todos; el del mes, solo para los de pago.
- **Al contestar, lo apartado se cambia por lo que ha costado** (`precios.rs`): lo que declara el proveedor (OpenRouter y xAI) o sus tokens por la tarifa del catálogo (`precios`). Sin una cosa ni la otra, o si falla, se queda la estimación. Se guarda en millonésimas de euro y se enseña en céntimos, hacia arriba.
- Un dólar se cuenta como un euro, y de una tarifa que cambia con la hora se coge la cara: mejor pasarse que quedarse corto. Lo que un proveedor diga que no sea creíble se descarta.
- Las tarifas se revisan a mano: al hacerlo, cambia también `tarifas`, la fecha que se enseña.
- **Lo que no consta que sea gratis cuenta como de pago.** Es gratis un programa en tu equipo o en tu red, el modelo sin coste que diga el catálogo (`gratis_modelo`) o una cuenta que quien administra ha marcado como gratuita.

## A dónde se puede llamar

`place.rs` lo decide en cada petición, y es lo que evita que una dirección escrita a mano sirva para llegar a otro sitio:

- **A un proveedor de internet**: solo `https`, puerto 443, nombre público y direcciones públicas. Se resuelve una vez y se llama a esa misma dirección. No se siguen redirecciones ni se usa proxy.
- **A un servidor propio** (Ollama, LM Studio, llama.cpp o cualquiera compatible con OpenAI): solo a esa máquina y ese puerto. Con `http`, tiene que estar en este equipo o en su red.
- **Nunca** a las direcciones por las que una nube reparte credenciales.

En un contenedor, `localhost` es el propio contenedor: se propone `host.docker.internal`.

## El asistente

- Va una consulta a la vez para toda la empresa. Las conversaciones están en memoria y se olvidan a los 30 minutos.
- El modelo contesta siempre un JSON con una forma fija: una respuesta, una propuesta, «esto no es del CRM» o qué apartados del manual le faltan. Lo que no encaje se rechaza.
- **Una propuesta es un formulario relleno.** Al confirmarlo se comprueba como si se hubiera escrito a mano.
- **Lo que sabe del programa sale de `manual/`.** Van el índice y los apartados que elige `manual::for_question`. Si no bastan pide otros por su título, y se le pregunta una segunda vez, nunca una tercera.
- Las preguntas sobre el equipo no llegan a ningún modelo: [se contestan con reglas](permisos.md#el-asistente-y-los-conectores).
- Lo que se ha sacado de un correo y está en una ficha solo se le enseña si la IA del correo está autorizada.

## Los agentes programados

Cada uno dice qué módulos lee, cuándo trabaja (a mano, cada tanto, cada día, de lunes a viernes o cuando le avisa otro programa) y qué prepara: un informe, una nota, una tarea, un correo o un presupuesto. **Leen datos de toda la empresa**, así que sus informes piden verlo todo. Solo proponen. Si el programa se para a mitad, la ejecución queda como interrumpida y no se repite.

## Añadir un proveedor

1. **Su entrada en `proveedores.json`.** Si habla el formato de OpenAI, muchas veces es todo. `catalogo_valido` comprueba que no falte nada. Las direcciones y los límites, de su documentación oficial, con el enlace en `fuentes`.
2. **Su logotipo**: [logotipos](../logotipos.md).
3. **Sus errores**, en `fallos.rs`, si se salen de lo normal: 401 es la clave, 402 el saldo, 404 el modelo, 429 el límite y 5xx una avería.
4. **Una prueba** en `fallos/tests.rs`, con lo que contesta de verdad cuando no puede.

Lo que suele salir mal:

- **Que la lista de modelos conteste no demuestra que la clave valga.** En OpenRouter, Ollama Cloud y Hugging Face es pública. Se comprueba en otra dirección (`validacion_url`).
- **El razonamiento gasta.** En Anthropic cuenta dentro de `max_tokens`; en Kimi está siempre activo y se le pide el menor esfuerzo (`extra`).
- **Lo que piensa un modelo** puede venir delante de la respuesta, entre `<think>` y `</think>`. Se quita.
- **Qwen** tiene una clave por región. Otra dirección solo se admite si acaba como diga `zona`.
- **Las listas largas vienen por páginas.** Se pide la mayor.

Las tarjetas «Próximamente» (calendario de Microsoft, facturación) no tienen nada detrás.

## Las pruebas

`tests/integraciones/prueba_relevo.py` (el relevo entero, con proveedores simulados), `prueba_local.py` (servidores propios), `prueba_integraciones.py` (las pantallas) y `tests/correo/prueba_revision.py` (la revisión del correo). Ninguna sale a la red.
