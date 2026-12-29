# Inicio y agenda

## Inicio: el centro de mando
<!-- ruta: /crm | palabras: inicio, portada, centro de mando, panel, dashboard, facturado, pendiente de cobro, aceptado por facturar, en espera, cifras, numeros, significa, requiere atencion, vencimientos, de un vistazo, lo primero por la mañana, cuanto he vendido este mes, cuanto me deben | pantallas: /crm | preguntas: ¿Para qué sirve un CRM?; ¿Por dónde empiezo?; ¿Qué significa «Pendiente de cobro»? -->
Aquí ves de un vistazo lo que tienes que hacer hoy y cómo va el mes. Pulsa en cualquier línea para abrirla.

Es lo primero que sale al entrar. Quien dirige encuentra el **centro de mando**; los demás, un inicio con lo suyo: tus fichas y seguimientos si vendes, cuántas facturas faltan por cobrar si facturas, tus proyectos si los llevas.

![El centro de mando](imagenes/inicio.webp)

1. **Facturado en el mes** y cuánto falta para el objetivo.
2. **Pendiente de cobro**: lo que queda por cobrar de las facturas registradas.
3. **Aceptado por facturar**: presupuestos aceptados sin factura registrada.
4. **En espera de aceptación**: presupuestos enviados que aún no tienen respuesta.
5. **Requiere atención**: lo que no puede esperar. Seguimientos de hoy o atrasados, cobros vencidos o a punto de vencer, proyectos con retraso, propuestas de la IA, contratos sin firmar y correos que no han llegado. Cada línea te lleva a su sitio.

Más abajo están los próximos vencimientos, la facturación, el resumen comercial y la actividad reciente.

> Una buena rutina: abre el inicio, vacía «Requiere atención» y sigue por la agenda.

## Fijar el objetivo del mes
<!-- ruta: /crm/ajustes/objetivo | permiso: mando.configurar | palabras: objetivo, meta, mensual, facturacion del mes, barra -->
En **Ajustes → Objetivo mensual** escribe la cifra en euros y pulsa «Guardar objetivo». La barra del centro de mando mide lo facturado en el mes, IVA incluido, contra esa cifra. Vale solo para el mes en curso: al empezar otro hay que volver a ponerlo. Para quitarlo, deja el importe vacío.

## La agenda
<!-- ruta: /crm/agenda | palabras: agenda, seguimientos, tareas, pendientes, hoy, vencidos, atrasados, calendario, citas, llamadas, reuniones, que tengo que hacer, google calendar | pantallas: /crm/agenda | preguntas: ¿Cómo apunto una llamada?; ¿Cómo cambio la fecha de una cita?; ¿Me avisa cuando toca? -->
La agenda junta lo que tienes pendiente con cada persona: llamadas, reuniones y tareas. Para apuntar algo, pulsa «Nueva actividad».

Va por fecha: vencidos, hoy, próximos 7 días y más adelante. «Completar» cierra uno, «Reprogramar o cancelar» le cambia la fecha y el nombre abre su ficha. Arriba se puede buscar, por la persona o por lo que hay que hacer.

![La agenda, con lo atrasado arriba](imagenes/agenda.webp)

## Conectar tu Google Calendar
<!-- ruta: /crm/agenda/calendario | permiso: agenda.ver | palabras: google calendar, calendario de google, sincronizar calendario, sincronizacion, dos sentidos, bidireccional, conectar calendario, mis citas en el movil, citas de google, mover una cita en el movil | pantallas: /crm/agenda/google | preguntas: ¿Se puede conectar con Google Calendar?; ¿Si cambio una cita en Google se cambia aquí?; ¿El CRM ve mis otras citas? -->
Lo que apuntas en el CRM sale en tu Google Calendar en un minuto, y lo que mueves, cambias o borras allí se cambia aquí. Cada persona conecta el suyo.

1. En la agenda, pulsa «Verla en tu calendario».
2. En «Google Calendar, en los dos sentidos», pulsa «Conectar con Google» y elige tu cuenta.

Si dice que antes hay que dar de alta el CRM en Google, lo hace una sola vez quien lo administra, en **Ajustes → Integraciones**.

El CRM crea en tu cuenta un calendario con el nombre de tu empresa y **solo ve ese**: tus demás citas no las lee. Para que algo de tu móvil entre en la agenda, apúntalo en ese calendario. Sale en la agenda, en «De tu Google Calendar, sin contacto», y pasa a la ficha cuando dices con quién es. Si pones su nombre o su apellido, el CRM te propone a esa persona. Las citas que se repiten no se traen.

- **Si borras una cita en Google**, aquí queda cancelada. Si desaparecen más de diez de golpe, se toma por un error y se vuelven a poner.
- **Si cambias la misma en los dos sitios**, vale lo del CRM.
- **«Desconectar»** borra de Google el calendario del CRM. En el CRM se queda todo.

Lo que lleve el calendario queda también en los servidores de Google. Cada cita dice con quién es y para qué, y al abrirla salen la empresa, el teléfono y el enlace a la ficha. Si no quieres que esos datos salgan del CRM, abre «Qué se ve» y marca «Sin detalles»: en el calendario solo se leerá «Llamada», «Reunión» o «Seguimiento» y la hora.

## Ver la agenda en otro calendario
<!-- ruta: /crm/agenda/calendario | permiso: agenda.ver | palabras: outlook, calendario del iphone, apple, mac, suscribirse, suscripcion, ics, ical, enlazar calendario | pantallas: /crm/agenda/calendario | preguntas: ¿Cómo la veo en el calendario del iPhone?; ¿Puedo ver la agenda en Outlook? -->
Lo que tienes en la agenda se puede ver también en el calendario del iPhone, del Mac o de Outlook. Es solo para mirar: las citas se apuntan y se cambian en el CRM, y las que tengas en tu calendario no vienen aquí.

1. En la agenda, pulsa «Verla en tu calendario» y después «Crear mi dirección».
2. Pulsa el tuyo: «iPhone, iPad o Mac», «Google Calendar» o «Outlook.com». Si usas otro, copia la dirección y pégala donde deje suscribirse a un calendario.

De fábrica salen los seguimientos de tus fichas, con el nombre del contacto. Si no llevas ninguna y ves las de los demás, salen esas. La pantalla dice cuántas citas saldrían ahora. Puedes pedir «Todo lo que veo en la agenda» o que vaya «Sin nombres ni textos». Los cambios tardan en verse lo que tarde tu calendario en volver a leer: Google, varias horas.

Quien tenga esa dirección ve tu agenda sin contraseña. Si se la has enseñado a alguien, pulsa «Cambiar la dirección»: la de antes deja de funcionar. «Quitarla» la anula.

Si al CRM solo se llega por una red privada, lo lee el calendario de un móvil o de un ordenador que esté en ella, pero no Google Calendar ni Outlook.com.

## Programar una llamada, una reunión o un seguimiento
<!-- ruta: /crm/agenda/nueva | permiso: seguimientos.crear | palabras: programar, crear tarea, apuntar, llamada, reunion, seguimiento, cita, visita, recordatorio, recordar, aviso, tarea nueva, hora, actividad -->
1. En la agenda, pulsa «Nueva actividad» y elige «Con quién». Si ya tienes abierta su ficha, está en «Seguimiento», en «Programar una actividad nueva».
2. Escribe qué hay que hacer, el tipo y la fecha.
3. Si es una **llamada** o una **reunión**, pon también la hora. Un seguimiento puede ir sin ella.
4. Si quieres, añade la duración, el lugar o el enlace de la videollamada, y cuándo avisar.
5. Pulsa «Programar». Aparece en la agenda.

![Programar una actividad desde la ficha](imagenes/programar.webp)

> El aviso llega a tu móvil si has activado los tuyos en «App y avisos». Sin ellos, el CRM no te avisa: mira la agenda cada mañana.

## Completar, cambiar de fecha o cancelar una actividad
<!-- ruta: /crm/agenda | permiso: seguimientos.editar | palabras: completar, hecho, terminar tarea, reprogramar, cambiar fecha, aplazar, posponer, mover cita, cancelar, anular, borrar tarea, eliminar tarea, ya la hice, ya esta hecha, quitar de pendientes -->
- **Hecho:** pulsa «Completar», en la agenda o en la ficha.
- **Cambiar la fecha o la hora:** en cualquiera de los dos sitios, abre «Reprogramar o cancelar» debajo de la actividad, cambia lo que haga falta y pulsa «Guardar cambios».
- **Cancelar:** en ese mismo desplegable, marca «Confirmo la cancelación» y pulsa «Cancelar actividad». Si no te sale, tu perfil no lo incluye.

Todo queda anotado en el historial de la ficha.
