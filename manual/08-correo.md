# Correo y WhatsApp

## La bandeja, por partes
<!-- ruta: /crm/buzon | palabras: correo, bandeja, email, buzon, leer correo, carpetas, no leidos, filtros, buscar correo, vistas, atajos, archivar correo, papelera, spam, destacar | pantallas: /crm/buzon | preguntas: ¿Cómo conecto mi correo?; ¿Por qué no me llega un correo?; ¿Cómo programo un correo para mañana? -->
La bandeja junta en una sola pantalla tu correo y el de la empresa, y guarda cada mensaje en la ficha de su cliente. Si todavía está vacía, conecta primero tu correo.

![La bandeja de correo](imagenes/bandeja.webp)

1. **Redactar** un correo nuevo.
2. **Carpetas**: entrada, enviados, borradores, programados, con problemas…
3. **Buzones**: todos juntos o uno solo.
4. **Vistas del CRM**: el correo de tus clientes, lo que espera respuesta, lo que tienes asignado.
5. **Buscar**, también por lo que dice el mensaje, con filtros rápidos y búsqueda avanzada.
6. **La lista**. El color de la izquierda marca lo que está sin leer.

Con el teclado: **J** y **K** para moverte, **E** archiva, **R** responde y **/** busca. Lo que mandes a la papelera se puede recuperar.

## Un correo y su ficha
<!-- ruta: /crm/buzon | palabras: vincular correo, ficha del correo, crear lead desde correo, asignar conversacion, nota interna, categoria, cliente potencial, responder, reenviar, conversacion, convertir correo en lead, convierto un correo, correos con un cliente, de que cliente es, todo su correo -->
![Un correo abierto, con los datos de su ficha](imagenes/mensaje.webp)

1. **Responder** y reenviar, dentro de la misma conversación.
2. **La ficha** de quien escribe, si su dirección coincide exactamente con la de un contacto. Si no hay ficha, desde aquí se crea un lead o se vincula a una que ya exista.
3. **Los tres puntos** guardan el resto: asignar la conversación a alguien del equipo que vea esa bandeja (lo que llegue después será también suyo), cambiar la categoría, marcarla como spam…

En la columna de la ficha también puedes dejar una **nota interna**, que solo ve el equipo y sale al abrir la conversación. Las categorías con borde de puntos son una sugerencia del CRM.

## Escribir y enviar un correo
<!-- ruta: /crm/buzon/redactar | permiso: correo.enviar | palabras: escribir correo, redactar, enviar correo, adjuntar, adjunto, archivo, borrador, cc, cco, copia, firma, deshacer envio, tamaño, mandar un correo, escribir a un cliente, desde el crm -->
1. Pulsa «Redactar» en la bandeja o «Escribir correo» en una ficha.
2. Mira en «De» desde qué dirección sale.
3. Rellena el destinatario, el asunto y el mensaje. El borrador se guarda solo.
4. Si hace falta, adjunta archivos: hasta 15 MB en total, salvo que la empresa lo haya cambiado.
5. Pulsa «Enviar».

![El redactor](imagenes/redactar.webp)

Si la empresa lo tiene configurado, durante unos segundos podrás **deshacer** el envío. Tu firma se cambia en **Ajustes → Correo**, abajo, en «Mis preferencias de correo». Si no te sale, pídeselo a quien administra.

> «Cancelar» conserva el borrador. «Descartar» lo borra.

## Programar un correo para más tarde
<!-- ruta: /crm/buzon/redactar | permiso: correo_programado.crear | palabras: programar correo, enviar mas tarde, envio programado, cancelar programado, fecha de envio, que salga mañana, que salga el lunes, a primera hora -->
En el redactor, abre «Programar», elige el día y la hora y pulsa «Programar envío». Los programados están en la carpeta del mismo nombre; mientras no salgan, «Cancelar envío» los para: el correo vuelve a ser un borrador y se abre, para que lo cambies, lo envíes o lo descartes.

## Si un correo no llega: rebotado o no enviado
<!-- ruta: /crm/buzon/salida | palabras: rebotado, rebote, no llega, no ha llegado, no enviado, devuelto, error al enviar, con problemas, corregir y reenviar, direccion no existe, por comprobar, retrasado, no sale, no se ha entregado, no entregado, no recibe -->
El CRM te avisa en el inicio y en la carpeta **Con problemas**, y te dice a quién no le ha llegado y por qué.

- **Rebotado:** salió, pero el servidor del destinatario lo ha devuelto. Lo normal es que la dirección esté mal o que el buzón esté lleno.
- **No enviado:** no llegó a salir.
- **Sin conexión:** no se ha podido llegar al servidor de correo. Se vuelve a intentar solo durante una hora. No hay que hacer nada.
- **Retrasado:** el servidor lo sigue intentando. No hay que hacer nada.
- **Por comprobar:** no se sabe si salió. Pulsa «Comprobar ahora» o míralo en los enviados de tu correo antes de repetirlo, para no mandarlo dos veces.

![Un correo rebotado, en la bandeja de salida](imagenes/rebotado.webp)

Pulsa «Corregir y reenviar»: se abre el mismo correo con el cursor en la dirección que falla. Corrígela y envíalo. Si la dirección era la de una ficha, puedes guardar la buena ahí mismo. Con «Ya lo sé» quitas el aviso sin reenviar.

Si la dirección está bien y el buzón estaba lleno, el botón es «Volver a enviar»: espera un poco antes de usarlo.

## No me llega el correo al CRM
<!-- ruta: /crm/ajustes/correo | palabras: no recibo correo, no llegan correos, no entra correo, sincronizar, sincronizacion, actualizar correo, frecuencia, manual, cada 15 minutos, tarda, buzon sin conexion, volver a conectar, me escriben y no lo veo, me escribio y no aparece, no aparece el correo -->
El correo no entra al instante: cada buzón se sincroniza cada cierto tiempo, según su configuración. Debajo de las carpetas pone cuándo fue la última vez, con un botón para hacerlo ahora.

- Si el buzón está en «Solo manual», no entra nada hasta que alguien pulsa «Sincronizar ahora». Se cambia en **Ajustes → Correo → Configurar**, en «Frecuencia».
- Si aparece un aviso de que una cuenta no recibe ni envía, el proveedor ha rechazado la contraseña o el permiso: quien administra tiene que pulsar «Volver a conectar».
- Si no ves un buzón, falta que te den acceso a él o que tu perfil incluya la bandeja.

## Conectar un buzón
<!-- ruta: /crm/ajustes/correo/conectar | permiso: correo_cuentas.configurar | palabras: conectar buzon, añadir cuenta, conectar correo, gmail, outlook, hostinger, imap, pop3, contraseña de aplicacion, añadir buzon, configurar correo, quitar buzon, desconectar, mi cuenta de correo, correo de la empresa -->
En **Ajustes → Correo**, pulsa «Conectar un buzón». Son seis pasos: proveedor, dirección, acceso, comprobación, personalización y resumen. La comprobación no envía nada.

**Con qué se entra**, según el proveedor:

- **Casi todos** (Hostinger, IONOS, OVHcloud, el correo de tu propio dominio…): la dirección y la contraseña del buzón. Los servidores se rellenan solos.
- **Gmail y Google Workspace:** una **contraseña de aplicación**, que se crea en tu cuenta de Google. El asistente te enseña dónde. Si la empresa ha registrado su aplicación en **Ajustes → Integraciones → Google**, sale además un botón para entrar sin contraseña.
- **Outlook y Microsoft 365:** solo desde la página de Microsoft, y antes hay que registrar la aplicación de la empresa en **Ajustes → Integraciones → Microsoft**. Se hace una vez y ahí están los pasos.

En la personalización se decide lo importante: si el buzón es **compartido**, y con quién, o **personal**; cada cuánto se sincroniza, y desde cuándo se descarga el correo antiguo.

Un buzón personal solo lo ve su titular. Ni quien administra el CRM puede leerlo, salvo que el titular lo delegue.

Los presupuestos y las invitaciones que no manda nadie en particular salen del «Correo de la empresa», que se elige en **Ajustes → Empresa** entre los buzones compartidos.

Para quitarlo, entra en su configuración y pulsa «Desconectar la cuenta…». Podrás conservar lo descargado o eliminarlo del CRM, y eso ya no tiene vuelta atrás. Los mensajes de un buzón personal solo los puede eliminar su titular.

## Que la IA revise lo que llega
<!-- ruta: /crm/ajustes/correo | permiso: correo_cuentas.configurar | palabras: revisar correo con ia, revision del correo, ia lee el correo, clasificar con ia, activar ia correo, autorizar ia, resumen del correo, potencial cliente, esperan correos -->
Viene apagado. Para encenderlo hacen falta dos permisos, porque el contenido de los correos se envía a tu proveedor de IA:

1. En **Ajustes → Correo**, en «Empresa», marca «Permitir la IA sobre el correo». Si el buzón es de Gmail, marca también la autorización de abajo.
2. En la cuenta, pulsa «Configurar» y marca la IA y «Revisar lo que llegue».

Desde ese momento, la IA lee cada correo nuevo de ese buzón, dice qué es y lo resume. Si es una consulta comercial, crea la ficha de quien escribe, si no la tenía, y deja una propuesta en **Por revisar**. No contesta, no envía y no mueve nada.

No lee lo que llegó antes de encenderlo, ni los avisos automáticos, ni los boletines, ni lo que escribe alguien de tu equipo u otro de vuestros buzones, ni los buzones personales. Si la IA no contesta o se acaba el límite del día, los correos entran igual y esperan su turno: en la configuración de la cuenta dice cuántos.

## Reglas para clasificar el correo
<!-- ruta: /crm/ajustes/correo/reglas | permiso: correo_reglas.configurar | palabras: reglas, clasificar, etiquetas, categoria automatica, filtro automatico, ordenar correo, remitente, colocar solos, carpeta -->
En **Ajustes → Correo → Reglas de clasificación** se dice, por ejemplo, que todo lo que lleve «factura» en el asunto es una factura recibida. Se aplican en orden y gana la primera.

Las reglas solo ponen una categoría o una etiqueta. De entrada la sugieren, con borde de puntos; con «Regla autorizada» la ponen directamente. No mueven, no responden y no crean clientes.

## Escribirse con un cliente por WhatsApp
<!-- ruta: /crm/whatsapp | permiso: whatsapp.ver | palabras: whatsapp, wasap, wassap, guasap, mensaje de whatsapp, contestar whatsapp, mandar un whatsapp, conversacion, chat con el cliente, foto por whatsapp, 24 horas, plantilla de whatsapp | pantallas: /crm/whatsapp | preguntas: ¿Cómo mando un WhatsApp a un cliente?; ¿Por qué no me deja escribirle?; ¿Quién ve las conversaciones? -->
Lo que los clientes escriben al WhatsApp de la empresa llega a **WhatsApp**, en el menú, y sale también en su ficha. Se contesta desde aquí, y cada conversación la ve quien lleva a ese contacto.

![Una conversación de WhatsApp](imagenes/whatsapp.webp)

- **Contestar:** abre la conversación, escribe y pulsa el botón de enviar. Debajo de «Mandar un archivo» puedes mandar una foto, un PDF, un documento de Office, un audio o un vídeo, de hasta 16 MB.
- **Escribir tú primero:** en la ficha, pulsa «Escribirle por WhatsApp». Hace falta que tenga puesto el teléfono. Si lo cambias y ya hablabais en el de antes, la ficha te deja elegir.
- **Las 24 horas:** WhatsApp deja escribir lo que quieras durante las 24 horas que siguen al último mensaje del cliente. Pasadas, o si todavía no te ha escrito, hay que empezar con una **plantilla**: un texto que Meta ha aprobado antes. Elige una, rellena los huecos y pulsa «Enviar». En cuanto conteste, vuelves a escribir con libertad.
- **¿Le ha llegado?** Cada mensaje dice «Enviado», «Entregado» o «Leído». Si pone «No ha llegado», dice por qué y se puede repetir con «Volver a intentarlo». Si pone «No se sabe si ha llegado», pregúntale antes de repetirlo.

Si escribe alguien que no está en el CRM, la conversación la ve solo quien lleva las de toda la empresa. Pulsa «Crear su ficha» o busca la que ya tiene y elige «Es esta persona».

A quien ha pedido no recibir publicidad no se le ofrecen las plantillas de publicidad.
