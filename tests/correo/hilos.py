"""Conversaciones ficticias de los buzones simulados (empresa «Estudio Demo»).

Cada conversación se escribe una sola vez y aparece en todos los buzones simulados que
participan (enviados de quien escribe, bandeja de quien recibe) con cabeceras coherentes.
"""
import adjuntos as adj
from gente import *  # noqa: F401,F403
from mundo import como, dia_semana, dia_texto

PDF, PNG, JPG, WEBP = "application/pdf", "image/png", "image/jpeg", "image/webp"
DOCX = "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
XLSX = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"


def A(nombre, mime, datos, cid="", inline=False):
    return {"name": nombre, "mime": mime, "data": datos, "cid": cid, "inline": inline}


def presupuesto_pdf(numero, cliente, lineas):
    total = sum(v for _, v in lineas)
    f = lambda v: f"{v:,.2f}".replace(",", "#").replace(".", ",").replace("#", ".") + " EUR"
    cuerpo = ["Estudio Demo S.L. · Calle de la Prueba 1, 28001 Madrid", "Documento ficticio de demostración.", "", f"Cliente: {cliente}", ""]
    cuerpo += [f"{t} .......... {f(v)}" for t, v in lineas]
    cuerpo += ["", f"Base imponible: {f(total)}", f"IVA 21 %: {f(total * 0.21)}", f"Total: {f(total * 1.21)}", "", "Validez de la oferta: 30 días.", "Forma de pago: 50 % a la aceptación y 50 % a la entrega."]
    return A(f"Presupuesto-{numero}.pdf", PDF, adj.pdf(f"Presupuesto {numero}", cuerpo))


def sembrar(m):
    HC, HJ, HI = como(HOLA, CARLOS), como(HOLA, JAVI), como(HOLA, INES)
    VL, VC, VK = como(VENTAS, LAURA, B_VENTAS["n"]), como(VENTAS, CARLA, B_VENTAS["n"]), como(VENTAS, CARLOS, B_VENTAS["n"])
    AF, AB, AG = como(ADMIN, FEDE, B_ADMIN["n"]), como(ADMIN, BRUNO, B_ADMIN["n"]), como(ADMIN, GEMA, B_ADMIN["n"])
    h = m.hilo

    # ------------------------------------------------------------------ hola@
    # Conversación larga (12 mensajes): puesta en marcha de la web de la clínica.
    h("Nueva web de la clínica: contenidos y calendario", [
        (MARTA, "24d 09:41", """Buenos días:

Ahora que ya está firmado el presupuesto de la página web y del mantenimiento, me gustaría que concretáramos los siguientes pasos. En la clínica cerramos unos días por vacaciones a final de mes y querría dejar encaminado todo lo que dependa de nosotras antes de irnos.

¿Qué necesitáis exactamente por nuestra parte y para cuándo? Tengo fotos de las instalaciones, pero son de hace tres años y no sé si servirán.

Gracias de antemano.""", {"cc": []}),
        (HC, "24d 11:20", """Hola, Marta:

Gracias por escribir tan rápido. Te resumo lo que necesitamos para arrancar:

- Textos de presentación de la clínica y del equipo (con media página por persona es suficiente).
- Lista de tratamientos con una descripción breve de cada uno.
- Logotipo en buena calidad, a ser posible en formato vectorial.
- Horario, teléfono y dirección tal como queréis que aparezcan.

Sobre las fotos: enviádnoslas y las valoramos. Si no dan la talla, podemos organizar una sesión con el fotógrafo con el que trabajamos habitualmente; es media mañana y el resultado se nota mucho.

En cuanto al calendario, nuestra propuesta es tener la arquitectura y los contenidos cerrados en dos semanas, el diseño de la página de inicio la semana siguiente y la maquetación completa tres semanas después. Pongo en copia mi dirección directa por si necesitas localizarme."""),
        (MARTA, "23d 16:05", """Perfecto, Carlos. Te adjunto el logotipo y el documento con los textos que usamos en el folleto; decidme si sirve como base o hay que reescribirlo.

Las fotos pesan mucho, os las paso mañana por otra vía.

Una duda: mi socia pregunta si la web permitirá pedir cita directamente o solo mostrar el teléfono.""", {"adj": [A("logotipo-clinica-sonrisa.png", PNG, adj.png(64, 40, (14, 116, 144))), A("Textos folleto clínica.docx", DOCX, adj.docx(["Clínica Dental Sonrisa", "Más de quince años cuidando la salud bucodental de nuestros pacientes.", "Tratamientos: odontología general, ortodoncia invisible, implantes, estética dental y odontopediatría.", "Texto ficticio de demostración."]))]}),
        (HC, "23d 17:48", """Recibido todo, gracias.

Los textos del folleto sirven como punto de partida: los adaptaremos al tono de la web y os los devolvemos para que los validéis.

Sobre las citas: en el presupuesto firmado la web incluye un formulario de solicitud de cita (os llega un correo y confirmáis vosotras). La reserva directa en la agenda, con elección de hora, es un módulo aparte; si os interesa os preparo una ampliación sin compromiso. Muchos centros empiezan con el formulario y dan el salto a los pocos meses."""),
        (MARTA, "21d 10:12", """Buenos días:

De momento nos quedamos con el formulario, pero pásame igualmente el precio de la reserva directa para comentarlo con mi socia.

He hablado con el equipo y preferimos hacer la sesión de fotos nueva. ¿Qué días tiene libres el fotógrafo? Por las tardes hay menos pacientes."""),
        (HC, "21d 12:30", """Hola, Marta:

Te adjunto la ampliación con el módulo de reserva directa: son 650 € + IVA, con recordatorios automáticos por correo incluidos. No corre prisa, la oferta es válida durante 30 días.

Para la sesión, Álex puede el martes o el jueves de la semana que viene a partir de las 16:00. Dime cuál os encaja y lo confirmo con él.""", {"adj": [presupuesto_pdf("P-0001-002", "Clínica Dental Sonrisa", [("Módulo de reserva de citas en línea", 650.0)])]}),
        (MARTA, "20d 18:22", "El jueves a las 16:30 nos va bien. Estaremos mi socia y yo, y dos higienistas.", {"movil": True}),
        (HC, "17d 09:15", """Buenos días, Marta:

Confirmado con Álex: jueves a las 16:30 en la clínica. Llevará un foco pequeño y un fondo; calculad hora y media en total.

Mientras tanto hemos avanzado con la estructura. Os propongo estas secciones:

- Inicio
- La clínica (instalaciones y equipo)
- Tratamientos (una página por tratamiento)
- Primera visita
- Opiniones
- Contacto y cómo llegar

¿Echáis algo en falta?"""),
        (MARTA, "16d 13:40", """Nos parece bien la estructura. Añadiría un apartado de financiación dentro de «Primera visita», porque es lo que más nos preguntan por teléfono.

Y otra cosa: ¿podríamos tener también la web en inglés más adelante? Tenemos bastantes pacientes extranjeros."""),
        (HC, "16d 15:02", """Anotado lo de la financiación; lo incluimos en «Primera visita» con un bloque destacado.

Lo del inglés es posible y la web quedará preparada para añadir idiomas. Cuando llegue el momento lo presupuestamos aparte: depende sobre todo de quién traduzca los textos."""),
        (MARTA, "3d 11:27", """Hola, Carlos:

Hemos visto el diseño de la página de inicio que nos enseñó Inés y nos ha gustado mucho. Solo dos cambios: el teléfono más grande en la cabecera y que la foto principal sea la de la recepción, no la del gabinete.

¿Mantenemos la fecha de publicación que comentamos?""", {"destacado": True}),
        (HC, "2d 09:50", """Buenos días, Marta:

Me alegro de que os haya gustado. Los dos cambios están hechos; te adjunto una captura para que lo veáis.

La fecha se mantiene: publicaremos en cuanto validéis los textos de tratamientos, que os enviamos esta semana. Si todo va bien, la web estará en línea antes de que volváis de vacaciones.""", {"adj": [A("inicio-v2.jpg", JPG, adj.jpg(48, 32))]}),
    ], para=[B_HOLA], cc=[CARLOS])

    # Incidencia urgente: la web no carga (5 mensajes, el último sin leer).
    h("URGENTE: la web no carga", [
        (SERGIO, "0d 08:02", "Buenos días. Desde anoche la web de la empresa no carga, sale una página en blanco con un error. Tengo anuncios en marcha y estoy perdiendo llamadas. ¿Podéis mirarlo ya, por favor?", {"movil": "Enviado desde mi iPhone", "destacado": True}),
        (HJ, "0d 08:19", """Buenos días, Sergio:

Acabo de comprobarlo y, efectivamente, el servidor devuelve un error 500. Lo he pasado al equipo técnico con prioridad máxima y ya están en ello. Te escribo en cuanto tenga novedades, como muy tarde en media hora."""),
        (HJ, "0d 08:47", """Sergio, ya tenemos la causa: una actualización automática de un complemento del formulario de presupuestos ha fallado a medias durante la noche. Hemos restaurado la copia de seguridad de ayer por la tarde y la web vuelve a cargar con normalidad.

¿Puedes confirmarme que la ves bien desde tu móvil? Conviene que recargues la página un par de veces."""),
        (SERGIO, "0d 09:05", "Ya carga. Gracias por la rapidez. ¿Se ha perdido algún presupuesto de los que entraron ayer por la noche?", {"movil": "Enviado desde mi iPhone"}),
        (SERGIO, "25m", "Otra cosa: me acaba de llamar un cliente diciendo que el formulario le da error al enviar. ¿Lo podéis revisar también? Es lo que más uso.", {"movil": "Enviado desde mi iPhone", "noleido": True}),
    ], para=[B_HOLA])

    # Dos conversaciones distintas con el mismo asunto exacto: no deben agruparse por asunto.
    h("Presupuesto", [
        (CARMEN, "6d 12:14", """Hola:

Soy Carmen, de la Floristería Ortiz. Hablamos por teléfono la semana pasada. Quería que me pasarais un presupuesto para poder vender ramos por internet con entrega en el día, al menos en la ciudad.

No tengo web ahora mismo, solo las redes sociales.

Gracias."""),
        (HC, "6d 16:40", """Hola, Carmen:

Encantado de saludarte de nuevo. Para una floristería con entrega en el día solemos recomendar una tienda online sencilla, con un catálogo corto de ramos por ocasión, selección de fecha y franja de entrega, y pago con tarjeta o desde el móvil.

Antes de enviarte cifras necesitaría saber tres cosas:

- Cuántos productos querrías tener al principio (aproximadamente).
- Si repartís vosotros o con mensajería.
- Si necesitas que hagamos también las fotografías.

Con eso te preparo una propuesta cerrada en un par de días."""),
    ], para=[B_HOLA])
    h("Presupuesto", [
        (INIGO, "2d 07:35", """Buenas:

Tengo una panadería con dos tiendas y queremos que los clientes puedan encargar por internet roscones, tartas y pan especial para recoger en tienda. ¿Cuánto costaría algo así? Lo necesitaríamos funcionando antes de Reyes, si es posible.

Un saludo,
Íñigo""", {"sin_firma": True, "solo_texto": True}),
        (HJ, "2d 09:10", """Buenos días, Íñigo:

Gracias por escribirnos. Lo que planteas es un sistema de encargos con recogida en tienda, y es justo el tipo de proyecto que hacemos. Antes de Reyes el plazo es muy ajustado, pero podemos estudiar una primera versión con los productos de la campaña y ampliarla después.

¿Te va bien que te llame mi compañera Laura hoy o mañana para concretar? Dime a qué hora te pillamos mejor; imagino que por la mañana estarás en el obrador."""),
        (INIGO, "1d 14:52", "Mejor por la tarde, a partir de las 17:00. El teléfono es el 600 100 201. Gracias.", {"movil": "Enviado desde mi móvil", "noleido": True}),
    ], para=[B_HOLA])

    # Duda sobre una factura (hola@ + administracion@).
    h("Duda sobre la factura F-2026-014", [
        (MARTA, "9d 10:03", """Buenos días:

He recibido la factura F-2026-014 y hay algo que no me cuadra: aparece el total del proyecto, pero nosotras acordamos pagar el 50 % a la aceptación y el resto a la entrega. ¿Es correcto que se facture todo ahora?

Además, en el concepto pone «Mantenimiento mensual × 12» y entendía que el mantenimiento empezaba a contar cuando se publicara la web.

Quedo a la espera, gracias.""", {"cc": []}),
        (HJ, "9d 10:31", """Hola, Marta:

Gracias por avisar. Pongo en copia a mis compañeros de administración para que lo revisen y te contesten hoy mismo con el detalle.""", {"para": [MARTA], "cc": [B_ADMIN]}),
        (AF, "9d 13:15", """Buenos días, Marta:

Soy Fede, de administración. He revisado la factura y tienes razón en las dos cosas:

- La factura recoge el importe total, pero el vencimiento está dividido en dos plazos. El primero (1.161,60 €) ya nos consta como recibido; el segundo no vence hasta la entrega.
- El mantenimiento no debería figurar todavía. Ha sido un error nuestro al emitirla.

Vamos a anular esa factura y a emitir una rectificativa solo con la página web. El mantenimiento se facturará mes a mes desde la publicación. Te la envío mañana a primera hora.

Disculpa las molestias.""", {"para": [MARTA], "cc": [B_HOLA]}),
        (MARTA, "8d 09:20", "Aclarado, muchas gracias a los dos. Espero entonces la rectificativa.", {"para": [B_ADMIN], "cc": [B_HOLA]}),
    ], para=[B_HOLA])

    # Carta digital y reservas: reunión (Andrés escribe siempre desde el móvil).
    h("Carta digital y reservas", [
        (ANDRES, "5d 23:48", "Hola. Vi el presupuesto de la carta digital. Me interesa pero quiero que las reservas me lleguen también por WhatsApp, no solo por correo. Se puede? Y los alérgenos tienen que salir en cada plato.", {"movil": "Enviado desde mi iPhone"}),
        (HC, "4d 09:30", """Buenos días, Andrés:

Sí a las dos cosas. Los alérgenos van incluidos: cada plato lleva sus iconos y el cliente puede filtrar la carta. El aviso de reservas por WhatsApp se puede añadir; tiene un pequeño coste mensual de la plataforma de mensajería (unos 15 € según el volumen), que no depende de nosotros.

¿Te parece que lo veamos en persona? Puedo pasarme por el restaurante cualquier día de esta semana a media tarde, antes del servicio de cenas, y te enseño cómo quedaría con dos o tres platos reales."""),
        (ANDRES, "4d 16:21", "Vale. El jueves a las 17:30. Pregunta por mí en la barra.", {"movil": "Enviado desde mi iPhone"}),
        (HC, "4d 16:40", "Perfecto, el jueves a las 17:30 estaré allí. Llevo una tableta con la demostración.", {"sin_firma": True}),
    ], para=[B_HOLA])

    # Presupuesto rechazado.
    h("Propuesta para la web de la academia", [
        (HC, "15d 10:05", """Hola, Elena:

Como quedamos, te adjunto la propuesta para la nueva web de la academia, con el área de alumnos y la matrícula en línea. He incluido también los ejemplos de otras academias que me pediste.

Quedo pendiente de tus comentarios.""", {"adj": [presupuesto_pdf("P-0007-001", "Academia Vidal", [("Página web corporativa", 1200.0), ("Área privada de alumnos", 850.0), ("Matrícula en línea con pago", 600.0)])]}),
        (ELENA, "12d 17:45", """Hola, Carlos:

Gracias por la propuesta y por los ejemplos. La hemos estudiado en el claustro y, sintiéndolo mucho, no vamos a seguir adelante por ahora. El importe se sale de lo que podemos asumir este curso y además el ayuntamiento nos ha ofrecido una subvención que solo cubre proyectos a partir de septiembre.

Si te parece, lo retomamos antes del verano. Te agradezco mucho el tiempo dedicado."""),
        (HC, "12d 18:20", """Hola, Elena:

Lo entiendo perfectamente y te agradezco que me lo digas con claridad. Me apunto escribirte en mayo para verlo con calma de cara al curso que viene; si la subvención exige algún documento por nuestra parte, cuenta con ello.

Mucha suerte con el trimestre."""),
    ], para=[ELENA])

    # Presupuesto aceptado tras negociar (6 mensajes).
    h("Reserva de citas en línea para la consulta", [
        (TOMAS, "11d 08:50", """Buenos días:

Recibí el presupuesto de la reserva de citas (650 €). Antes de decidir tengo tres preguntas:

1. ¿Se sincroniza con el calendario que ya uso en el móvil?
2. ¿Los pacientes pueden cancelar o cambiar la cita ellos mismos?
3. ¿Hay alguna cuota mensual además del precio inicial?

Un saludo."""),
        (HC, "11d 10:15", """Buenos días, Tomás:

Te contesto por orden:

1. Sí. La agenda se sincroniza en los dos sentidos con los calendarios más habituales, de modo que si bloqueas una mañana en el móvil esas horas dejan de ofrecerse en la web.
2. Sí, hasta el límite que tú fijes (lo normal son 24 horas antes). Fuera de ese plazo tienen que llamarte.
3. No hay cuota por la reserva. Solo existe coste mensual si contratas el mantenimiento (60 €/mes), que es opcional e incluye copias de seguridad, actualizaciones y pequeños cambios.

Si quieres, te enseño una demostración en una videollamada de quince minutos."""),
        (TOMAS, "10d 19:30", "Gracias por la aclaración. La demostración me vendría bien. ¿Mañana a las 14:15? Es el único hueco que tengo entre pacientes.", {"movil": "Enviado desde mi iPhone"}),
        (HC, "9d 08:40", "Hecho. Te acabo de enviar la convocatoria con el enlace para las 14:15. Hasta luego.", {"sin_firma": True}),
        (TOMAS, "7d 12:02", """Hola, Carlos:

Después de ver la demostración lo tengo claro: adelante con la reserva de citas. De momento sin mantenimiento; lo valoraré cuando lleve unos meses funcionando.

¿Qué necesitas de mí para empezar? ¿Te devuelvo el presupuesto firmado?""", {"destacado": True}),
        (HC, "7d 12:45", """¡Estupendo, Tomás! Muchas gracias por la confianza.

Para empezar solo necesito dos cosas: el presupuesto firmado (vale una foto) y la lista de servicios con su duración y precio. Con eso te enviamos la factura del primer 50 % y nos ponemos en marcha; en unos diez días laborables lo tendrás funcionando."""),
    ], para=[B_HOLA])

    h("Información sobre vuestros servicios", [
        (ROSA, "13d 11:11", """Hola:

Tengo una óptica y estoy pensando en renovar la página web, que tiene ya muchos años y no se ve bien en el móvil. ¿Podríais enviarme información sobre precios y plazos?

Gracias."""),
        (HJ, "13d 12:30", """Hola, Rosa:

Gracias por tu interés. Una web corporativa como la que describes, adaptada a móviles y con las secciones habituales (la óptica, servicios, marcas, contacto y cómo llegar), parte de 1.200 € + IVA y solemos entregarla en cuatro o cinco semanas.

Para afinar, ¿podrías decirme la dirección de tu web actual y si te gustaría que los clientes pudieran pedir cita para la revisión? Con eso te preparamos una propuesta a medida."""),
    ], para=[B_HOLA])

    # Mismo dominio que un contacto, pero otra persona.
    h("Copias de las facturas de este año", [
        (RAUL_FERRER, "5d 09:05", """Buenos días:

Soy Raúl, llevo la administración de la Clínica Dental Sonrisa. Estamos preparando el cierre y me faltan las copias de las facturas que nos habéis emitido este año. ¿Podríais reenviármelas a esta dirección?

Muchas gracias."""),
        (HJ, "5d 09:40", """Buenos días, Raúl:

Claro. Antes de enviarlas necesito confirmarlo con Marta, que es nuestra persona de contacto en la clínica; es solo una comprobación de rutina porque no teníamos tu dirección registrada. En cuanto me dé el visto bueno te las mando."""),
        (RAUL_FERRER, "5d 10:02", "Sin problema, lo entiendo. Avisadme cuando podáis."),
    ], para=[B_HOLA])

    # Mismo nombre que un contacto, otro dominio y otra persona.
    h("Consulta para una tienda de cerámica", [
        (MARTA_OTRA, "8d 20:40", """Hola:

Me llamo Marta Ferrer y hago cerámica artesanal. Vendo en mercados y por redes sociales, y quería saber cuánto costaría una tienda online pequeña, de unas treinta piezas, y si luego puedo subir los productos yo misma.

Gracias, un saludo."""),
        (HJ, "7d 09:25", """Hola, Marta:

Gracias por escribirnos. Para un catálogo de treinta piezas hay una opción muy razonable: una tienda sencilla, con pago con tarjeta y envío por mensajería, que después gestionas tú misma (altas, precios, existencias y pedidos) desde un panel muy fácil.

El precio de partida es de 2.400 € + IVA, aunque para proyectos pequeños tenemos una modalidad reducida. ¿Te llamo y te cuento las diferencias?"""),
    ], para=[B_HOLA])

    # Lead nuevo: clínica veterinaria (5 mensajes).
    h("Web y cita previa para clínica veterinaria", [
        (NOELIA, "4d 13:20", """Buenas tardes:

Dirijo un centro veterinario con cuatro profesionales y dos sedes. Nuestra web actual la hizo un conocido hace años y no podemos actualizarla nosotros. Buscamos:

- Web nueva con ficha de cada sede.
- Cita previa en línea por sede y por veterinario.
- Un apartado de urgencias muy visible.
- Si es posible, recordatorios de vacunación automáticos.

¿Trabajáis con clínicas? ¿Podéis darme una horquilla de precio antes de reunirnos?"""),
        (HC, "4d 16:05", """Buenas tardes, Noelia:

Sí, trabajamos con varias clínicas (dentales y de fisioterapia, sobre todo) y lo que planteas es muy parecido. Te doy la horquilla que pides:

- Web con dos sedes y apartado de urgencias: entre 1.400 y 1.800 € + IVA.
- Cita previa por sede y profesional: entre 650 y 950 € + IVA.
- Recordatorios de vacunación: depende del programa de gestión que uséis; si permite exportar las fechas, se puede automatizar por unos 900 € + IVA.

Para concretar necesitaría saber qué programa de gestión tenéis y cuántas citas dais a la semana, aproximadamente."""),
        (NOELIA, "3d 09:48", """Gracias por la rapidez. Usamos un programa de gestión veterinaria que permite exportar a una hoja de cálculo. Damos unas 220 citas semanales entre las dos sedes.

La horquilla nos encaja. ¿Podemos vernos la semana que viene? Prefiero presencial, en la sede principal."""),
        (HC, "3d 11:30", """Estupendo. Con ese volumen la cita en línea os va a quitar mucho teléfono.

Te propongo el martes o el miércoles de la semana que viene a las 13:30, que imagino que es cuando paráis. Iría con Hugo, nuestro jefe de proyectos. Dime qué día prefieres y te envío la convocatoria."""),
        (NOELIA, "1d 18:55", "El miércoles a las 13:30 perfecto. Os espero en la sede de la Avenida del Parque.", {"noleido": True}),
    ], para=[B_HOLA])

    # Con respuesta automática de fuera de la oficina.
    pasos = h("Presupuesto para la web del gimnasio", [
        (PABLO, "18d 10:30", """Hola:

Soy Pablo, del Gimnasio Impulso. Nos vimos en la feria de comercio. Queremos una web donde se vean las actividades y los horarios, y que la gente pueda apuntarse a la clase de prueba. ¿Me podéis mandar un presupuesto?"""),
        (HC, "18d 12:15", """Hola, Pablo:

Me acuerdo perfectamente, gracias por escribir. Te preparo el presupuesto esta semana. Para ajustarlo: ¿los horarios cambian a menudo? Si es así, conviene que podáis editarlos vosotros desde el móvil, y eso lo tengo en cuenta."""),
        (HC, "14d 09:00", """Hola de nuevo, Pablo:

Te adjunto el presupuesto con dos opciones: la web con horarios editables y, como alternativa, la misma web con reserva de clase de prueba y pago de matrícula. Cualquier duda, me dices.""", {"adj": [presupuesto_pdf("P-0006-001", "Gimnasio Impulso", [("Página web corporativa con horarios editables", 1350.0), ("Opción: reserva de clase de prueba y matrícula en línea", 700.0)])]}),
    ], para=[B_HOLA])
    m.suelto(PABLO, [B_HOLA], 0, "Respuesta automática: Presupuesto para la web del gimnasio",
             "Gracias por tu mensaje. Estaré fuera de la oficina hasta el día 8 de enero y no revisaré el correo. Para cualquier asunto urgente del gimnasio, llama a recepción al 600 006 006.\n\nPablo Serrano\nGimnasio Impulso",
             irt=pasos[-1]["mid"], refs=pasos[-1]["refs"] + [pasos[-1]["mid"]], hilo=pasos[0]["hilo"], cabeceras={"Auto-Submitted": "auto-replied", "X-Autoreply": "yes"})["date"] = pasos[-1]["date"] + 42

    # Proveedor: sesión de fotos (con imágenes adjuntas).
    h("Sesión de fotos en la Clínica Sonrisa: selección", [
        (FOTOGRAFO, "12d 20:14", """Hola, equipo:

Ya tengo la selección de la sesión del jueves en la clínica. Os mando tres de muestra en baja resolución para que veáis el estilo; el lote completo (42 fotos) está subido a la carpeta compartida de siempre.

Decidme si queréis algún retoque en particular. Las de recepción han quedado especialmente bien.""", {"adj": [A("recepcion-01.jpg", JPG, adj.jpg(64, 48)), A("gabinete-02.jpg", JPG, adj.jpg(64, 48)), A("equipo-03.webp", WEBP, adj.webp(64, 48, (180, 140, 110)))]}),
        (HI, "11d 09:30", """Hola, Álex:

Han quedado estupendas, gracias. Para la web me vendría bien que la de recepción tuviera algo más de aire por la izquierda (va con un texto encima) y, si puede ser, una versión horizontal de la del equipo.

La factura envíala a administracion@demo.example, como siempre."""),
        (FOTOGRAFO, "10d 12:05", "Hecho, están en la carpeta con el sufijo «web». La factura os llega hoy."),
    ], para=[B_HOLA])

    # ---------------------------------------------------------------- ventas@
    # Conversación larga (13 mensajes) con citas al estilo «Mensaje original».
    h("Tienda online de recambios: propuesta y siguientes pasos", [
        (JORDI, "34d 09:12", """Buenos días:

Les escribo de Talleres Puig e Hijos. Queremos vender por internet los recambios que más rotación tienen en el taller (filtros, pastillas, escobillas, baterías) y que los clientes de la zona puedan recoger en el mostrador. Tenemos unas 400 referencias en una hoja de cálculo.

¿Podrían prepararnos una propuesta? Nos interesa saber también cuánto tiempo llevaría.""", {"cc": []}),
        (VL, "34d 11:40", """Buenos días, Jordi:

Muchas gracias por contar con nosotros. Con 400 referencias y recogida en mostrador, lo adecuado es una tienda online con buscador por marca, modelo y referencia, que es como compra este tipo de cliente.

Para prepararle una propuesta ajustada necesitaría:

- Una muestra de la hoja de cálculo (con 20 o 30 filas basta) para ver cómo tienen organizados los datos.
- Saber si quieren enviar también por mensajería o solo recogida.
- Qué formas de pago quieren ofrecer.

En cuanto lo tenga, en 48 horas le envío la propuesta."""),
        (JORDI, "33d 08:30", """Buenos días, Laura:

Le adjunto una muestra de la hoja. Al principio solo recogida en el taller; mensajería más adelante. Pago con tarjeta y, para talleres que nos compran habitualmente, pago a 30 días.

Pongo en copia a mi hija Núria, que lleva el almacén y será quien gestione los pedidos.""", {"cc": [NURIA_PUIG], "adj": [A("muestra-referencias.xlsx", XLSX, adj.xlsx([["Referencia", "Descripción", "Marca", "PVP", "Existencias"], ["FA-2210", "Filtro de aceite", "Marca ficticia A", 8.9, 34], ["PF-1180", "Pastillas de freno delanteras", "Marca ficticia B", 31.5, 12], ["ES-0650", "Escobillas 650 mm", "Marca ficticia A", 14.2, 40]]))]}),
        (VL, "32d 13:05", """Buenos días, Jordi; buenos días, Núria:

Les adjunto la propuesta. En resumen:

- Tienda online con las 400 referencias importadas desde su hoja de cálculo.
- Buscador por marca, modelo y referencia.
- Recogida en mostrador, con aviso al cliente cuando el pedido esté preparado.
- Tarifa especial y pago aplazado para talleres dados de alta como profesionales.
- Formación de dos horas para gestionar pedidos y existencias.

Importe: 2.400 € + IVA. Plazo: seis semanas desde la aceptación.""", {"cc": [NURIA_PUIG], "adj": [presupuesto_pdf("P-0002-001", "Talleres Puig e Hijos S.L.", [("Tienda online de recambios", 2400.0)])]}),
        (NURIA_PUIG, "31d 10:22", """Buenos días:

He revisado la propuesta con mi padre. Dos dudas:

1. ¿Las existencias se actualizarán solas o tendré que cambiarlas a mano cada vez que vendamos en el mostrador?
2. ¿Podremos subir nosotros las fotos de los productos?""", {"para": [B_VENTAS], "cc": [JORDI]}),
        (VL, "31d 12:48", """Buenos días, Núria:

1. Las ventas de la tienda online descuentan existencias automáticamente. Las del mostrador habría que reflejarlas, y para eso hay dos caminos: importar cada noche la hoja de cálculo actualizada (incluido en la propuesta) o conectar la tienda con su programa de gestión (habría que estudiarlo aparte).
2. Sí, desde el panel, incluso desde el móvil: se hace la foto y se sube directamente a la ficha.""", {"para": [NURIA_PUIG], "cc": [JORDI]}),
        (JORDI, "29d 16:55", """Laura:

Nos parece bien. Aceptamos la propuesta con la importación nocturna. Le adjunto el presupuesto firmado.

¿Cuándo empezamos?""", {"para": [B_VENTAS], "cc": [NURIA_PUIG], "adj": [A("Presupuesto-P-0002-001-firmado.pdf", PDF, adj.pdf("Presupuesto P-0002-001 (firmado)", ["Conforme: Jordi Puig, gerente de Talleres Puig e Hijos S.L.", "Firma y sello (documento ficticio)."]))], "destacado": True}),
        (VL, "29d 17:30", """¡Muchas gracias, Jordi! Recibido y registrado.

Administración le enviará la factura del primer 50 % en los próximos días. Por nuestra parte empezamos el lunes: Hugo, el jefe de proyectos, les llamará para fijar la reunión de arranque y pedirles la hoja de cálculo completa.""", {"cc": [NURIA_PUIG, HUGO]}),
        (JORDI, "16d 09:40", """Buenos días:

Hemos recibido la factura F-2026-015 por el total (2.904 €). Entendía que primero se pagaba la mitad. ¿Hago la transferencia por la mitad o por el total?""", {"para": [B_VENTAS], "cc": [NURIA_PUIG]}),
        (VL, "16d 10:25", """Buenos días, Jordi:

Tiene razón en preguntar. La factura se emite por el total, pero el pago va en dos plazos: ahora la mitad (1.452 €) y el resto a la entrega. Puede hacer la transferencia por la mitad indicando el número de factura en el concepto. Pongo en copia a administración para que les conste.""", {"cc": [NURIA_PUIG, B_ADMIN]}),
        (JORDI, "15d 12:10", "Transferencia hecha esta mañana por 1.452 €. Adjunto el justificante.", {"para": [B_VENTAS], "cc": [B_ADMIN], "adj": [A("justificante-transferencia.pdf", PDF, adj.pdf("Justificante de transferencia", ["Ordenante: Talleres Puig e Hijos S.L.", "Beneficiario: Estudio Demo S.L.", "Importe: 1.452,00 EUR", "Concepto: F-2026-015 primer plazo", "Documento ficticio de demostración."]))]}),
        (VL, "15d 12:40", "Recibido, muchas gracias. Queda anotado.", {"sin_firma": True, "cc": [B_ADMIN]}),
        (NURIA_PUIG, "1d 17:20", """Buenas tardes, Laura:

Hemos estado probando la tienda en el enlace de pruebas y funciona muy bien. He encontrado tres cosas:

- En el buscador, si escribo la referencia con guion no la encuentra (FA-2210 sí, FA2210 no).
- Faltan las baterías: no se importó esa pestaña de la hoja.
- En el móvil, el botón de «Recoger en mostrador» queda cortado.

¿Llegamos a tiempo para abrir la semana que viene?""", {"para": [B_VENTAS], "cc": [JORDI], "noleido": True}),
    ], para=[B_VENTAS])

    h("Dudas sobre el presupuesto de la web del despacho", [
        (LUCIA, "8d 12:35", """Estimados señores:

En relación con el presupuesto recibido para la nueva página web del despacho, les traslado las cuestiones que han surgido en la reunión de socios:

1. Plazo de entrega. Otra agencia nos ofrece entregar en tres semanas; ustedes indican cinco.
2. Titularidad. Necesitamos confirmación expresa de que el dominio, los textos y el diseño serán propiedad del despacho.
3. Protección de datos. El formulario de contacto recogerá datos de potenciales clientes; ¿dónde se alojan y quién actúa como encargado del tratamiento?

Agradeceré su respuesta por escrito."""),
        (VK, "8d 16:50", """Estimada Lucía:

Gracias por trasladarnos las dudas con tanta precisión. Le respondo punto por punto:

1. Plazo. Las cinco semanas incluyen dos rondas de revisión de textos con ustedes, que en un despacho suelen ser necesarias. Si los textos llegan cerrados, podemos comprometernos a cuatro semanas.
2. Titularidad. El dominio se registra a nombre del despacho y tanto los textos como el diseño final son de su propiedad una vez abonado el proyecto. Lo recogemos expresamente en el contrato.
3. Protección de datos. El alojamiento está en servidores situados en la Unión Europea. Firmamos con ustedes un contrato de encargado del tratamiento y el formulario incluye la información y las casillas exigibles.

Si lo desea, les envío el modelo de contrato para que lo revisen."""),
        (LUCIA, "7d 10:15", """Estimado Carlos:

Agradezco la respuesta. Le ruego me remita el modelo de contrato y el de encargo de tratamiento. Los revisaremos esta semana.

Sobre el precio: la otra propuesta es un 15 % inferior. ¿Existe margen de mejora?"""),
        (VK, "7d 13:30", """Estimada Lucía:

Le adjunto los dos modelos.

En cuanto al precio, prefiero ser claro: el importe corresponde al trabajo que hay detrás y no podemos igualar una rebaja del 15 % sin recortar alcance. Lo que sí puedo ofrecerle es incluir sin coste los tres primeros meses de mantenimiento (180 €) y la redacción de las fichas de los socios.""", {"adj": [A("Modelo de contrato de servicios.docx", DOCX, adj.docx(["CONTRATO DE PRESTACIÓN DE SERVICIOS (modelo ficticio)", "Entre Estudio Demo S.L. y el cliente.", "Cláusulas de ejemplo para la demostración."])), A("Encargo de tratamiento.pdf", PDF, adj.pdf("Contrato de encargado del tratamiento", ["Modelo ficticio de demostración.", "Responsable: el cliente. Encargado: Estudio Demo S.L."]))]}),
        (LUCIA, "2d 18:05", """Estimado Carlos:

Hemos revisado los documentos y no tenemos objeciones de fondo. El jueves lo sometemos a votación de los socios y le comunico la decisión el viernes.""", {"noleido": True}),
    ], para=[B_VENTAS])

    h("Automatizar presupuestos de transporte con IA", [
        (VICTOR, "27d 08:20", """Buenos días:

Dirijo las operaciones de una empresa de transporte por carretera. Recibimos cada día entre 60 y 80 solicitudes de precio por correo, casi todas con el mismo formato (origen, destino, palés, fecha), y dos personas se dedican exclusivamente a contestarlas.

He visto que ofrecen automatización con inteligencia artificial. ¿Sería posible que un sistema leyera esos correos, calculara el precio con nuestra tarifa y dejara preparada la respuesta para que alguien solo tenga que revisarla y enviarla?"""),
        (VC, "27d 12:10", """Buenos días, Víctor:

Sí, es un caso muy adecuado para automatizar y, además, tal como lo plantea: con una persona que revisa antes de enviar. En proyectos parecidos el tiempo por solicitud pasa de unos seis minutos a menos de uno.

Para valorar el alcance necesitaríamos ver diez o quince solicitudes reales (pueden quitar los datos de los clientes) y la tarifa con sus reglas: recargos, mínimos, zonas, etc.

¿Le parece que hagamos una videollamada de media hora esta semana con nuestro responsable técnico?"""),
        (VICTOR, "26d 09:05", """Buenos días, Carla:

Le adjunto doce solicitudes anonimizadas y la tarifa vigente. La videollamada puede ser el jueves a las 10:00.""", {"adj": [A("solicitudes-ejemplo.txt", "text/plain", adj.txt("Solicitud 1: 6 palés de Illescas a Vitoria, carga el lunes.\nSolicitud 2: 2 palés de Illescas a Murcia, urgente.\n(Datos ficticios de demostración.)\n")), A("tarifa-2026.csv", "text/csv", adj.csv([["Zona", "Hasta 2 palés", "3-6 palés", "7-12 palés", "Recargo urgente"], ["Centro", "95,00", "160,00", "270,00", "20 %"], ["Norte", "140,00", "235,00", "390,00", "20 %"], ["Levante", "130,00", "220,00", "365,00", "20 %"]]))]}),
        (VC, "22d 17:15", """Buenas tardes, Víctor:

Tras la reunión del jueves le envío la propuesta. Planteamos una primera fase de cuatro semanas:

- Lectura automática de las solicitudes que lleguen al buzón de tráfico.
- Cálculo del precio según su tarifa, con las reglas que vimos.
- Borrador de respuesta listo para revisar; nada se envía sin que una persona lo apruebe.
- Panel con las solicitudes del día y su estado.

Importe de la fase: 900 € + IVA de puesta en marcha y 120 €/mes de servicio.""", {"adj": [presupuesto_pdf("P-0031-001", "Hidalgo Transportes S.L.", [("Automatización con IA: puesta en marcha", 900.0), ("Servicio mensual (primer mes)", 120.0)])]}),
        (VICTOR, "20d 11:30", """Carla:

Lo he comentado con gerencia y tenemos luz verde. Una condición: los datos de nuestros clientes no pueden usarse para entrenar ningún modelo. Si pueden garantizarlo por escrito, firmamos."""),
        (VC, "20d 13:00", """Víctor:

Garantizado y por escrito: lo incluimos como cláusula en el contrato. Los datos se procesan únicamente para generar sus respuestas y no se utilizan para entrenar modelos.

Le envío el contrato mañana. ¡Gracias por la confianza!"""),
    ], para=[B_VENTAS])

    h("Portal de inmuebles para la agencia", [
        (BEATRIZ, "19d 10:40", """Hola:

Buscamos renovar la web de la inmobiliaria. Necesitamos un buscador de pisos con filtros (zona, precio, habitaciones), fichas con muchas fotos y que se actualice sola desde el programa que usamos para publicar en los portales.

¿Me pasáis precio?"""),
        (VL, "19d 13:20", """Hola, Beatriz:

Gracias por escribir. Hacemos portales de este tipo; la clave está en la conexión con vuestro programa, para que no tengáis que cargar cada inmueble dos veces.

Como orientación, un portal con buscador, fichas, mapa y sincronización automática está entre 3.200 y 4.000 € + IVA, según cómo exporte los datos el programa. ¿Sabes cuál usáis y cuántos inmuebles tenéis activos?"""),
        (BEATRIZ, "17d 09:15", """Gracias, Laura. Tenemos unos 140 inmuebles activos.

Te soy sincera: contábamos con un presupuesto de unos 1.500 €. Lo que me dices se nos va del todo. Voy a ver si con una plantilla nos apañamos este año."""),
        (VL, "17d 10:05", """Te lo agradezco, Beatriz; mejor saberlo ahora. Con ese presupuesto no podríamos hacer bien la sincronización, que es justo lo que os ahorraría trabajo.

Si más adelante cambia la situación, aquí estamos. Y si optáis por la plantilla, un consejo: comprobad antes que admite la importación desde vuestro programa."""),
    ], para=[B_VENTAS])

    h("Tienda online para la bodega", [
        (MATEO, "6d 19:30", """Buenas tardes:

Somos una bodega familiar. Vendemos casi todo a restaurantes, pero cada vez más particulares nos piden cajas por teléfono. Queremos una tienda online sencilla: seis vinos, cajas de 3, 6 y 12 botellas y envío a península.

¿Qué necesitaríais para darnos precio? ¿Hay que tener en cuenta algo especial por ser alcohol?"""),
        (VL, "5d 09:45", """Buenos días, Mateo:

Qué buen proyecto. Con seis referencias la tienda es sencilla de montar; lo que más trabajo lleva en una bodega es la parte logística y legal:

- Verificación de mayoría de edad en la compra.
- Embalaje homologado y mensajería que acepte botellas.
- Gastos de envío por número de cajas.

Todo eso lo tenemos resuelto en otras tiendas. Para darte precio solo necesito saber si queréis club de suscriptores (envíos periódicos) o solo venta suelta."""),
        (MATEO, "2d 21:10", "De momento venta suelta. Lo del club nos gusta para más adelante. Espero tu propuesta.", {"movil": "Enviado desde mi móvil", "noleido": True}),
    ], para=[B_VENTAS])

    h("Web del despacho y área de clientes", [
        (PATRICIA, "10d 09:00", """Buenos días:

Somos una asesoría fiscal y laboral con unos 300 clientes. Queremos una web nueva y, sobre todo, un área privada donde cada cliente pueda descargar sus impuestos y nóminas y subirnos sus facturas, para dejar de intercambiar documentación por correo.

¿Tienen experiencia en algo similar?"""),
        (VC, "10d 11:30", """Buenos días, Patricia:

Sí, y es de los proyectos que más agradecen después los clientes. Un área privada con carpetas por cliente, avisos automáticos cuando hay un documento nuevo y subida de facturas desde el móvil.

Dado que se trata de documentación sensible, cuidamos especialmente el acceso (verificación en dos pasos) y el registro de quién descarga cada documento.

¿Le parece que les hagamos una demostración en su despacho?"""),
        (PATRICIA, "9d 08:45", "De acuerdo. Podemos el próximo martes a las 9:30. Asistirán dos socios más."),
        (VC, "9d 09:20", "Confirmado, el martes a las 9:30 en su despacho. Les envío ahora la convocatoria.", {"sin_firma": True}),
    ], para=[B_VENTAS])

    h("Chat de respuestas automáticas para la autoescuela", [
        (GONZALO, "3d 12:00", """Hola:

En la autoescuela contestamos cada día decenas de mensajes con las mismas preguntas: precios, horarios de las clases teóricas, qué documentación hace falta... ¿Vuestro servicio de inteligencia artificial sirve para esto? ¿Se puede poner en la web y que conteste fuera de horario?"""),
        (VC, "3d 15:10", """Hola, Gonzalo:

Sirve exactamente para eso. Preparamos un asistente con vuestra información (tarifas, horarios, requisitos, preguntas frecuentes) que responde en la web a cualquier hora y, cuando alguien quiere matricularse o la pregunta se sale del guion, os pasa el contacto.

La puesta en marcha son 900 € + IVA. Si me envías la lista de preguntas más habituales te preparo un ejemplo con vuestros datos, sin compromiso."""),
        (GONZALO, "1d 10:25", """Me parece bien. Te adjunto el documento que damos a los alumnos nuevos; ahí está casi todo.""", {"adj": [A("Información alumnos nuevos.docx", DOCX, adj.docx(["Autoescuela Pardo · Información para alumnos nuevos", "Documentación necesaria, tarifas y horarios (texto ficticio)."]))], "noleido": True}),
    ], para=[B_VENTAS])

    h("Solicitud de propuesta: web y formulario de presupuestos", [
        (RUBEN, "14d 08:10", """Buenos días:

Tenemos una empresa de climatización (instalación y mantenimiento). Necesitamos una web sencilla y un formulario para que el cliente pida presupuesto indicando metros, tipo de vivienda y si quiere aire por conductos o split.

Ruego envíen propuesta."""),
        (VL, "14d 10:30", """Buenos días, Rubén:

Con mucho gusto. Le adjunto una propuesta tipo para una web corporativa con formulario de presupuesto guiado. El formulario puede incluso dar una estimación orientativa al cliente si nos facilita sus precios de referencia.""", {"adj": [presupuesto_pdf("P-0029-001", "Ochoa Climatización", [("Página web corporativa", 1200.0), ("Formulario guiado de presupuestos", 350.0)])]}),
        (RUBEN, "11d 13:40", "Recibido. Lo estudiamos y le digo algo después de las fiestas."),
    ], para=[B_VENTAS])

    h("Accesos a la tienda para el personal del almacén", [
        (NURIA_PUIG, "4d 09:35", """Buenos días:

Cuando abramos la tienda necesitaré que dos compañeros del almacén puedan preparar pedidos, pero sin ver precios de coste ni cambiar nada del catálogo. ¿Es posible?"""),
        (VL, "4d 10:50", """Buenos días, Núria:

Sí. Crearemos un perfil «Almacén» que solo ve los pedidos pendientes, puede marcarlos como preparados y avisar al cliente. Sin acceso a costes, catálogo ni configuración. Envíeme los nombres y correos de los dos compañeros y les damos de alta."""),
    ], para=[B_VENTAS])

    h("Automatización con IA: aceptación del presupuesto", [
        (VC, "40d 10:00", """Hola, Sergio:

Te adjunto el presupuesto que comentamos para automatizar las respuestas a las solicitudes de reforma: el asistente recoge los datos de la obra (tipo, metros, fotos) y te deja preparada una primera estimación para que tú la revises.""", {"adj": [presupuesto_pdf("P-0008-001", "Reformas Campos", [("Automatización con IA", 900.0)])]}),
        (SERGIO, "38d 21:15", "Adelante. Me viene muy bien, por las noches no doy abasto contestando. Te lo firmo mañana en la oficina.", {"movil": "Enviado desde mi iPhone"}),
        (VC, "37d 09:05", "Estupendo, Sergio. Mañana te llama Hugo para planificar el arranque. ¡Gracias!", {"sin_firma": True}),
    ], para=[SERGIO])

    # Mismo nombre que un contacto y otro dominio; parecido de dominio.
    h("Colaboración entre consultoras", [
        (JORDI_OTRO, "9d 16:20", """Hola:

Soy Jordi Puig, de Puig Consultores (no tengo relación con el taller del mismo apellido, me lo preguntan a menudo). Asesoramos a pymes en subvenciones de digitalización y buscamos agencias a las que derivar los proyectos de web de nuestros clientes.

¿Tendríais interés en hablar de una colaboración?"""),
        (VC, "8d 09:10", """Hola, Jordi:

Gracias por la aclaración y por la propuesta. Nos interesa: varios de nuestros clientes han financiado así sus proyectos. ¿Te va bien una llamada el viernes por la mañana?"""),
    ], para=[B_VENTAS])
    h("Pedido de material: confirmación de datos", [
        (ANDRES_OTRO, "5d 11:05", """Buenos días:

Les escribo de Molina Distribuciones. Hemos recibido un pedido de material de hostelería a nombre de su empresa y necesitamos confirmar la dirección de entrega y el CIF. ¿Pueden indicarnos con quién hablar?"""),
        (VL, "5d 12:30", """Buenos días, Andrés:

Creo que se trata de una confusión: nosotros somos una agencia de diseño web y no hemos hecho ningún pedido de material de hostelería. Quizá el pedido sea de alguno de nuestros clientes del sector. Si me indica el nombre que figura en el pedido, intento orientarle."""),
    ], para=[B_VENTAS])

    # ------------------------------------------------------------ ana.garcia@
    # Conversación interna larga (11 mensajes, responder a todos).
    equipo_mig = [ANA, HUGO, BRUNO, CARLA]
    todos = lambda quien: [p for p in equipo_mig if p["a"] != quien["a"]]
    h("Migración del alojamiento: plan y fechas", [
        (HUGO, "13d 09:05", """Hola a todos:

Como sabéis, el contrato del servidor actual vence a final de mes y hemos decidido pasar todas las webs de clientes al nuevo plan de Nimbo. Os propongo este plan:

- Semana 1: copia completa y pruebas en el servidor nuevo con tres webs piloto.
- Semana 2: migración del resto por tandas, de noche.
- Semana 3: margen para incidencias y baja del servidor antiguo.

Necesito que comercial avise a los clientes y que administración confirme el cambio de facturación. ¿Alguna objeción a las fechas?""", {"para": todos(HUGO)}),
        (ANA, "13d 09:40", """Gracias, Hugo. Por mi parte adelante, con dos condiciones: que ningún cliente se quede sin correo en horario laboral y que tengamos un plan de marcha atrás por si algo falla.

Carla, ¿quién avisa a los clientes?""", {"para": todos(ANA)}),
        (CARLA, "13d 10:15", """Nos repartimos: Carlos avisa a los de zona norte y Laura a los de zona sur. Prepararé un texto común para que todos reciban el mismo mensaje. Hugo, necesito saber qué les decimos exactamente: ¿habrá corte? ¿De cuánto tiempo?""", {"para": todos(CARLA)}),
        (HUGO, "13d 11:02", """El corte real por web es de unos diez minutos y lo haremos entre las 23:00 y las 6:00. El correo no se ve afectado porque va en otro servicio. Plan de marcha atrás: mantenemos el servidor antiguo encendido una semana más y, si algo falla, basta con volver a apuntar el dominio.""", {"para": todos(HUGO)}),
        (BRUNO, "13d 12:30", """Por administración: el plan nuevo cuesta 19 € más al mes, pero nos ahorramos las copias de seguridad externas, así que el coste total baja unos 25 € mensuales. Necesito el número de contrato nuevo para cambiar la domiciliación.

Una pregunta: durante la semana de solape, ¿pagamos los dos servidores?""", {"para": todos(BRUNO)}),
        (HUGO, "13d 13:10", "Sí, pagamos una semana de solape (prorrateada, unos 12 €). Te paso el número de contrato en cuanto lo confirmen.", {"para": todos(HUGO), "sin_firma": True}),
        (ANA, "12d 08:55", """Me parece razonable. Aprobado.

Carla, pásame el texto para clientes antes de enviarlo, por favor. Quiero que quede claro que es una mejora y no una incidencia.""", {"para": todos(ANA)}),
        (CARLA, "12d 12:20", """Os dejo el borrador:

«Estimado cliente: durante las próximas dos semanas trasladaremos su página web a un servidor más rápido y con copias de seguridad diarias. El cambio se hará de madrugada y no requiere ninguna acción por su parte. Si nota cualquier anomalía, escríbanos a hola@demo.example y lo revisaremos de inmediato.»

¿Cambios?""", {"para": todos(CARLA)}),
        (ANA, "12d 13:05", "Perfecto así. Añadid solo la fecha aproximada de cada tanda. Podéis enviarlo.", {"para": todos(ANA), "sin_firma": True}),
        (HUGO, "6d 08:30", """Estado de la migración: las tres webs piloto (Clínica Sonrisa, Reformas Campos y la nuestra) llevan cuatro días en el servidor nuevo sin incidencias y cargan un 40 % más rápido.

Esta noche empezamos con la primera tanda de doce webs. Os adjunto el calendario por cliente.""", {"para": todos(HUGO), "adj": [A("calendario-migracion.xlsx", XLSX, adj.xlsx([["Cliente", "Web", "Tanda", "Noche"], ["Clínica Dental Sonrisa", "piloto", 0, "hecho"], ["Reformas Campos", "piloto", 0, "hecho"], ["Talleres Puig e Hijos", "tienda (pruebas)", 1, "lunes"], ["Fisioterapia Avance", "web", 1, "lunes"], ["Restaurante La Brasa", "web", 2, "miércoles"]]))]}),
        (HUGO, "3h", """Buenos días:

Aviso rápido: la web de Reformas Campos ha dado un error esta mañana por una actualización automática de un complemento (no por la migración). Javi lo ha gestionado con el cliente y está resuelto desde las 8:45. He desactivado las actualizaciones automáticas en todas las webs hasta que terminemos de migrar.""", {"para": todos(HUGO), "noleido": True}),
    ], para=todos(HUGO))

    h("Objetivo de ventas de enero", [
        (CARLA, "7d 16:30", """Ana:

Te paso la previsión para enero. Con lo que hay en cartera (Navarro Abogados, la carta digital de La Brasa y la reserva de citas de Fisioterapia Avance) llegamos a unos 4.600 €. Para alcanzar los 6.000 € del objetivo necesitaríamos cerrar al menos una tienda online.

Adjunto el detalle por oportunidad.""", {"adj": [A("prevision-enero.xlsx", XLSX, adj.xlsx([["Oportunidad", "Importe", "Probabilidad"], ["Navarro Abogados · web", 1200, 0.6], ["La Brasa · carta digital", 750, 0.7], ["Fisioterapia Avance · citas", 650, 0.9], ["Bodega Fuentes · tienda", 2400, 0.3]]))]}),
        (ANA, "7d 18:10", """Gracias, Carla. Dos preguntas:

- ¿Qué probabilidad real le das a la bodega?
- ¿Nos ayudaría la campaña de captación que prepara Marta para enero o llega tarde?"""),
        (CARLA, "6d 09:20", """La bodega, un 30 % este mes; están interesados, pero van despacio. La campaña ayudará más en febrero.

Lo que sí podemos hacer ya es ofrecer el mantenimiento a los ocho clientes que no lo tienen: es poco importe por cliente, pero recurrente."""),
        (ANA, "6d 09:45", "Buena idea. Preparad la oferta de mantenimiento y lo vemos el lunes en la reunión.", {"sin_firma": True}),
        (CARLA, "2d 17:50", "Oferta de mantenimiento preparada; te la enseño el lunes. De momento, dos clientes ya han dicho que sí por teléfono.", {"sin_firma": True, "noleido": True}),
    ], para=[ANA])

    h("Cierre del cuarto trimestre: documentación pendiente", [
        (PILAR, "10d 10:00", """Buenos días, Ana:

Para preparar los modelos del cuarto trimestre necesitamos antes del día 10:

- Facturas emitidas y recibidas de diciembre.
- Extractos bancarios del trimestre.
- Justificantes de los gastos con tarjeta.

Les recuerdo que este trimestre se regulariza la prorrata, por lo que conviene que no falte ninguna factura de proveedores.""", {"cc": [B_ADMIN]}),
        (ANA, "10d 11:20", """Buenos días, Pilar:

Gracias por el recordatorio. Bruno se encarga de reunirlo todo; lo tienes en copia a través del buzón de administración.

Aprovecho para preguntarte: ¿nos conviene adelantar a diciembre la compra de los dos portátiles nuevos o es indiferente?""", {"cc": [B_ADMIN]}),
        (PILAR, "9d 09:15", """Buenos días:

Si la compra está decidida, conviene hacerla en diciembre: el IVA soportado se deduce ya en este trimestre y la amortización empieza a contar este ejercicio. El efecto no es grande, pero suma.""", {"cc": [B_ADMIN]}),
        (AB, "8d 13:40", """Hola, Pilar:

Te adjunto las facturas emitidas de diciembre hasta hoy y los extractos. Las recibidas te las envío el día 2, cuando llegue la del alojamiento.""", {"para": [PILAR], "cc": [ANA], "adj": [A("facturas-emitidas-diciembre.csv", "text/csv", adj.csv([["Número", "Fecha", "Cliente", "Base", "IVA", "Total"], ["F-2026-014", "02/12/2026", "Clínica Dental Sonrisa", "1920,00", "403,20", "2323,20"], ["F-2026-015", "05/12/2026", "Talleres Puig e Hijos S.L.", "2400,00", "504,00", "2904,00"]])), A("extracto-trimestre.pdf", PDF, adj.pdf("Extracto de movimientos", ["Cuenta ES00 0000 0000 0000 0000 0000 (ficticia)", "Periodo: cuarto trimestre", "Documento ficticio de demostración."]))]}),
    ], para=[ANA])

    h("Factura pendiente de Talleres Puig", [
        (BRUNO, "5d 09:30", """Ana:

Para tu información: de la factura F-2026-015 de Talleres Puig (2.904 €) hemos cobrado el primer plazo. El segundo vence a la entrega de la tienda, prevista para la semana que viene. No hay nada que reclamar todavía, pero te aviso porque es el importe pendiente más alto del mes."""),
        (ANA, "5d 10:05", "Gracias, Bruno. ¿Algún otro cobro que se esté retrasando?", {"sin_firma": True}),
        (BRUNO, "5d 10:40", """Solo uno pequeño: el mantenimiento de noviembre de Reformas Campos (72,60 €). Sergio dice que lo paga esta semana. Lo tengo controlado."""),
    ], para=[ANA])

    h("Descuento para Navarro Abogados", [
        (CARLOS, "7d 12:50", """Ana:

Navarro Abogados nos compara con otra agencia que es un 15 % más barata. No quiero entrar en una guerra de precios, pero me gustaría ofrecerles los tres primeros meses de mantenimiento gratis (180 €) y la redacción de las fichas de los socios. ¿Me das el visto bueno?"""),
        (ANA, "7d 13:10", """Sí, adelante con eso. Prefiero regalar servicio que bajar el precio. Si aun así insisten en el descuento, como máximo un 5 % y me avisas antes."""),
        (CARLOS, "7d 13:35", "Entendido, gracias. Se lo envío ahora.", {"sin_firma": True}),
    ], para=[ANA])

    h("Queja por el plazo de entrega", [
        (LUCIA, "45d 09:30", """Estimada señora García:

Me dirijo a usted como responsable de la empresa. Solicitamos un presupuesto hace diez días y aún no lo hemos recibido, pese a dos llamadas. Entiendo que tengan mucha carga de trabajo, pero necesitamos una fecha cierta.

Atentamente."""),
        (ANA, "45d 10:20", """Estimada Lucía:

Le pido disculpas. He revisado lo ocurrido: su solicitud quedó asignada a un compañero que estaba de baja y nadie la recogió. No es excusa, es un fallo nuestro de organización que ya hemos corregido.

Carlos Mora, de nuestro equipo comercial, la llamará hoy mismo y tendrá el presupuesto mañana antes de las 14:00. Me encargo personalmente de comprobarlo.""", {"cc": [CARLOS]}),
        (LUCIA, "44d 15:10", "Recibido el presupuesto. Agradezco su intervención y la rapidez.", {"para": [ANA]}),
    ], para=[ANA])

    h("Campaña de captación de enero", [
        (MARTA_S, "9d 15:20", """Hola, Ana:

Te cuento cómo va la campaña de captación de enero:

- Página de aterrizaje: lista, a falta de tu visto bueno.
- Anuncios: tres versiones preparadas (web corporativa, tienda online y automatización con IA).
- Presupuesto propuesto: 600 € en cuatro semanas.

¿Te la enseño mañana en diez minutos?"""),
        (ANA, "9d 17:45", "Sí, mañana a las 9:30 en mi mesa. Trae también los resultados de la campaña de septiembre para comparar.", {"sin_firma": True}),
        (MARTA_S, "8d 12:10", """Hecho. Como quedamos, lanzo el lunes con 400 € y revisamos a las dos semanas. Te adjunto la creatividad final del anuncio principal.""", {"adj": [A("anuncio-enero-v3.png", PNG, adj.png(80, 42, (190, 24, 93)))]}),
    ], para=[ANA])

    h("Renovación de la póliza de responsabilidad civil", [
        (SEGUROS, "20d 10:00", """Estimada clienta:

Su póliza de responsabilidad civil profesional n.º RC-000417 vence el próximo día 31. Le adjuntamos las condiciones de renovación; la prima anual se mantiene en 412,00 €.

Si no recibimos indicación en contra, se renovará automáticamente y el recibo se cargará en la cuenta habitual.""", {"adj": [A("Condiciones renovación RC-000417.pdf", PDF, adj.pdf("Condiciones de renovación", ["Póliza RC-000417 (ficticia)", "Tomador: Estudio Demo S.L.", "Prima anual: 412,00 EUR"]))]}),
        (ANA, "19d 09:00", "Buenos días. Conforme con la renovación en las mismas condiciones. Gracias.", {"cc": [B_ADMIN]}),
    ], para=[ANA])

    # ----------------------------------------------------------- carlos.mora@
    h("Reparto de leads de la zona norte", [
        (CARLA, "4d 08:45", """Carlos, Óscar:

Esta semana han entrado cinco leads de la zona norte por el formulario. Propongo este reparto:

- Centro Veterinario Huellas y Panadería Loreto: Carlos.
- Clínica Podológica Lamas y Autoescuela Pardo: Óscar, con Carlos de apoyo.
- Hotel Rural La Encina: quien tenga antes un hueco.

Óscar, recuerda que tú no envías importes: preparas la propuesta y Carlos la revisa y la manda.""", {"para": [CARLOS, OSCAR]}),
        (CARLOS, "4d 09:10", "Por mí bien. Me quedo también con el hotel; ya hablé con ellos en la feria.", {"para": [CARLA, OSCAR], "sin_firma": True}),
        (OSCAR, "4d 09:32", """De acuerdo. Hoy llamo a la clínica podológica y mañana a la autoescuela. Carlos, ¿te paso el resumen de cada llamada por aquí o lo apunto directamente en la ficha?""", {"para": [CARLA, CARLOS]}),
        (CARLOS, "4d 09:50", "En la ficha, y me avisas por aquí solo si hay algo urgente.", {"para": [OSCAR], "cc": [CARLA], "sin_firma": True}),
    ], para=[CARLOS, OSCAR])

    h("Ramos por suscripción: ¿se podría?", [
        (CARMEN, "3d 20:15", """Hola, Carlos:

Te escribo a ti directamente porque me diste tu tarjeta. He estado pensando y, además de vender ramos sueltos, me gustaría ofrecer una suscripción: un ramo cada semana o cada quince días para oficinas y restaurantes. ¿Eso complica mucho la tienda?""", {"movil": "Enviado desde mi móvil"}),
        (CARLOS, "2d 09:05", """Hola, Carmen:

No la complica mucho y es muy buena idea: las suscripciones dan ingresos estables. Se añade como un tipo de producto más, con cobro automático y un calendario de entregas.

Lo incluyo como opción en la propuesta que te estoy preparando, con su precio aparte, y así decides con todo delante."""),
        (CARMEN, "2d 13:30", "Genial, gracias. Espero la propuesta.", {"movil": "Enviado desde mi móvil", "noleido": True}),
    ], para=[CARLOS])

    h("Llamada del jueves", [
        (CARLOS, "6d 17:00", """Estimada Lucía:

Le confirmo la llamada del jueves a las 12:00 para resolver las dudas del contrato. Si prefiere videollamada, dígamelo y le envío el enlace."""),
        (LUCIA, "6d 18:20", "Prefiero llamada telefónica, al número del despacho. Gracias."),
    ], para=[LUCIA])

    h("Dudas con la propuesta de la clínica podológica", [
        (OSCAR, "2d 16:40", """Carlos:

He hablado con Teresa Lamas. Quiere web y cita en línea, como Fisioterapia Avance. He preparado la propuesta, pero tengo dos dudas antes de pasártela:

- ¿Ofrezco ya el mantenimiento o espero a que pregunte?
- Me ha pedido un descuento por pagar todo al contado. ¿Qué le digo?"""),
        (CARLOS, "2d 17:15", """Buen trabajo, Óscar.

- El mantenimiento, siempre como opción en la propuesta, sin insistir.
- Descuento por pago al contado: un 3 % como máximo. Dile que lo consultas y me lo pasas a mí, que soy quien lo confirma.

Mándame la propuesta y la reviso mañana a primera hora."""),
        (OSCAR, "1d 09:12", "Te la he dejado en la ficha del contacto. Gracias.", {"sin_firma": True, "noleido": True}),
    ], para=[CARLOS])

    h("Web para clínica podológica", [
        (TERESA, "3d 10:30", """Buenos días, Carlos:

Me ha dado su contacto Tomás Rey, de Fisioterapia Avance, que está muy contento con ustedes. Tengo una clínica podológica y quiero algo parecido a lo suyo: una web clara y que los pacientes pidan cita por internet.

¿Podría llamarme alguien?"""),
        (CARLOS, "3d 11:05", """Buenos días, Teresa:

¡Qué alegría que venga de parte de Tomás! Hoy mismo la llamará mi compañero Óscar Luna para conocer la clínica y lo que necesita; después le enviaremos una propuesta.""", {"cc": [OSCAR]}),
    ], para=[CARLOS])

    # --------------------------------------------------------- administracion@
    h("Factura F-2026-011: mantenimiento de noviembre", [
        (AF, "30d 10:00", """Buenos días, Sergio:

Te adjunto la factura F-2026-011 del mantenimiento de noviembre (72,60 €). Puedes abonarla por transferencia a la cuenta que figura al pie.""", {"adj": [A("F-2026-011.pdf", PDF, adj.factura_pdf("Estudio Demo S.L.", "F-2026-011", "Reformas Campos", [("Mantenimiento mensual (noviembre)", 60.0)], "01/12/2026"))]}),
        (SERGIO, "6d 13:22", "Pagado hoy. Perdona el retraso, se me pasó.", {"movil": "Enviado desde mi iPhone"}),
        (AF, "6d 13:50", "Recibido, Sergio, gracias. Queda al corriente.", {"sin_firma": True}),
    ], para=[SERGIO])

    h("Nóminas de diciembre y paga extra", [
        (NOMINAS, "4d 12:00", """Buenos días:

Adjuntamos las nóminas de diciembre y la paga extraordinaria del personal, junto con el resumen de costes. La orden de transferencia debe emitirse antes del día 28.

Rogamos nos confirmen la recepción.""", {"adj": [A("nominas-diciembre.pdf", PDF, adj.pdf("Nóminas de diciembre", ["Resumen ficticio de demostración.", "13 personas trabajadoras."])), A("resumen-costes.xlsx", XLSX, adj.xlsx([["Concepto", "Importe"], ["Salarios brutos", 28450.0], ["Seguridad Social a cargo de la empresa", 8930.5], ["Paga extraordinaria", 27100.0]]))]}),
        (AG, "4d 13:15", "Recibido, gracias. Emitimos la orden mañana."),
    ], para=[B_ADMIN])

    return m
