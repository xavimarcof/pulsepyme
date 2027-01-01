# Cambios

Aquí se cuenta lo que nota quien usa PulsePyme. El formato es el de [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y las versiones siguen [SemVer](https://semver.org/lang/es/).

## 0.1.0-beta.13

Completa tres arreglos del correo de la versión anterior.

- Desde una cuenta de Gmail también se puede escribir a direcciones con apóstrofo y otros signos poco corrientes.
- Si te piden que respondas a dos direcciones, puedes hacerlo aunque solo tengas permiso para escribir a tus contactos.
- Dos correos iguales enviados seguidos no salen repetidos en Enviados, tampoco con los servidores que les cambian el identificador.

## 0.1.0-beta.12

Sigue sin traer nada nuevo: arregla lo de cada día, sobre todo el correo y lo que pasa cuando dos personas trabajan a la vez.

**El correo**

- Se puede escribir y responder a quien lleva una coma en el nombre, como «Reformas López, S.L.». Antes el CRM rellenaba la dirección y luego no la aceptaba.
- También a direcciones con signos poco corrientes, como el apóstrofo. Y a un dominio con ñ no se le propone el de otra empresa.
- Lo que decides para una conversación vale para lo que llegue después: a quién está asignada, de qué ficha es o que no es de ninguna.
- Solo se asigna una conversación a quien ve esa bandeja.
- La nota interna se ve al abrir la conversación, aunque el cliente haya contestado.
- Un borrador a medias ya no quita al cliente de «Pendientes de respuesta».
- El adjunto de un borrador se abre aunque su nombre lleve tildes o «€».
- Dos correos iguales enviados seguidos ya no salen repetidos en Enviados.
- Si te piden que respondas a dos direcciones, se responde a las dos.
- Al buscar hasta un día se busca el día entero, también cuando cambia la hora.

**WhatsApp**

- Si corriges el teléfono de una ficha, se escribe al nuevo. Si ya hablabais en el de antes, la ficha lo dice y te deja elegir.

**Trabajar entre varios**

- Guardar una tarifa o las condiciones de un presupuesto desde una pestaña abierta hace rato ya no deshace lo que haya cambiado otra persona: te dice cómo está ahora.
- Completar dos veces un seguimiento se apunta una sola vez.
- Antes de suspender o archivar a alguien, el CRM dice si tiene correos programados, que saldrán a su hora.

**Contactos, agenda y proyectos**

- Cambiar la fecha de un mensaje que llegó de tu web no le pega los renglones, y se puede aunque sea muy largo.
- Las etiquetas que no caben se dicen, en lugar de cortarse.
- Un nombre largo con muchas tildes cabe si caben sus letras.
- Al proyecto de un presupuesto se le puede poner la fecha sin tener que ponerle antes un nombre.
- Al pasar de mes o de vista en los proyectos se sigue con lo que estabas buscando.

**Importar y exportar**

- Un 100 % de Excel entra como 100 %. Antes entraba como 1 %.
- Los proyectos que exportas vuelven a entrar como estaban: con sus tareas enteras, las hechas como hechas y los archivados, archivados.

**Claude y otras aplicaciones conectadas**

- Una misma orden repetida en menos de un minuto no crea dos fichas, dos notas ni dos presupuestos.
- Si una orden está mal, se dice qué dato falta, sobra o no se entiende. Antes la respuesta era siempre la misma.

## 0.1.0-beta.11

Otra versión sin nada nuevo: arregla lo que hay, probado con datos y despistes corrientes.

**Contratos, facturas y PDF**

- Si tu cliente pulsa «Firmar» dos veces, ve su justificante las dos. Antes, la segunda le decía que no se había firmado, cuando sí lo estaba.
- En los PDF ya no salen cuadraditos en lugar de tabuladores, viñetas de Word o emojis, y una dirección web muy larga no se sale del papel. El texto guardado no cambia.
- Un concepto con muchísimos renglones sigue en la página siguiente del PDF. Antes se cortaba.
- Un texto que cabe justo, con varios renglones, se puede guardar. Antes daba error en contratos, condiciones, notas y descripciones.
- Al marcar una factura como cobrada a mano se guarda el día, y se ve junto a la factura. Las que ya estaban marcadas siguen sin él.
- Para anular una factura marcada como cobrada, el CRM dice qué hay que cambiar antes.

**Las cuentas**

- El objetivo de cada equipo suma los presupuestos por el día en que se aceptan, no por el día en que se hicieron.
- El informe no cuenta los seguimientos de fichas archivadas ni los presupuestos de contactos borrados.

**La inteligencia artificial**

- El asistente entiende preguntas como «¿Qué clientes están inactivos?» o «Archiva a Marta Ferrer» aunque alguien del equipo se llame igual. Antes contestaba sobre los permisos del equipo.
- Si preguntas por alguien, esa ficha es la primera que mira, aunque tengas cientos.
- Una propuesta ya confirmada deja de ofrecerse, en el asistente y en los informes.
- Si la nota que prepara no cabe, te la enseña para que la recortes, en lugar de perderla.
- Los agentes miran primero lo atrasado y lo de hoy, y dicen cuántas fichas han mirado si no han sido todas. Uno que no pueda guardar su resultado ya no se queda «En curso».
- La revisión del correo no propone como cliente a quien es de tu equipo.

**La web y otros programas**

- Si alguien que ya tiene ficha escribe desde tu web solo con su teléfono, el mensaje va a su ficha. Y si pone un teléfono o una empresa distintos, se ve en el seguimiento.
- Si llegan demasiados mensajes en una hora, a quien escribe no se le borra lo escrito.
- Para que las tildes lleguen bien desde cualquier página, vuelve a copiar el código del formulario en tu web.
- Con más de 100 presupuestos, Claude u otra aplicación conectada sabe que hay más y puede pedirlos.

**Tus datos**

- Si se va la luz mientras restauras una copia, el CRM no arranca con los datos a medias: te dice que la repitas. Antes, en el peor momento, podía arrancar vacío.

**Contactos**

- El historial dice con qué estado se creó cada ficha, también al importar.

## 0.1.0-beta.10

Esta versión no trae nada nuevo: arregla lo que hay, sobre todo para cuando algo va mal.

**Tus datos**

- Si el disco se llena, el CRM lo dice, deja de guardar a tiempo y vuelve solo en cuanto hay sitio. Antes se quedaba dando errores hasta reiniciarlo.
- Si el archivo de los datos se daña, explica qué copia restaurar. Y nunca empieza de cero si ya había datos.
- Si el CRM se queda colgado, se reinicia solo. `pulsepyme estado` ya no dice que todo va bien cuando no contesta, y enseña el sitio que queda en el disco.
- Restaurar una copia que falla a mitad deja todo como estaba.
- Dos toques en «Guardar» ya no crean dos presupuestos, dos seguimientos ni dos conceptos, y «Quitar» dos veces no quita el concepto siguiente.
- Si otra persona cambia los datos de un contacto mientras tú los editas, el CRM avisa y te dice qué ha cambiado, en lugar de pisarlo.
- Deshacer una importación conserva a quien ya os ha escrito por WhatsApp, y su número de ficha no pasa a otra persona. Antes, esa otra persona podía aparecer con mensajes ajenos.

**Facturas**

- Se puede registrar una factura aunque el IVA esté redondeado de otra manera y baile algún céntimo.
- En el archivo de facturas salen el cliente, el NIF, la base y el IVA también de las que se anotaron sin preparar sus datos.
- Una factura marcada como cobrada no se retira por error.
- El correo que se descarga con un presupuesto lo firma tu empresa y va a la dirección actual del contacto.

**Correo, WhatsApp y calendario**

- Un correo programado que se encuentra sin conexión se vuelve a intentar durante una hora. Antes se quedaba sin salir.
- Un correo sin fecha, o con una imposible, entra con la del día en que llega.
- Si el móvil se desconecta mientras sale un WhatsApp, el mensaje queda bien apuntado.
- Una visita con más de un mes de retraso que se mueve en Google Calendar se mueve también en el CRM. Antes desaparecía de Google y aquí se quedaba igual.
- Mover en Google una cita con un texto muy largo ya no lo recorta.

**Accesos**

- Quien puede editar equipos ya no puede ampliar con ello lo que ve.
- Con «Ver como» no se ven la dirección secreta del calendario de esa persona ni su cuenta de Google, y «Salir» te saca a ti, no a ella.
- La dirección del calendario de quien se queda fuera al cambiar «Quién puede entrar» deja de valer.
- Una invitación que se deja a medias se puede retomar con el mismo enlace.

## 0.1.0-beta.9

- En Google Calendar, al abrir una cita se ven la empresa y el teléfono del contacto, además del enlace a su ficha. Lo que hayas apuntado tú en la cita se conserva.
- La casilla para no mandar esos datos a Google se llama «Sin detalles» y dice qué se leerá en el calendario.
- Si apuntas en el móvil «Reunión Ortega», el CRM propone ponerla en la ficha de esa persona. Antes hacía falta el nombre entero.
- El asistente deja a mano los archivos que le has pedido antes, y no solo el último.
- Los Excel llevan el nombre del responsable, además de su cuenta.
- En los avisos a otros programas, lo que acabas de hacer sale enseguida como «en camino», y se dice de qué era lo último que ha llegado.

Google Calendar ya se ha probado con una cuenta real. WhatsApp, todavía no.

## 0.1.0-beta.8

- WhatsApp de la empresa, por la conexión oficial de Meta. Lo que escribe un cliente sale en su ficha y se le contesta desde ahí, con fotos y documentos, y se ve si lo ha leído. Pasadas 24 horas de su último mensaje se empieza con una plantilla. Cada conversación la ve quien lleva a ese contacto. Hace falta un número que no esté en la aplicación del móvil, y los mensajes los cobra Meta.
- Google Calendar, en los dos sentidos. Cada persona conecta el suyo: lo que apunta en el CRM sale allí, y lo que mueve, cambia o borra allí se cambia aquí. El CRM crea su propio calendario y no ve los demás.
- Al exportar se puede elegir de quién son los datos y en qué estado están.
- El asistente prepara el Excel que le pidas, como «los clientes de Marta». A la IA no se le mandan los datos.
- La pantalla de los avisos a otros programas dice que tardan hasta un minuto, y cuántos están en camino.
- Desde un presupuesto aceptado se abre su ficha fiscal con un botón.

WhatsApp y Google Calendar se han probado con servicios simulados, todavía no con cuentas reales. Si los usas y algo no va, abre una incidencia.

## 0.1.0-beta.7

- Antes de añadir la agenda a tu calendario se ve cuántas citas saldrían, y se avisa si iba a salir vacío. A quien no lleva ninguna ficha se le propone ver todas las que ve en la agenda.
- En el nivel sencillo, Ajustes ofrece de entrada «Recibir los mensajes de mi web» y «Ver mis citas en mi calendario».
- Avisos a otros programas: la pantalla dice a qué hora es el próximo intento, una prueba que falla ya no lo retrasa, y la fecha de un aviso es la misma aunque llegue tarde.
- Si alguien vuelve a escribir desde tu web antes de que le contestes, el seguimiento dice que es otro mensaje.
- El código del formulario para pegar en tu web aclara que basta con el correo o el teléfono.

## 0.1.0-beta.6

- La agenda se puede ver en Google Calendar, en Outlook y en el calendario del iPhone y del Mac. Cada persona crea su dirección, elige si salen los nombres y la puede cambiar o quitar. Es solo para mirar.
- Formulario de contacto para tu web: quien lo rellena entra como lead, con un seguimiento para contestarle. Se pone con un enlace o pegando un código, pide aceptar tu política de privacidad y frena el correo basura.
- El CRM avisa a n8n, a Make, a Zapier o a cualquier programa con un webhook: de un contacto nuevo, de un cliente, de un presupuesto aceptado y de una factura registrada o cobrada. Con un botón de prueba, y sin perder ninguno si el otro programa está parado.
- Al pedir la agenda desde Claude u otra aplicación conectada se dan los 100 seguimientos más atrasados y se dice cuántos quedan, en lugar de mandar miles de golpe.

## 0.1.0-beta.5

- Con miles de fichas, las listas largas van por páginas: presupuestos, cobros, contratos, proyectos e informes. Con 10.000 contactos y 3.000 facturas ninguna pantalla tarda más de tres décimas ni pesa más de medio mega.
- El gasto de la IA es el de verdad: lo que dice el proveedor que ha cobrado o, si no lo dice, el texto que ha leído y escrito por su tarifa. Antes, cada petición contaba un céntimo. La pantalla dice qué parte sigue siendo una estimación.
- Sin buzones conectados, ya no se avisa de que falta Python. Si falta al conectar uno, se dice.
- Groq ha retirado Llama 3.3 de sus cuentas normales: ya no se propone.

## 0.1.0-beta.4

- Se puede borrar del todo a un contacto, para cuando alguien pide que borres sus datos. Solo quien tiene el rol de Propietario, escribiendo una palabra para confirmarlo. Si tiene facturas, se quedan ellas y sus datos fiscales. Su correo sale del CRM y no vuelve a entrar.
- Los contactos archivados ya no salen al buscar. Si alguno coincide, se dice y se abre con un toque.
- En la agenda, «Nueva actividad» apunta una llamada o una reunión sin pasar por la ficha.
- La clave de las copias se puede comprobar después de apuntarla: la escribes desde tu papel y te dice si está bien.
- En las facturas, guardar sin haber cambiado nada lo dice, en lugar de volver a Inicio sin más.
- Archivar un proyecto ya no pide marcar una casilla: se puede reactivar.
- Volver a guardar la misma fase, el mismo responsable o los mismos datos no deja un apunte en el historial.
- Al crear un presupuesto, cada botón dice lo que hace: con la tarifa elegida o con lo que has escrito.
- La documentación dice lo que las copias no guardan, qué buzones no van y cómo se actualiza a mano con Compose.

## 0.1.0-beta.3

- Con Docker, `pulsepyme actualizar` ya cambia de versión. En la beta 1 y la beta 2 se volvía a la que tenías, sin perder nada. Para llegar a esta basta con repetir la orden.
- En algunos servidores en hora universal, el instalador seguía sin poner la hora de España.

## 0.1.0-beta.2

- Al dar de alta un contacto puedes decir que ya es cliente. Antes había que cambiarlo después, en su ficha.
- En un presupuesto, el catálogo ya no viene con un servicio elegido: no se crea uno sin querer. Y se dice arriba cómo quitar la palabra «Borrador» del PDF.
- En nivel sencillo, Inicio es más corto y «Primeros pasos» va de tres en tres. Con los datos de ejemplo, explica por qué no cuentan.
- En el móvil, la ayuda de cada pantalla ocupa la mitad.
- Si una pieza no funciona, el aviso dice qué falta en lugar de un código.
- Al importar, las filas que solo se parecen a un registro se pueden decidir todas a la vez.
- La respuesta del cliente se marca también en el propio presupuesto, sin volver a su ficha.
- En la agenda se puede cambiar la fecha de una actividad o cancelarla, y al completarla sigues en la agenda.
- En el móvil, la página de copias ya no se sale de la pantalla. Explica además cuándo se pide la clave.
- En una instalación de prueba, al entrar ya no se anuncia un código que no se va a pedir.
- Lo que hacen las personas de ejemplo ya no sale a tu nombre.
- Al instalar sin un teclado con el que contestar, se para sin instalar nada. Antes avisaba y seguía adelante: podía instalar Docker o Python sin permiso.
- En un servidor puesto en hora universal, las horas salen con la de España. Se cambia con `TZ` en los ajustes.

## 0.1.0-beta.1

La primera versión pública, en pruebas. Hace todo lo que dice aquí abajo, pero la ha usado poca gente: apunta la clave de las copias y guárdalas también fuera del equipo. Falta probarla en Mac, en Windows y en servidores ARM de verdad.

- Clientes, presupuestos, contratos con firma, proyectos, cobros, agenda y catálogo.
- Correo con Gmail, Outlook, Hostinger, IONOS y cualquier buzón IMAP.
- Asistente con el proveedor de IA que elijas, o con un modelo en tu propio equipo.
- Equipo con permisos por apartado, por equipo y por ficha, y gente de fuera.
- Importar desde Excel y CSV, con vista previa y vuelta atrás.
- Tres niveles: sencillo, intermedio y experto.
- Instalación con una sola orden, en un PC o en ARM. El https se pone solo, con dominio o con la IP.
- Copias de seguridad cada noche, cifradas y comprobadas.
