# Equipo y permisos

## Cómo funcionan los perfiles
<!-- ruta: /crm/ajustes/equipo | palabras: rol, roles, perfil, permisos, alcance, que puede hacer, que ve cada uno, departamento, equipo, propietario, administrador, comercial, que puede hacer cada uno, que son los perfiles -->
Cada persona tiene un **rol**, que dice dos cosas: qué puede hacer y hasta dónde llega.

- **Qué puede hacer:** ver, crear, editar, enviar, descargar… en cada apartado.
- **Hasta dónde llega:** solo lo suyo, lo suyo y lo compartido, lo de su equipo, lo de su departamento o lo de toda la empresa.

Hay roles preparados: Propietario, Administrador, Director comercial, Comercial, Facturación, Contabilidad, Responsable de proyectos, Trabajador, Atención al cliente, Marketing y Solo lectura. En «Roles y permisos» se ajustan todos menos Propietario y Administrador, y se crean otros a partir de cualquiera.

![Equipo y permisos](imagenes/equipo.webp)

## Dar de alta a una persona
<!-- ruta: /crm/ajustes/equipo/usuarios/nuevo | permiso: usuarios.crear | palabras: nuevo usuario, crear usuario, añadir usuario, dar de alta usuario, empleado, trabajador nuevo, compañero nuevo, invitar, invitacion, enlace de invitacion, acceso para -->
1. En **Equipo y permisos**, pulsa «Nuevo usuario».
2. **Datos personales.** Escribe el nombre y, en «Correo con el que va a entrar», el correo que usará para identificarse. Si entráis por Tailscale, tiene que ser el de su cuenta de Tailscale. No lo confundas con el «Correo de contacto».
3. **Perfil.** Elige el rol. Debajo se lee qué permite.
4. **Equipo y responsable**, si procede. Este paso y el siguiente se pueden saltar.
5. **Personalizar permisos**, solo si el rol no encaja del todo.
6. **Resumen e invitación.** Deja marcada la invitación y pulsa «Crear usuario». Copia el enlace que aparece y pásaselo.

![Nuevo usuario, paso 1](imagenes/usuario-nuevo.webp)

El enlace se muestra **una sola vez**, sirve una vez y caduca a los 7 días. Si se pierde, crea otro en su ficha, con «Generar un enlace de invitación nuevo». Si entráis por Tailscale, esa persona tiene que estar antes en la red de la empresa. Si entráis por internet, el enlace le sirve a quien lo abra primero: pásaselo solo a ella.

Con el enlace, cada persona elige su contraseña y vincula su aplicación autenticadora. Tú no la ves ni la puedes consultar.

> El CRM no pide ni manda contraseñas por correo. Si te llega un mensaje que lo hace, desconfía.

## Cambiar lo que puede hacer una persona
<!-- ruta: /crm/ajustes/equipo | permiso: usuarios.asignar | palabras: cambiar rol, cambiar permisos, dar permiso, quitar permiso, denegar, permisos efectivos, ver como, comprobar permisos, no puede ver, darle acceso, que pueda ver mas, ampliar permisos, que pueda ver tambien -->
Abre su ficha en **Equipo y permisos**:

- **Cambiar de rol:** elígelo en «Rol principal» y pulsa «Cambiar rol».
- **Un ajuste suelto:** en «Permisos personalizados», cada permiso puede quedar como el rol, permitido o denegado. Lo denegado gana siempre. Pulsa «Guardar permisos de esta persona».
- **¿Por qué puede o no puede?** «Permisos efectivos» explica de dónde sale cada uno.

Para comprobarlo, usa **Ver como**: te enseña el CRM como lo ve esa persona, sin poder cambiar nada. No enseña su buzón personal, su cuenta ni el asistente. Una barra lo recuerda, y caduca a los 30 minutos.

Los cambios valen desde el momento en que los guardas. Te pedirá el código del móvil si hace más de 10 minutos que lo escribiste. Nadie puede ampliarse los permisos a sí mismo ni dar más de los que tiene.

## Cuando alguien se va o pierde el acceso
<!-- ruta: /crm/ajustes/equipo | permiso: usuarios.archivar | palabras: baja, dar de baja, despedir, se va, suspender, archivar usuario, eliminar usuario, borrar usuario, reasignar, restablecer acceso, perdio el movil, olvido la contraseña, reactivar, vacaciones, trabajador se va, deja la empresa, sus clientes -->
Todo está en su ficha, en **Equipo y permisos**:

- **Ha olvidado la contraseña:** abre «Ha olvidado la contraseña» y crea el enlace para que elija otra. Hasta que lo use no cambia nada, y le pedirá el código de su aplicación.
- **Ha perdido el móvil:** «Restablecer su acceso». Borra su contraseña, desvincula su aplicación y crea un enlace nuevo de un solo uso.
- **Estará fuera un tiempo:** «Suspender». Deja de poder entrar en ese instante, y a su móvil no le llegan más avisos. Al volver, pulsa «Reactivar con un enlace nuevo»: tendrá que elegir otra contraseña, vincular otra vez su aplicación y activar de nuevo los avisos.
- **Ya no trabaja aquí:** «Archivar». Desaparece de las listas y su historial se conserva.

Al suspender o archivar, pasa sus clientes y proyectos a otra persona con «Reasignar sus registros». Si tiene correos programados, saldrán a su hora: el CRM te lo dice antes, por si quieres cancelarlos. Las personas no se borran: así se sabe siempre quién hizo cada cosa.

## Quién puede entrar: dominios y empresas de fuera
<!-- ruta: /crm/ajustes/equipo/dominios | permiso: seguridad.ver | palabras: dominio, dominios, quien puede entrar, quien puede acceder, solo mi empresa, limitar acceso, restringir, correo de la empresa, gente de fuera, externo, externos, gestoria, asesoria, colaborador, autonomo, proveedor, empresa externa, solo un modulo, dar acceso a alguien de fuera -->
En **Equipo y permisos → Quién puede entrar** decides con qué correos se puede usar tu CRM. Tener un correo admitido no basta: además, hay que dar de alta a cada persona.

**Los dominios de tu empresa.** Al principio se admite cualquiera. Escribe en «Dominios que pueden entrar» lo que va detrás de la arroba, por ejemplo `tuempresa.es`, uno por línea, y pulsa «Guardar los dominios». Desde ese momento, con otro correo no se puede entrar ni dar de alta a nadie. Si alguien que ya tiene cuenta se quedaría fuera, el CRM te dice quién antes de guardar nada.

![Los dominios de la empresa y una gestoría que solo ve las facturas](imagenes/quien-entra.webp)

**Una empresa de fuera**, como una gestoría o un colaborador:

1. Abre «Dar acceso a una empresa de fuera» y escribe su nombre.
2. En «Correos de su gente», pon su dominio, si es suyo, o el correo completo de cada persona.
3. Elige, apartado por apartado, si puede «Solo ver» o «Ver y trabajar». Lo que dejes en «No» no existe para ellos.
4. Decide si ve solo las fichas que le asignes o todas, y si puede ver los importes. Pulsa «Dar acceso».
5. Da de alta a cada persona con «Dar de alta a una persona».

Lo que elijas es también su **tope**: aunque alguien le cambie el rol o le añada permisos, no pasará de ahí. La administración del CRM no se puede abrir a nadie de fuera. Con «Quitar esta empresa», su gente deja de entrar en ese instante y lo que haya hecho se conserva.

> Si usas un correo gratuito, como los de gmail.com, no lo pongas como dominio de tu empresa: lo puede tener cualquiera. Añade la dirección completa de cada persona.

## Sesiones abiertas y registro de actividad
<!-- ruta: /crm/ajustes/equipo/seguridad | permiso: seguridad.ver | palabras: sesiones, quien esta conectado, cerrar sesiones, doble factor, registro de actividad, auditoria, quien cambio, quien borro, historial de cambios, quien cambio una ficha, quien ha hecho, quien ha entrado, que ha tocado cada uno -->
**Sesiones y seguridad** enseña quién está dentro, quién tiene ya su contraseña y su doble factor, las invitaciones que siguen en vigor y quién lleva 30 días sin entrar. Desde ahí se cierra una sesión o todas.

**Registro de actividad** guarda quién hizo qué y cuándo: accesos, cambios de permisos, exportaciones… Se busca por persona, acción o detalle, y no se puede modificar.
