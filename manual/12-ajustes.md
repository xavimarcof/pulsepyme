# Ajustes

## Qué hay en Ajustes
<!-- ruta: /crm/ajustes | palabras: ajustes, configuracion, configurar, opciones, preferencias, donde se cambia, empresa -->
**Ajustes** reúne lo que se configura una vez. Cada persona ve solo lo que puede tocar.

![Los ajustes](imagenes/ajustes.webp)

- **Empresa:** nombre, datos fiscales y remitente.
- **Equipo y permisos:** personas, roles, sesiones y qué dominios pueden entrar.
- **Objetivo mensual, Catálogo, Importar y exportar.**
- **App y avisos:** instalar el CRM en el móvil y elegir de qué se te avisa. Es de cada persona: si no ves **Ajustes**, está al pulsar tu nombre.
- **Integraciones:** correo, IA y conexiones con otras aplicaciones.
- **Alertas y límites:** avisos de fallos y consumo de la IA.
- **Automatizaciones:** los trabajos en segundo plano, con su última ejecución.

## Los datos de la empresa
<!-- ruta: /crm/ajustes/empresa | permiso: empresa.configurar | palabras: datos de la empresa, nombre de la empresa, razon social, nif empresa, direccion empresa, sitio web, remitente, emisor -->
En **Ajustes → Empresa** se escriben el nombre comercial, que es el que se ve arriba del menú y en los presupuestos; los datos fiscales, que van en presupuestos, contratos y borradores de factura; el sitio web, y el «Correo de la empresa», la dirección desde la que salen las invitaciones y lo que no manda nadie en particular.

Rellénalo antes de hacer el primer presupuesto.

## Automatizaciones
<!-- ruta: /crm/ajustes/automatizaciones | palabras: automatizaciones, servicios, segundo plano, aviso arriba, fallo, monitor, en marcha -->
**Ajustes → Automatizaciones** enseña lo que el programa hace solo: la copia de cada día, la recepción del correo y la conexión con Google. De cada cosa se ve si va bien, cuándo se hizo y cuándo toca.

Si algo falla, a quien administra le sale un aviso arriba en el inicio, y queda en **Alertas y límites**.

## Copias de seguridad
<!-- ruta: /crm/ajustes/copias | palabras: copia de seguridad, copias, backup, respaldo, clave de las copias, descargar copia, guardar fuera, perder datos, disco roto -->
Cada madrugada se hace una **copia cifrada** con clientes, presupuestos, archivos, correo y claves. Están en **Ajustes → Copias de seguridad**, que solo ve quien tiene el rol de Propietario. Desde ahí también puedes hacer una en el momento y descargarla.

Dos cosas dependen de ti:

1. **Apunta la clave de las copias** fuera del servidor: en papel o en un gestor de contraseñas. Sin ella nadie puede abrir una copia, ni siquiera quien hizo el programa. Luego abre «Comprobar la que he apuntado» y escríbela desde tu papel: te dice si está bien.
2. **Descarga una copia de vez en cuando** y guárdala en otro sitio. Las del servidor no sirven de nada si el servidor se estropea.

## Recuperar una copia
<!-- palabras: restaurar, recuperar copia, volver atras, servidor nuevo, otro servidor, pasar a otro servidor, cambiar de servidor, mudar, migrar servidor, he borrado, desastre -->
Se hace en el servidor, no desde la pantalla, porque sustituye **todo** lo que hay por lo que había el día de la copia:

`pulsepyme restaurar /ruta/de/la/copia.age`

Antes de cambiar nada, guarda aparte lo que tenías. En el mismo equipo no te pide la clave, porque la tiene guardada. Para pasarte a otro servidor es lo mismo: instala PulsePyme en el nuevo, lleva allí la última copia, restáurala y escribe la clave cuando te la pida.

## Actualizar el programa
<!-- palabras: actualizar, version nueva, nueva version, actualizacion, update, que version tengo -->
Cuando sale una versión nueva, a quien administra le aparece un aviso arriba en el inicio. En **Ajustes → Automatizaciones** pone cuál tienes y qué cambia. Se instala escribiendo en el servidor:

`pulsepyme actualizar`

Antes hace una copia de seguridad. Si la versión nueva no arranca, vuelve sola a la que tenías.

## Cambiar la dirección del CRM
<!-- palabras: cambiar direccion, dominio, cambiar dominio, url, https, certificado, candado, desde fuera, internet, movil fuera -->
La dirección se elige al instalar y se cambia después en el servidor. Con un dominio que ya apunte a él:

`pulsepyme direccion crm.tuempresa.com`

El certificado, el candado del navegador, se pide y se renueva solo. Al cambiar de dirección, las aplicaciones instaladas en el móvil y los avisos se activan otra vez desde la nueva.

## El formulario de contacto de tu web
<!-- ruta: /crm/ajustes/formulario | permiso: integraciones.configurar | palabras: formulario web, formulario de contacto, pagina web, wordpress, captar leads, leads de la web, incrustar, iframe, codigo para la web, politica de privacidad, correo basura, spam | pantallas: /crm/ajustes/formulario | preguntas: ¿Cómo pongo un formulario en mi web?; ¿Pueden entrar solos los contactos de mi web? -->
Quien te escribe desde tu web entra solo en el CRM: como lead, con un seguimiento para hoy que lleva su mensaje. Si ya tiene ficha con ese correo o, cuando no deja correo, con ese teléfono, el mensaje se apunta en ella y sus datos no cambian. Si escribe un teléfono o una empresa distintos, se dice en el seguimiento.

1. En **Ajustes → Integraciones**, en «Formulario de tu web», pulsa «Configurar».
2. Elige «Quién se encarga» de los que lleguen y pon la dirección de «Tu política de privacidad». Con ella, el formulario pide aceptarla y queda apuntado en la ficha.
3. Pulsa «Crear el formulario» y ponlo en tu web de una de estas formas: el enlace en un botón, el código para que salga dentro de una página, o el otro código, para darle el aspecto de tu web. En WordPress, el código va en un bloque de HTML personalizado.

Si te llega correo basura, pulsa «Cambiar la dirección» y pon la nueva en tu web. Nunca se recogen más de 30 mensajes por hora: a quien escribe después se le dice que pruebe más tarde, sin borrarle el mensaje.

El CRM tiene que estar abierto a internet. Si solo se llega por una red privada, quien visite tu web no podrá enviarlo.

## Avisar a n8n, Make, Zapier u otro programa
<!-- ruta: /crm/ajustes/avisar | permiso: integraciones.configurar | palabras: webhook, zapier, make, n8n, automatizar, automatizacion, flujo, enviar datos a otro programa, hoja de calculo, slack, aviso saliente, conectar con otro programa | pantallas: /crm/ajustes/avisar | preguntas: ¿Se puede conectar con Zapier, Make o n8n?; ¿Cómo mando los contactos nuevos a otro programa? -->
Cuando pasa algo en el CRM se le cuenta a otro programa, y ese hace el resto: apuntarlo en una hoja de cálculo, mandar un mensaje al equipo, lo que tengas montado. Se puede avisar de un contacto nuevo, de alguien que pasa a ser cliente, de un presupuesto aceptado y de una factura registrada o cobrada.

1. En el otro programa, empieza un flujo con un webhook y copia la dirección que te da.
2. En **Ajustes → Integraciones**, en «n8n, Make, Zapier y otros», pulsa «Configurar» y pégala en «Su dirección (webhook)».
3. Marca de qué quieres que se le avise y pulsa «Empezar a avisar».
4. Pulsa «Mandar una prueba». Si dice «Recibido», ya está.

El aviso tarda hasta un minuto. La pantalla dice cuántos están en camino y de qué era el último. Si el otro programa no contesta, se vuelve a intentar durante tres días. De lo que ya había en el CRM, y de una importación grande, no se avisa.

Cada aviso lleva los datos del contacto fuera del CRM. Ponlo solo en programas que uses con permiso para tratar esos datos.

## Conectar el WhatsApp de la empresa
<!-- ruta: /crm/ajustes/whatsapp | permiso: integraciones.configurar | palabras: conectar whatsapp, whatsapp business, api de whatsapp, cloud api, meta, facebook, numero de whatsapp, phone number id, plantillas de whatsapp, precio de whatsapp, cuanto cuesta whatsapp, callback url, verify token | pantallas: /crm/ajustes/whatsapp | preguntas: ¿Se puede conectar WhatsApp?; ¿Vale el número que ya uso en el móvil?; ¿Cuánto cuesta? -->
El CRM usa la conexión oficial de Meta, la de WhatsApp Business. Hace falta un número que **no esté en la aplicación de WhatsApp** del móvil: el que ya se usa allí no vale mientras siga en ella.

1. En **Ajustes → Integraciones**, en «WhatsApp de la empresa», pulsa «Configurar». La pantalla cuenta, paso a paso, lo que hay que hacer antes en Meta: crear la aplicación, añadir el número, sacar la clave de acceso y poner una forma de pago.
2. Copia los dos identificadores, la «Clave de acceso» y la «Clave secreta de la aplicación», y pulsa «Conectar».
3. Si dice «Falta activar el número», elige un PIN de 6 cifras, guárdalo y pulsa «Activar el número».
4. En «Recibir mensajes» están la dirección y la clave que hay que copiar en Meta. Hasta que lo hagas se puede escribir, pero no llega nada.

- **El CRM tiene que estar abierto a internet** para recibir. Por una red privada, como Tailscale, Meta no puede llamar.
- **Meta cobra** las plantillas y, a partir de cierto número al mes, también las respuestas. Los precios están en su web. PulsePyme no cobra nada.
- **Las plantillas** se escriben en el administrador de WhatsApp de Meta. Cuando las aprueba, salen aquí en menos de una hora; con «Comprobar ahora», en el momento.
- **Si algo falla**, como una clave caducada, lo dice arriba en esta pantalla y en la de las conversaciones.
- **«Desconectar»** borra las claves. Lo hablado se queda.

Escribe solo a quien te ha dado permiso, y di en tu política de privacidad que usáis WhatsApp: los mensajes pasan por Meta.

## Conectar otras aplicaciones
<!-- ruta: /crm/ajustes/integraciones | palabras: integraciones, conectar aplicacion, mcp, claude, api, conector, otros programas, otra herramienta, enlazar, unir -->
**Ajustes → Integraciones** dice qué está conectado, qué se puede conectar y qué está todavía en preparación. Hoy funcionan el correo, la IA, la agenda en tu calendario (con Google Calendar, en los dos sentidos), el WhatsApp de la empresa, el formulario de tu web, los avisos a n8n, Make y Zapier, la aplicación del móvil y las conexiones **MCP**, con las que Claude u otra aplicación consulta el CRM y, si lo marcas, también crea o cambia cosas.

Cada conexión MCP tiene su propia clave, que caduca a los 90 días, y solo puede hacer lo que marques, nunca más que la persona que la crea. Traer al CRM las citas de Outlook y los programas de facturación aparecen como «Próximamente».
