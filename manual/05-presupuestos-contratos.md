# Presupuestos y contratos

## Hacer un presupuesto
<!-- ruta: /crm/contactos | permiso: presupuestos.crear | palabras: hacer presupuesto, crear presupuesto, nuevo presupuesto, preparar oferta, cotizacion, propuesta, borrador, catalogo, precio, unidades, iva -->
1. Abre la ficha del cliente y, en «Presupuestos», despliega «Nuevo presupuesto».
2. Elige una tarifa **del catálogo** y las unidades. Si no está en el catálogo, rellena **«O escríbelo tú»** con su precio sin IVA y su tipo de IVA.
3. Pulsa «Usar esta tarifa» si la has elegido del catálogo, o «Crear borrador» si la has escrito tú. Se abre el presupuesto con su número, que ya no cambia.

![Nuevo presupuesto, desde la ficha](imagenes/presupuesto-nuevo.webp)

4. «Añadir línea» suma más conceptos, hasta 50. Para corregir uno, quítalo y añádelo de nuevo.
5. En «Condiciones y validez» pon hasta cuándo vale, en cuántos días quieres revisar la respuesta y las condiciones. Pulsa «Guardar condiciones».
6. Revísalo con «Descargar PDF». Pone «Borrador» hasta que lo envíes.

![El borrador de un presupuesto](imagenes/presupuesto-borrador.webp)

> Revisa antes el nombre y el correo de la ficha: el presupuesto se queda con los que había al crearlo.

## Enviar un presupuesto al cliente
<!-- ruta: /crm/documentos | permiso: presupuestos.aprobar | palabras: enviar presupuesto, mandar presupuesto, mandar al cliente, adjuntar presupuesto, pdf, correo, marcar enviado, estado enviado, volver a enviar presupuesto, reenviar presupuesto -->
1. Abre el presupuesto y pulsa «Enviar al cliente». El botón también está en la ficha.
2. Repasa el correo: ya lleva el destinatario, el asunto, el texto y el PDF adjunto. Puedes cambiarlo todo menos el PDF, que se abre con «Ver el PDF ↗».
3. Si tienes varias cuentas, mira en «De» desde cuál sale.
4. Pulsa «Enviar presupuesto».

Con eso el correo sale, el presupuesto queda como **Enviado** y ya no se puede cambiar. Se crea el seguimiento «Revisar respuesta a P-…» para dentro de 7 días, o los que hayas puesto; si caduca antes, para ese día. Si falta algo, no se envía ni se marca nada: se te dice el motivo y conservas lo escrito.

**Para mandarlo otra vez**, pulsa «Volver a enviar» en el presupuesto. No cambia su estado ni crea otro seguimiento.

> Hace falta que tu perfil te deje enviar correos y también aprobar, descargar y ver los importes de los presupuestos.

## Si el correo del presupuesto no sale, o lo envías por tu cuenta
<!-- ruta: /crm/documentos | permiso: presupuestos.aprobar | palabras: presupuesto rebotado, no le ha llegado el presupuesto, no le llega el presupuesto, presupuesto no enviado, deshacer el envio del presupuesto, marcar enviado sin correo, marcar a mano, otro programa de correo, outlook, whatsapp, en mano, no sale el boton enviar al cliente, conectar cuenta -->
Cómo le ha ido al correo se ve en el propio presupuesto. Si hay un problema, también en la ficha.

- **Rebotado:** no ha llegado. Pulsa «Corregir y reenviar» y arregla la dirección. El presupuesto sigue como enviado.
- **No enviado:** no llegó a salir. Con «Corregir y enviar» lo terminas.
- **Si pulsas «Deshacer» a tiempo**, el correo vuelve a tus borradores y el presupuesto vuelve a estar en borrador, sin su seguimiento.

**Con otro programa de correo, o en mano.** Al final del presupuesto, abre «Enviarlo con otro programa de correo». Pulsa «Marcar P-… como enviado» y, después, «Descargar PDF». Márcalo antes de mandarlo: mientras es borrador, el PDF lleva esa palabra. Marcarlo no manda ningún correo.

Si en lugar del botón pone que falta una cuenta, conecta la tuya o pide a quien administra que te deje usar una compartida.

## Aceptado, rechazado y cómo corregirlo
<!-- ruta: /crm/documentos | permiso: presupuestos.aprobar | palabras: aceptar presupuesto, aceptado, rechazado, estado, corregir presupuesto, cambiar presupuesto, modificar presupuesto, editar presupuesto, equivocado, error, cerrado, no me deja, caducado, borrar presupuesto, ha dicho que si, dice que si, dice que no, marcar, ha aceptado, cambiar las condiciones, rehacer, ya lo envie -->
Un presupuesto pasa por estos estados: **Borrador → Enviado → Aceptado o Rechazado**. Al enviarlo se marca solo; lo demás lo marcas tú, en el presupuesto o en la ficha: en «Marcar P-… como…», elige y pulsa «Actualizar». No se puede volver atrás, salvo que deshagas el envío a tiempo.

- **Mientras es borrador** puedes cambiar los conceptos, la validez y las condiciones.
- **Desde que está enviado, no se puede modificar**, porque el cliente ya tiene ese documento. Si hay que cambiar algo, crea un presupuesto nuevo con lo correcto, envíalo y marca el anterior como rechazado.
- **Si la validez ha pasado**, actualiza la fecha del borrador antes de enviarlo.

Al marcarlo como **Aceptado** aparece su proyecto, se puede preparar el contrato y pasa a «Aceptado por facturar».

## La lista de presupuestos
<!-- ruta: /crm/documentos | palabras: lista de presupuestos, todos los presupuestos, buscar presupuesto, descargar presupuesto, documentos, sin firma, con saldo pendiente, exportar presupuestos, ver todas las ofertas | pantallas: /crm/documentos | preguntas: ¿Cómo hago un presupuesto?; ¿Cómo envío un presupuesto?; ¿Qué hago cuando me lo aceptan? -->
Aquí están todos tus presupuestos y en qué ha quedado cada uno. Para hacer uno nuevo, abre la ficha de la persona y pulsa «Nuevo presupuesto».

Cada uno lleva al lado su PDF, su contrato, su proyecto y su factura. Arriba se buscan por el cliente, el número o el concepto, y se filtran por enviados, aceptados, sin firma, firmados o con saldo pendiente.

![Todos los presupuestos con sus documentos](imagenes/documentos.webp)

## El catálogo y las tarifas
<!-- ruta: /crm/catalogo | palabras: catalogo, tarifas, producto, servicio, precio, crear producto, cambiar precio, subir precios, archivar producto, iva | pantallas: /crm/catalogo | preguntas: ¿Cómo añado un producto?; ¿Cómo subo un precio?; ¿Qué IVA pongo? -->
El **catálogo** guarda lo que vendéis, con su precio, para no escribirlo en cada presupuesto. Empieza por «Nuevo producto o servicio».

El precio se escribe sin IVA, y el tipo de IVA aparte. Se cambia con «Editar tarifa».

Cambiar un precio **no toca los presupuestos ya hechos**: solo cuenta para los conceptos que añadas desde ese momento. Una tarifa que ya no usáis se archiva y se puede reactivar.

Quien vende suele encontrarlo en el menú como «Tarifas», sin poder cambiarlas.

## Preparar un contrato
<!-- ruta: /crm/contratos | permiso: contratos.crear | palabras: contrato, hacer contrato, preparar contrato, clausulas, texto del contrato, version, cambiar contrato, sin firmar, documento del acuerdo, redactar acuerdo | pantallas: /crm/contratos | preguntas: ¿Cómo hago un contrato?; ¿Cómo lo firma el cliente? -->
Los contratos salen de los presupuestos aceptados: eliges uno, escribes las condiciones y tu cliente lo firma.

1. Entra en **Contratos** y, en «Por preparar», pulsa «Preparar contrato».
2. Escribe las partes, el alcance, los plazos y las cláusulas, y pulsa «Guardar versión del contrato».
3. Descarga el PDF para revisarlo.

Mientras no esté firmado puedes guardar versiones nuevas; se conservan las diez anteriores. Una vez firmado, ya no se puede cambiar.

![Los contratos, por estado](imagenes/contratos.webp)

## Firmar un contrato
<!-- ruta: /crm/contratos | permiso: contratos.aprobar | palabras: firmar, firma, firma remota, firma a distancia, firma digital, codigo de firma, firma presencial, enlace de firma, caduca, firmado -->
En **Contratos**, busca «Pendientes de firma» y pulsa el nombre del cliente: se abre el presupuesto, con el contrato al final.

**Con el cliente delante.** Que lea el contrato en la pantalla. Escribe su nombre completo, marca la casilla de aceptación y pulsa «Registrar aceptación presencial».

**A distancia**, si tu empresa tiene la firma remota activada y tu perfil la incluye:

1. En el contrato, abre «Firma remota» y pulsa «Generar código y anular el anterior».
2. Pasa al cliente la dirección que aparece y, por otro medio, el código. El CRM no los manda por ti y solo los enseña una vez.
3. El cliente escribe el código, lee el contrato y lo firma con su nombre.

El código caduca a las 48 horas, y también si guardas otra versión del contrato o se reinicia el CRM. Si deja de valer, genera otro.

> Esta firma deja constancia del nombre, la fecha y la versión exacta que se aceptó. No es un certificado digital ni comprueba la identidad de quien firma.
