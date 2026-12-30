<p align="center"><img src="docs/imagenes/marca.svg" alt="" width="72"></p>
<h1 align="center">PulsePyme</h1>
<p align="center"><b>El CRM con inteligencia artificial para que una empresa pequeña pueda competir con una grande.</b></p>
<p align="center">
  <a href="https://github.com/xavimarcof/pulsepyme/releases/latest"><img src="https://img.shields.io/github/v/release/xavimarcof/pulsepyme?label=versi%C3%B3n&color=0b6e4f" alt="Última versión"></a>
  <a href="https://github.com/xavimarcof/pulsepyme/actions/workflows/pruebas.yml"><img src="https://img.shields.io/github/actions/workflow/status/xavimarcof/pulsepyme/pruebas.yml?branch=main&label=pruebas" alt="Pruebas"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licencia-AGPL--3.0-0b6e4f" alt="Licencia AGPL-3.0"></a>
</p>
<p align="center"><a href="README.en.md">English</a> · <a href="docs/instalar.md">Instalar</a> · <a href="docs/README.md">Documentación</a> · <a href="CONTRIBUTING.md">Colaborar</a></p>

![La pantalla de inicio, con lo facturado, lo pendiente y lo que hay que atender hoy](docs/imagenes/inicio.webp)

**Las empresas con menos recursos también tienen que poder competir aprovechando la IA.** Para eso está hecho PulsePyme: es gratis, se instala en un minuto y es tuyo de verdad.

Junta clientes, presupuestos, contratos, proyectos, cobros y el correo en un solo sitio y en tu equipo. La inteligencia artificial la eliges tú, y también funciona sin ninguna.

## Pruébalo ahora

En Mac o en Linux, con esto en la terminal:

```bash
curl -fsSL https://raw.githubusercontent.com/xavimarcof/pulsepyme/main/instalar.sh | bash
```

Te pregunta para qué lo quieres, lo pone en marcha y te da un enlace. Al abrirlo puedes empezar con una empresa inventada, para trastear, o con la tuya. En Windows son [dos líneas en PowerShell](docs/instalar.md#windows).

La misma orden sirve para ponerlo en un servidor, con su dominio y su https. **No hace falta saber de servidores**: si no tienes dominio, funciona con la IP.

## La inteligencia artificial, a tu manera

Conéctala en un minuto con tu clave, o usa un modelo en tu propio equipo sin mandar nada fuera. Si un proveedor se queda sin saldo, contesta el siguiente. Y siempre con un tope de gasto: el CRM es gratis, y la IA se la pagas a su proveedor según lo que uses.

<p align="center"><img src="docs/imagenes/ia.webp" alt="Los proveedores de IA que se pueden conectar"></p>

Responde sobre tus clientes, prepara respuestas y presupuestos, lee el correo que llega y propone qué hacer. **Nunca envía, firma ni factura por su cuenta**: propone, y confirmas tú. También se puede manejar desde Claude, ChatGPT u otra aplicación, por [MCP](docs/conectores.md): ahí eliges tú qué puede apuntar sin preguntarte, como una nota o un borrador.

## Se adapta a quien lo usa

La primera vez eliges cuánto quieres ver, y se cambia cuando quieras:

| | |
|---|---|
| **Sencillo** | Lo de cada día y poco más. Explica las palabras raras y te lleva de la mano |
| **Intermedio** | Todo el CRM, con ayudas donde hacen falta |
| **Experto** | Sin explicaciones, con agentes, conectores, límites y permisos a la vista |

![Los tres niveles](docs/imagenes/niveles.webp)

## Qué hace

- **Vender.** Fichas con todo el historial, oportunidades, tablero, agenda y avisos en el móvil.
- **Presupuestos en un paso.** Se preparan con tus tarifas, salen en PDF por correo y se ve si el mensaje ha llegado. Al aceptarse, abren su proyecto.
- **Contratos.** Desde el presupuesto aceptado, con firma en tu pantalla o por un enlace.
- **Cobrar.** Vencimientos, cobros parciales y lo que te deben, de un vistazo.
- **Correo de verdad.** Gmail, Outlook, Hostinger, IONOS y casi cualquier buzón IMAP ([cuáles no](docs/correo.md)): bandeja, hilos, plantillas, reglas y programar envíos, junto a la ficha de cada cliente.
- **Traer lo que ya tienes.** Excel o CSV con cualquier orden de columnas. Lo entiende, te enseña qué va a hacer y se puede deshacer.
- **WhatsApp, por la conexión oficial.** Los clientes escriben al número de la empresa y se les contesta desde su ficha.
- **Con lo que ya usas.** Un formulario para tu web, la agenda sincronizada con Google Calendar en los dos sentidos o a la vista en Outlook y el iPhone, y avisos a [n8n, Make o Zapier](docs/conectores.md) cuando pasa algo.
- **Equipo.** Cada persona ve lo suyo: por apartado, por equipo o solo sus clientes. También gente de fuera, como tu gestoría, con acceso solo a lo que toca.

<p align="center">
  <img src="docs/imagenes/correo.webp" alt="La bandeja de entrada, con varios buzones y lo que toca responder" width="74%">
  <img src="docs/imagenes/movil.webp" alt="La pantalla de inicio en el móvil" width="22%">
</p>

## Tuyo de verdad

- **Un solo programa.** Ni base de datos, ni servidor web, ni diez contenedores. Arranca en un segundo y cabe en 100 MB de memoria.
- **Tus datos no salen sin que tú conectes algo.** Por su cuenta solo pide el certificado del https y mira una vez al día si hay versión nueva. Sin estadísticas, sin cuentas en ningún sitio, sin pantallas de pago.
- **Copias cada noche**, cifradas y comprobadas, en un formato abierto que se abre sin PulsePyme.
- **Seguro de fábrica.** Verificación en dos pasos, https automático y el proceso que guarda tus datos, sin acceso a internet. [Cómo está hecho](docs/seguridad.md).

## Lo que no hace

Mejor saberlo antes:

- **No emite facturas.** Prepara el borrador con todos los datos y lleva la cuenta de las que emites con la aplicación de la AEAT o con tu programa de facturación, que es el que cumple con Hacienda y con Verifactu.
- **Está en español**, y pensado para cómo se trabaja en España: NIF, IVA y euros. Lo demás está por traducir, y [toda ayuda es bienvenida](CONTRIBUTING.md#traducir).
- **WhatsApp es nuevo.** Está probado con un servicio simulado, todavía no con un número real.
- **Es para equipos pequeños.** Está probado con decenas de personas y decenas de miles de fichas, no con miles de personas.
- **Es una beta.** Funciona y tiene miles de comprobaciones automáticas, pero la ha usado poca gente. Haz caso a lo de las copias, y si algo falla, [cuéntalo](https://github.com/xavimarcof/pulsepyme/issues/new/choose).

## Documentación

- **[Instalar](docs/instalar.md)** en tu ordenador, en un servidor o con lo que ya tienes · [Configuración](docs/configuracion.md) · [Copias de seguridad](docs/copias.md)
- **[Manual](manual/)**: cómo se hace cada cosa. Es lo mismo que sabe el asistente, así que también puedes preguntárselo a él.
- **[Seguridad](docs/seguridad.md)** · [Arquitectura](docs/arquitectura.md) · [Conectores](docs/conectores.md)

## Colaborar

Contar un error o una idea ya es mucho. Si programas, está en Rust, sin JavaScript que compilar, y [CONTRIBUTING.md](CONTRIBUTING.md) te lleva de cero a tu primer cambio. Los fallos de seguridad, [en privado](SECURITY.md).

## Licencia

[AGPL-3.0](LICENSE). Úsalo, cámbialo y compártelo, también en tu empresa y también cobrando por instalarlo. Si lo ofreces como servicio con cambios tuyos, tienes que compartir esos cambios.

El nombre PulsePyme y el icono de la P no entran en esa licencia: [qué puedes hacer con ellos](MARCA.md).

Los nombres y los logotipos de otras empresas son suyos y salen solo para que reconozcas cada servicio: [de dónde viene cada uno](docs/logotipos.md).
