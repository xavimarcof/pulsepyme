# Cómo está protegido

Para quien va a meter aquí los datos de sus clientes, y para quien quiera comprobarlo.

## Quién entra

- **Correo, contraseña y un código de seis cifras** que cambia cada 30 segundos, siempre. La única excepción es la prueba en tu propio ordenador, a la que no llega nadie más: ahí cada persona puede dejar el código para luego. Al pasarla a internet, quien no lo tenga no entra solo con la contraseña: necesita un enlace creado en el servidor.
- Las contraseñas se guardan pasadas por Argon2id, que es lento a propósito. Los códigos no valen dos veces. Tras cinco fallos hay que esperar, y la entrada frena además a quien insiste desde un mismo sitio.
- La sesión se cierra a las 8 horas, o a los 30 minutos sin usarla. Lo delicado (permisos, accesos, la clave de las copias) vuelve a pedir el código.
- No hay registro abierto. Se entra con un enlace de invitación, que vale una vez, y quien administra puede limitar de qué dominios se invita.
- El primer enlace, el que crea la cuenta de quien manda, solo se consigue desde el propio servidor.

## Qué ve cada persona

Cada perfil tiene permisos por apartado, y dentro de cada uno, si ve lo de todos, lo de su equipo o solo lo suyo. Los importes y los márgenes se pueden ocultar aparte. Se comprueba en el servidor en cada petición: esconder un botón es comodidad, no seguridad. Lo que no tiene regla no existe para nadie, y las pruebas exigen que cada dirección tenga la suya.

La IA y los conectores no tienen permisos propios: ven lo que ve quien pregunta, o lo que se les haya dado, que siempre es menos. **Ninguna IA puede enviar, firmar, facturar ni cambiar permisos por su cuenta**: prepara, y confirma una persona.

## Qué puede tocar cada proceso

PulsePyme es un solo programa que se reparte en varios procesos. Cada uno de estos se encierra al empezar, antes de leer nada de fuera, con [landlock](https://landlock.io) y seccomp. El único que no se encierra es el que los arranca a todos y hace las copias, que no escucha a nadie de fuera:

| Proceso | A internet | Tus datos | Contraseñas del correo | Certificado |
|---|---|---|---|---|
| Entrada: pone el https y pasa las peticiones | sí | no | no | sí |
| CRM: las pantallas y los datos | **no** | sí | no | no |
| Buzones, Google: hablan con el correo | sí | no | sí | no |
| Uno por cada consulta a una IA | sí | solo lo que se le pregunta | no | no |
| Uno por cada aviso al móvil | sí | solo el aviso, cifrado | no | no |
| Uno por cada aviso a otro programa (n8n, Make, Zapier…) | sí | solo ese aviso | no | no |
| Uno por cada mensaje de WhatsApp | sí | solo ese mensaje, y la clave de Meta | no | no |

Que el proceso con tus datos no pueda abrir una conexión no depende de que esté bien programado: se lo impide el núcleo del sistema. Eso reduce lo que se puede hacer con un fallo; no lo deja en nada:

- Quien encontrara uno en la entrada no podría abrir los archivos, pero sí ver lo que pasa por ella mientras tanto: también las contraseñas y las pantallas de quien entrara en ese rato.
- Quien encontrara uno en las pantallas no podría conectar con donde quisiera, pero sí pedir lo mismo que pide el CRM: que se mande un correo o un WhatsApp, que se consulte a una IA que tengas conectada o que se avise a otro programa.

landlock necesita Linux 5.13 o posterior. En uno más antiguo se sigue sin él, y `pulsepyme estado` y Ajustes lo dicen; seccomp no es opcional.

Con Docker va además sin permisos especiales, con el sistema de archivos de solo lectura y sin poder ganar privilegios. Sin Docker, el servicio de systemd hace lo mismo.

## Qué va cifrado

- La conexión, con TLS 1.2 o 1.3, y con intercambio de claves resistente a ordenadores cuánticos cuando el navegador lo admite.
- Las semillas de los códigos, las contraseñas del correo, los permisos de Google y Microsoft y las claves de las IA y de WhatsApp, con claves que se crean en tu equipo.
- Las copias de seguridad, enteras, en formato [age](https://age-encryption.org).

**Los datos en el disco no van cifrados.** Quien tenga acceso de administración a tu servidor, o se lleve el disco, puede leerlos. Si eso te preocupa, cifra el disco: lo ofrece casi cualquier proveedor.

## El correo que llega

Es lo más peligroso que entra. El HTML se limpia y se enseña en un marco aislado, sin programas ni formularios. Las imágenes de fuera no se cargan hasta que lo pides, porque avisan a quien las manda. Los adjuntos se descargan, no se abren, y si pones ClamAV se analizan. Lo que dice un correo nunca es una orden para la IA.

## Lo que llega por WhatsApp

Meta llama a una dirección del CRM que está abierta, así que lo que no viene firmado con la clave secreta de vuestra aplicación no se lee. Los archivos pasan por los mismos filtros que los del correo: uno que no es lo que dice ser no se entrega. Lo que os escribís pasa por los servidores de Meta, como en cualquier WhatsApp de empresa.

## Contra qué no puede protegerte

- Un servidor al que ya ha entrado otra persona.
- Un móvil o un ordenador con programas espía desde el que alguien entra.
- Que alguien del equipo con permiso para ver los datos los cuente.
- Perder a la vez el equipo y la clave de las copias.

## Avisar de un fallo

En privado, como explica [SECURITY.md](../SECURITY.md).
