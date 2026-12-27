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

## Conectar otras aplicaciones
<!-- ruta: /crm/ajustes/integraciones | palabras: integraciones, conectar aplicacion, mcp, claude, api, webhook, zapier, make, n8n, whatsapp, google calendar, conector, otros programas, otra herramienta, enlazar, unir -->
**Ajustes → Integraciones** dice qué está conectado, qué se puede conectar y qué está todavía en preparación. Hoy funcionan el correo, la IA, la aplicación del móvil y las conexiones **MCP**, con las que Claude u otra aplicación consulta el CRM y, si lo marcas, también crea o cambia cosas.

Cada conexión MCP tiene su propia clave, que caduca a los 90 días, y solo puede hacer lo que marques, nunca más que la persona que la crea. Google Calendar, WhatsApp, Zapier, Make, n8n y los programas de facturación aparecen como «Próximamente».
