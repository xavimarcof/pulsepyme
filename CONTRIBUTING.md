# Colaborar

Gracias por querer echar una mano. No hace falta programar: un error bien contado, una frase que no se entendía o una captura de cómo lo haces hoy en tu empresa ayudan tanto como el código.

## Contar algo

- [Un error](https://github.com/xavimarcof/pulsepyme/issues/new?template=error.yml) · [Una idea](https://github.com/xavimarcof/pulsepyme/issues/new?template=idea.yml) · [Una pregunta](https://github.com/xavimarcof/pulsepyme/discussions)
- Un fallo de seguridad, [en privado](SECURITY.md).

Antes de ponerte con un cambio grande, ábrelo como idea. Así no trabajas para nada si va por otro lado.

## Ponerlo en marcha para programar

Hace falta [Rust](https://rustup.rs) (el estable), un compilador de C, `cmake` y Python 3 con el módulo `cryptography`. Funciona en Linux, y en Windows dentro de WSL.

```bash
git clone https://github.com/xavimarcof/pulsepyme && cd pulsepyme
cargo run --release
```

Y se abre en <http://localhost:8080>, con el enlace que sale en la terminal. Los datos quedan en `~/.local/share/pulsepyme`; para tener otros, `PULSEPYME_DATOS=/ruta/que/quieras`. No hay nada que compilar aparte: el estilo y los iconos van dentro del programa.

La primera compilación tarda varios minutos. Las siguientes, menos de uno con `cargo check`.

## Antes de mandarlo

```bash
./verificar.sh          # todo: formato, pruebas y el recorrido completo. Cerca de una hora
./verificar.sh rapido   # solo formato y pruebas de Rust
```

Las pruebas usan datos inventados y no llaman a nadie de fuera: el correo, Google y las IA tienen su simulador.

## Cómo se escribe aquí

**En la pantalla.** Se habla de tú, con frases cortas y palabras de la calle. Un error dice qué ha pasado y qué hacer. Si hace falta explicar un botón, casi siempre es que el botón está mal puesto. Todo tiene que funcionar en un móvil de 320 píxeles, con teclado y sin JavaScript, salvo lo que sin él no puede existir.

**En el código.** Los nombres propios, en inglés; los comentarios y lo que ve la gente, en español. Los comentarios dicen por qué, no qué. Tres capas que las pruebas vigilan (`tests/capas.rs`): los datos en `store`, lo que se decide en el módulo y lo que se pinta en `pages`. [docs/arquitectura.md](docs/arquitectura.md) dice dónde va cada cosa.

**Las dependencias.** Pocas y con motivo. Este programa guarda datos de otras personas: cada biblioteca es alguien más en quien confiar.

**Nunca** datos reales, ni en pruebas ni en capturas. Usa `demo.example`, que no es de nadie.

## Traducir

La interfaz está solo en español y los textos están dentro de las pantallas. Sacarlos para poder traducirlos es el primer paso, y es un trabajo grande: si te animas, [cuéntalo antes](https://github.com/xavimarcof/pulsepyme/discussions) y lo pensamos.

## Licencia

Lo que aportas se publica con la misma licencia que el proyecto, [AGPL-3.0](LICENSE). Sigue siendo tuyo; no se firma ningún acuerdo aparte.
