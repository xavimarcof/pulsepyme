# Contactos y oportunidades

## Dar de alta un contacto
<!-- ruta: /crm?new=1 | permiso: leads.crear | palabras: nuevo lead, crear contacto, crear cliente, alta cliente, añadir cliente, dar de alta, nuevo cliente, registrar persona, lead, meter en el sistema, persona interesada, nuevo contacto -->
1. Pulsa «Nuevo lead», arriba del menú.
2. Escribe el nombre. Es lo único obligatorio, pero con el correo y el teléfono el CRM podrá reconocer sus mensajes.
3. En «¿Ya es cliente?», deja «Todavía no» si solo ha preguntado, o elige «Sí».
4. Pulsa «Guardar». Se abre su ficha.

![Nuevo lead](imagenes/nuevo-lead.webp)

Quien todavía no te ha comprado entra como **lead**. Cuando lo haga, cambia la fase en su ficha. No puede haber dos fichas con el mismo correo. Para traer muchas de golpe, usa «Importar y exportar».

> Si tu perfil solo ve sus propias fichas, el correo que escribas queda «pendiente de revisión» hasta que lo apruebe la persona propietaria.

## La ficha, por partes
<!-- ruta: /crm/contactos | palabras: ficha, datos, partes, historial, actividad, notas, nota, apuntar, anotar, fase, datos fiscales, nif, direccion, que informacion hay, informacion del cliente, guardar de cada cliente | pantallas: /crm/f/* | preguntas: ¿Cómo hago un presupuesto?; ¿Cómo apunto una llamada?; ¿Dónde pongo el NIF? -->
La ficha guarda todo lo de una persona: sus datos, sus presupuestos, lo que habéis hablado y lo que queda por hacer. Lo normal es empezar por «Nuevo presupuesto» o por apuntar la próxima llamada en «Seguimiento».

![La ficha de un contacto](imagenes/ficha.webp)

1. **Nombre y fase**, con el correo y el teléfono. «Preguntar sobre esta ficha» abre el asistente centrado en esta persona.
2. **Presupuestos**: los que tiene, y «Nuevo presupuesto».
3. **Seguimiento**: lo pendiente y el formulario para programar.
4. **Datos de contacto**, fase comercial y responsable. El nombre, el correo y el teléfono se corrigen en «Editar contacto».
5. **Datos fiscales y de la ficha**: NIF, dirección, web, origen, etiquetas y observaciones. Se cambian en «Editar datos de la ficha». La factura no los copia: al prepararla tendrás que escribir allí el NIF y el domicilio.
6. **Oportunidades**, con su importe y su probabilidad.

Debajo están el correo de esa persona y la **actividad**: todo lo que ha pasado con ella, con fecha y autor. Para dejar una nota, escríbela en «Añadir nota» y pulsa «Anotar». Las notas son internas: el cliente no las ve.

## Buscar y filtrar contactos
<!-- ruta: /crm/contactos | palabras: buscar cliente, encontrar, encuentro cliente, filtrar, lista de contactos, listado, clientes, leads, archivados, tildes, acentos, buscar por telefono, buscar por nif, no sale al buscar | pantallas: /crm/contactos | preguntas: ¿Cómo añado un cliente?; ¿Cómo traigo mis clientes de un Excel?; ¿Cuándo pasa un contacto a ser cliente? -->
Aquí están todas las personas con las que trabajas: las que ya te han comprado y las que pueden hacerlo. Para añadir a alguien, pulsa «Nuevo lead».

Cada persona tiene su ficha. Arriba se filtran por fase (leads, oportunidades, clientes y archivados) y el buscador encuentra por nombre, empresa, teléfono, correo o NIF. La lista enseña el próximo seguimiento y el importe de los presupuestos abiertos, para ver de un vistazo a quién tienes olvidado.

![La lista de contactos](imagenes/contactos.webp)

No hace falta escribir lo que buscas como está en la ficha:

- **Nombre o empresa:** sin tildes, sin eñes y en minúsculas también vale, y las palabras pueden ir en cualquier orden. Con **garcia talleres** sale Talleres García.
- **Teléfono:** con espacios o sin ellos, y con el prefijo +34 o sin él. Basta con un trozo, desde cuatro cifras seguidas; con menos saldría media lista.
- **NIF:** con guiones o sin ellos, si tu perfil ve los datos fiscales.
- **Correo:** cualquier trozo.

Los archivados no salen al buscar. Si alguno coincide, se dice arriba y con un toque lo ves.

Si escribes varias palabras, tienen que estar todas. Los demás buscadores del CRM (presupuestos, cobros, agenda, proyectos, correo…) funcionan igual.

## Las fases: lead, oportunidad, cliente y archivado
<!-- ruta: /crm/contactos | permiso: contactos.editar o leads.editar | palabras: fase, lead, oportunidad, cliente, archivado, archivar, cambiar fase, duplicado, recuperar contacto, dejar de trabajar con un cliente -->
- **Lead:** alguien nuevo que aún no sabes si comprará.
- **Oportunidad:** hay una venta posible.
- **Cliente:** ya ha comprado.
- **Archivado:** ya no se trabaja con esa persona.

Se cambia en la ficha, en «Fase comercial», con «Cambiar fase». También se puede mover en **Oportunidades**, que es el tablero por fases.

Cuando dejas de trabajar con alguien, **archívalo**: sale de la agenda, del trabajo diario y de las búsquedas, y conserva su historial. Para recuperarlo, búscalo en «Archivados» y cambia la fase otra vez.

## Borrar a un contacto del todo
<!-- ruta: /crm/contactos | palabras: borrar contacto, borrar cliente, eliminar cliente, eliminar contacto, borrar ficha, eliminar ficha, derecho de supresion, derecho al olvido, rgpd, proteccion de datos, borrar datos, borrar sus datos, me pide que le borre -->
Es para quien pide que borres sus datos. Solo puede hacerlo quien tiene el rol de **Propietario**, y **no se puede deshacer**. Si solo has dejado de trabajar con esa persona, archívala.

1. Abre su ficha y, en «Datos de contacto», pulsa «Borrar este contacto».
2. Lee qué se va a borrar y qué se queda.
3. Escribe BORRAR y pulsa «Borrar para siempre».

Se van la ficha, las notas, los seguimientos, los presupuestos, los contratos, los proyectos, sus correos y lo hablado por WhatsApp.

- **Si tiene facturas registradas**, se quedan ellas, con sus cobros y sus datos fiscales, porque hay que guardarlas unos años. Cuántos, pregúntaselo a tu gestoría.
- **Los correos** desaparecen del CRM y no vuelven a entrar, pero en tu buzón (Gmail, Outlook…) siguen: bórralos allí si hace falta. Los que se mandaron a varias personas se quedan.
- **Las copias de seguridad de antes** lo conservan hasta que caducan.
- **Si pidió no recibir más correo**, su dirección se queda en esa lista para respetarlo.

## Quién lleva la ficha y con quién se comparte
<!-- ruta: /crm/contactos | permiso: contactos.asignar | palabras: responsable, asignar, compartir, compañero, companera, pasar cliente, traspasar, ver ficha de otro, no veo la ficha, no encuentro cliente -->
El **responsable** es quien lleva a esa persona. Se cambia en la ficha, en «Responsable», con «Asignar». Si no te sale, tu perfil no lo permite: pídeselo a quien dirige el equipo.

Muchos perfiles comerciales solo ven las fichas que llevan ellos. Por eso, al asignar una ficha a otra persona puedes dejar de verla. Si tenéis que trabajar los dos, usa «Compartir con otras personas»; el CRM avisa si el perfil de esa persona solo le deja ver lo suyo, porque entonces compartir no basta.

¿Buscas a un cliente y no aparece? Lo más probable es que lo lleve otra persona. Prueba también con una sola palabra: si escribes varias, tienen que estar todas.

## Oportunidades: qué ventas hay en marcha
<!-- ruta: /crm/tablero | permiso: oportunidades.crear | palabras: oportunidad, oportunidades, nueva oportunidad, venta, embudo, tablero comercial, pipeline, probabilidad, ganada, perdida, prevision, cierre | pantallas: /crm/tablero | preguntas: ¿Qué es una oportunidad?; ¿Cómo muevo a alguien de fase?; ¿Qué hago si se pierde una venta? -->
De un vistazo, qué ventas tienes en marcha: cada columna es una fase y cada tarjeta, una persona. Cuando una avance, elige su fase nueva en la tarjeta y pulsa «Mover».

Una **oportunidad** es una venta concreta que puede salir. Una persona puede tener varias.

Para crear una, abre la ficha y en «Oportunidades» despliega «Nueva oportunidad»: nombre, importe estimado, probabilidad y fecha prevista de cierre. Pulsa «Añadir oportunidad». La probabilidad, de 0 a 100, es tu propia estimación de que la venta salga: queda anotada junto al importe y no cambia ningún total. Cuando se decida, elige «Ganada» o «Perdida» en «Marcar como…» y pulsa «Actualizar». Ganarla no cambia la fase de la ficha: pásala tú a «Cliente».

![El tablero comercial, por fases](imagenes/tablero-comercial.webp)

El apartado **Oportunidades** del menú es el tablero comercial: cada columna es una fase, y cada tarjeta, una persona. Elige la fase en la tarjeta y pulsa «Mover».
