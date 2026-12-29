# Primeros pasos

## Qué es el CRM y para qué sirve
<!-- palabras: que es, para que sirve, resumen, presentacion, empezar, nuevo, novato, manual, ayuda, crm, funciona, programa -->
El CRM es el sitio donde la empresa guarda a sus clientes y todo lo que hace con ellos: quién escribió, qué se le ha ofrecido, qué ha aceptado, en qué punto está su trabajo y qué queda por cobrar.

Todo gira alrededor de la **ficha** de cada persona. Desde ella se programan las llamadas, se preparan los presupuestos, se escriben los correos y se ve el historial. El resto de pantallas son maneras de mirar lo mismo: la agenda junta los seguimientos de todas las fichas, el tablero las ordena por fase, y facturación recoge los presupuestos aceptados.

Hay dos ideas que conviene tener claras desde el principio:

- **Cada persona ve lo suyo.** Tu perfil decide qué apartados aparecen en el menú y qué fichas ves. Si algo de este manual no te sale, no es un fallo: tu perfil no lo incluye.
- **Casi nada se borra.** Las fichas, los proyectos y las tarifas se archivan y se pueden recuperar. Borrar del todo a un contacto se puede, pero solo lo hace quien tiene el rol de Propietario.

## Estrenar el CRM, paso a paso
<!-- ruta: /crm/estreno | permiso: empresa.configurar | palabras: estrenar, puesta en marcha, primera vez, empezar de cero, configurar, configuracion inicial, instalar, instalacion, pasos, asistente de configuracion, primeros pasos, que me falta por preparar, preparar el crm, enlace para estrenar, falta el enlace -->
Quien instala el CRM recibe un enlace que solo sirve para estrenarlo. Al abrirlo, el programa pregunta **cómo quieres empezar** y te lleva por unos pasos cortos. Arriba se ve en cuál estás y cuántos quedan.

1. **Cómo quieres empezar.** Sencillo, Intermedio o Experto. Decide cuánto se te pregunta y cuánto se te explica, y se cambia cuando quieras.
2. **Tu cuenta.** Tu nombre, tu correo y una contraseña. Quien estrena el CRM es quien tiene la propiedad.
3. **La doble protección.** Se vincula una aplicación del móvil que da un código cada vez que entras. En una instalación de prueba puede esperar.
4. **Tu empresa.** Basta con el nombre. Lo demás sale en tus presupuestos y se puede completar luego.
5. **Con qué empiezas.** Con datos de ejemplo, con tus clientes desde un Excel o en blanco.
6. **Tu correo, el asistente y tu equipo.** Cada cosa se conecta ahora o más adelante.

En el nivel sencillo son cuatro pantallas como mucho: el resto te espera en Inicio.

Todo menos la cuenta y el nombre de la empresa se puede saltar, y siempre puedes volver atrás. Con «Seguir otro día» se guarda lo escrito y, al volver a entrar, continúas por donde ibas.

En Inicio queda la lista «Primeros pasos» con lo que falta. Cada cosa se marca sola cuando de verdad está hecha. Si te estorba, pulsa «Ocultar»: seguirá en Ajustes.

> Si al abrir la dirección del CRM te dice que falta el enlace, pídeselo a quien lo ha instalado: se saca en el servidor con la orden **pulsepyme enlace** y vale 24 horas.

## Sencillo, intermedio o experto
<!-- ruta: /crm/nivel | palabras: nivel, niveles, sencillo, intermedio, experto, facil, menu corto, ver mas cosas, ver menos cosas, quitar ayuda, ayuda, explicaciones, faltan apartados, mas opciones, principiante, avanzado, modo sencillo -->
El CRM se adapta a cuánto lo conoces. Se elige al empezar y cada persona cambia el suyo cuando quiera, en el enlace de debajo del menú o en Mi cuenta.

- **Sencillo:** un menú corto con lo de todos los días, los formularios con lo imprescindible y una explicación en cada pantalla. Lo demás está en «Más» y en «Más opciones».
- **Intermedio:** se añaden oportunidades, contratos, proyectos, cobros, catálogo e informe. La ayuda queda en el enlace «¿Cómo funciona?».
- **Experto:** todo a la vista y ninguna ayuda por medio.

El nivel **no quita nada ni cambia tus permisos**. Si tu empresa ya usa los proyectos o los cobros, salen en el menú aunque estés en Sencillo, y los avisos, los errores y lo que esté pendiente se ven siempre.

Con qué nivel empieza la gente nueva lo decide quien configura la empresa, en esa misma pantalla.

## Pasar de la prueba a internet
<!-- palabras: prueba, instalacion de prueba, instalacion local, crm de prueba, localhost, mi ordenador, pasar a internet, poner en internet, publicar, servidor, dominio, entrar desde otro sitio, entrar desde el movil, invitar desde la prueba, https -->
Un CRM de prueba solo se abre desde el ordenador donde está instalado. Sirve para conocerlo con calma, pero nadie más puede entrar y se apaga con el ordenador. Para trabajar de verdad hay que ponerlo en internet, o en la red privada de tu empresa.

1. **Protege tu cuenta con el móvil.** En internet se entra siempre con correo, contraseña y el código de una aplicación. Si lo dejaste para luego, hazlo ahora en Mi cuenta, con «Proteger mi cuenta con el móvil».
2. **Borra los datos de ejemplo**, si los cargaste. Lo tuyo se queda.
3. **Cambia la dirección.** Si el CRM ya está en el servidor, con `pulsepyme direccion crm.tuempresa.com`. Si está en tu ordenador, instálalo en el servidor y llévate allí la última copia: está explicado en el capítulo de los ajustes, donde las copias.
4. **Abre la dirección nueva** y entra con el mismo correo, la misma contraseña y el código de tu móvil. Si te saltaste el primer paso no podrás entrar: crea un enlace en el servidor con `pulsepyme enlace`.

Tus contactos, tus presupuestos y tus ajustes van con el CRM: no hay que volver a escribir nada.

## Entrar por primera vez
<!-- ruta: /crm | palabras: entrar, primera vez, acceder, acceso, alta, invitacion, enlace, qr, autenticador, authenticator, google authenticator, vincular, tailscale, contraseña, elegir contraseña, crear contraseña, usuario, iniciar sesion, login, registrarme -->
Al CRM se entra siempre con tres cosas: tu **correo**, tu **contraseña** y un **código de seis cifras** que genera una aplicación de tu móvil. La primera vez se preparan las dos últimas:

1. Instala en el móvil una aplicación autenticadora: Google Authenticator, Microsoft Authenticator u otra compatible.
2. Abre el **enlace de invitación** que te han pasado. Sirve una sola vez y caduca a los 7 días.
3. En «Te han invitado al CRM», elige tu contraseña y escríbela dos veces. Tiene que tener al menos 10 caracteres; tres o cuatro palabras seguidas valen. Pulsa «Continuar».
4. En «Vincula tu aplicación» aparece un código QR: escanéalo con la aplicación autenticadora. Si estás en el mismo móvil, usa «Ver clave manual».
5. Escribe el código de seis cifras que te da la aplicación y pulsa «Verificar y activar».
6. Guarda los **ocho códigos de recuperación** que aparecen. Solo se muestran esa vez, y cada uno te permite volver a entrar si pierdes el móvil o si olvidas la contraseña. Guárdalos en un gestor de contraseñas, no en el mismo móvil.

![La aplicación autenticadora se vincula una sola vez, escaneando el código](imagenes/acceso-qr.webp)

> El código QR caduca a los 10 minutos y es personal: no lo compartas ni le hagas fotos para mandarlas.

**Si tu empresa usa Tailscale**, que es una red privada, el CRM solo se abre desde ella: antes de nada instálalo en el ordenador o en el móvil desde el que vayas a trabajar, entra con tu cuenta de la empresa y déjalo conectado. En ese caso, en cada aparato solo puede entrar la persona cuya cuenta de Tailscale está conectada.

**Si ya entrabas antes de que hubiera contraseñas**, la primera vez verás «Crea tu contraseña». Elígela y escribe el código que enseña ahora tu aplicación, que sigue siendo la misma.

## Entrar cada día y cuánto dura la sesión
<!-- ruta: /crm | palabras: entrar, codigo, seis cifras, codigo no valido, sesion, caducada, caduca, me ha echado, se cierra, cerrar sesion, salir, inactividad, acceso en pausa, bloqueado, bloqueada, intentos, no me deja entrar, contraseña incorrecta -->
Abre el CRM, escribe tu correo y tu contraseña y pulsa «Continuar». Después escribe el código de seis cifras que enseña tu aplicación autenticadora, que cambia cada 30 segundos, y pulsa «Entrar».

![La entrada de cada día](imagenes/acceso-entrar.webp)

La sesión dura **8 horas como mucho** y se cierra sola tras **30 minutos sin usarla**. Para cerrarla tú, pulsa tu nombre, abajo a la izquierda, y después «Salir»; en el móvil está en «Más». «Salir» cierra tus sesiones en todos tus aparatos.

- **«El correo o la contraseña no son correctos».** El aviso es el mismo falle lo que falle, para no dar pistas a nadie. Revisa las mayúsculas y que el correo sea el de tu cuenta del CRM.
- **El código no vale.** Espera a que la aplicación muestre uno nuevo y escribe ese. Si sigue fallando, comprueba que el móvil tiene la fecha y la hora en automático.
- **«Acceso en pausa».** Tras cinco intentos equivocados hay que esperar cinco minutos.
- **Te pide otra vez el código en mitad del trabajo.** Es normal en las operaciones delicadas, como cambiar permisos, si hace más de 10 minutos que lo escribiste.
- **No carga la página.** Si en tu empresa usáis Tailscale, mira si está conectado: sin él, el CRM no existe para tu equipo.

## Si pierdes o cambias el móvil
<!-- ruta: /crm | palabras: perdido, perder, movil, telefono nuevo, cambio de movil, robado, codigos de recuperacion, recuperar, recuperacion, autenticador, restablecer, no tengo el movil, no puedo entrar -->
1. Entra con tu correo y tu contraseña. En la pantalla del código, abre «He perdido el móvil».
2. Escribe uno de tus ocho códigos de recuperación y pulsa «Vincular otra aplicación».
3. Escanea el QR nuevo con el otro móvil, como la primera vez. Al terminar salen **ocho códigos nuevos**: guárdalos, porque los antiguos dejan de valer.

Si no guardaste los códigos, pide a quien administra el CRM que **restablezca tu acceso**: te pasará un enlace nuevo. No se pierde nada de tu trabajo.

## Si olvidas la contraseña o la quieres cambiar
<!-- ruta: /crm/cuenta | palabras: olvidado, olvide, contraseña, clave, cambiar contraseña, no recuerdo, no me acuerdo, contraseña nueva, recuperar contraseña, codigos nuevos, codigos de recuperacion -->
**Para cambiarla**, entra en **Mi cuenta** y abre «Cambiar la contraseña». Te pide la actual y, si hace más de 10 minutos que lo escribiste, el código del móvil. Al guardarla se cierran tus sesiones en los demás aparatos.

**Si la has olvidado**, pulsa «He olvidado la contraseña» al entrar. Hacen falta el código de tu aplicación y uno de tus códigos de recuperación, y ahí mismo eliges otra. El CRM no manda contraseñas por correo.

**Si tampoco tienes esos códigos**, quien administra el CRM te puede crear un enlace de un solo uso para elegir otra. También te pedirá el código del móvil, así que solo te sirve a ti.

En **Mi cuenta** puedes pedir además «Códigos de recuperación nuevos»: los que tuvieras dejan de valer.

## El menú y la pantalla
<!-- ruta: /crm | palabras: menu, pantalla, donde esta, no veo, no me sale, apartado, modulo, buscar, buscador, lateral, contraer, moverse, navegar, orientarme, numeros amarillos, barra de la izquierda, no me aclaro, donde esta cada cosa -->
![El marco del CRM en el ordenador](imagenes/menu.webp)

1. **Nuevo lead**: da de alta a una persona desde cualquier pantalla.
2. **Buscar contacto**: por nombre, empresa, teléfono, correo o NIF.
3. **Menú**: los apartados, por grupos. El número amarillo dice cuánto te espera: seguimientos para hoy o atrasados, propuestas por revisar y correos sin leer.
4. **Tu cuenta**: tus datos, el tema claro u oscuro y «Salir».
5. **Contraer el menú**, para dejar más sitio a la pantalla.

El menú solo enseña lo que tu perfil permite. Si falta un apartado que necesitas, pídelo a quien administra el CRM.

## Mi cuenta y el aspecto
<!-- ruta: /crm/cuenta | palabras: mi cuenta, mis datos, foto, mi perfil, mi rol, mis permisos, mis sesiones, tema, oscuro, claro, modo oscuro, aspecto, colores, apariencia -->
Pulsa tu nombre, abajo a la izquierda, y entra en «Mi cuenta». Ahí puedes cambiar tu nombre, el correo de contacto, el teléfono y la foto (hasta 100 KB: si es del móvil, redúcela antes); cambiar la **contraseña**; ver **qué te permite tu perfil**, y cerrar tus sesiones abiertas en otros aparatos.

En ese mismo menú eliges el aspecto: «Claro», «Oscuro» o «Auto», que sigue al de tu dispositivo. Se guarda en cada navegador.

Tu rol y tus permisos no los puedes cambiar tú: los decide quien administra el CRM.

## El CRM en el móvil
<!-- ruta: /crm/ajustes/iphone | palabras: movil, telefono, iphone, ipad, android, app, aplicacion, instalar, instalar app, descargar, pantalla de inicio, icono, safari, chrome -->
El CRM funciona igual en el móvil. El menú pasa a una barra inferior y el resto de apartados está en «Más».

![En el móvil: la portada, una ficha y el correo](imagenes/movil-inicio.webp) ![](imagenes/movil-ficha.webp) ![](imagenes/movil-correo.webp)

Para tenerlo como una aplicación, con la conexión a tu CRM activa:

- **En un iPhone o un iPad:** ábrelo en **Safari**, pulsa **Compartir** y después «Añadir a pantalla de inicio». Si aparece «Abrir como app web», déjalo activado.
- **En un móvil Android:** ábrelo en **Chrome** y, en el menú de los tres puntos, pulsa «Añadir a pantalla de inicio» o «Instalar aplicación».
- **En un ordenador:** en Chrome y en Edge, pulsa el icono de instalar de la barra de direcciones. En Safari, usa Archivo y después «Añadir al Dock».

Ábrelo desde el icono nuevo. Estas instrucciones están también en el CRM: pulsa tu nombre y entra en «App y avisos».

## Recibir avisos en el móvil
<!-- ruta: /crm/ajustes/iphone | palabras: avisos, notificaciones, notificacion, push, activar avisos, recibir avisos, que me avise, me avise, avise movil, enterarme, aviso contacto nuevo, aviso correo, solo lo mio, demasiados avisos, quitar avisos, desactivar avisos -->
Cualquier persona con cuenta puede recibir avisos en su móvil o en su ordenador. Cada una activa los suyos y solo gestiona sus dispositivos:

1. Pulsa tu nombre y entra en «App y avisos». En el móvil está dentro de «Más». En un iPhone hay que instalar antes la aplicación y abrirla desde su icono; en Android y en el ordenador no hace falta.
2. Marca de qué quieres enterarte: contactos nuevos, correo, seguimientos o mensajes de WhatsApp. Solo salen las casillas de lo que incluye tu perfil.
3. Pulsa «Activar avisos» y acepta el permiso que te pide el dispositivo.
4. Pulsa «Probar aviso» para comprobar que llega.

Un seguimiento avisa a la hora que elegiste al programarlo y, si se te pasa, otra vez al día siguiente a las 09:00. Si ves fichas de otras personas, elige entre «De todo lo que veo» y «Solo de lo mío: lo que llevo yo o comparten conmigo».

Un aviso solo dice que hay novedades: nunca lleva nombres, asuntos ni importes. Tampoco te avisa de algo que tu perfil no puede ver. Si solo trabajas con proyectos, por ahora no hay avisos para ti.

Para dejar de recibirlos, pulsa «Desactivar» en ese mismo dispositivo.
