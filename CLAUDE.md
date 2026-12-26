# PulsePyme

CRM en español para autónomos y pequeñas empresas. Un solo programa en Rust: pinta las páginas en el servidor y guarda en `redb`. Este archivo es público, como todo el repositorio.

## Órdenes

```bash
cargo check                 # lo rápido, mientras se programa
cargo run --release         # http://localhost:8080
./verificar.sh rapido       # formato, pruebas de Rust y recorrido básico: antes de cada commit
./verificar.sh              # todo, cerca de una hora: antes de publicar
git config core.hooksPath .githooks   # una vez por copia: no deja subir claves ni bases de datos
```

`PULSEPYME_DATOS=/otra/carpeta` para no tocar unos datos de verdad.

## Antes de tocar

- [docs/arquitectura.md](docs/arquitectura.md): dónde está cada cosa y, en «Antes de cambiar nada», las reglas que se rompen sin dar error. Léelas si cambias datos, permisos, contratos o correo.
- [docs/interno/](docs/interno): correo, permisos, importación e IA.
- [CONTRIBUTING.md](CONTRIBUTING.md): cómo se escribe, en pantalla y en el código.

## Lo que no se negocia

- **Ningún dato real**, ni en pruebas, ni en capturas, ni en commits: personas inventadas y dominios `.example`.
- Una dirección nueva lleva su regla en `src/perms.rs`. Sin ella contesta 404.
- Nada de fuera se pinta sin `web::esc`.
- La IA propone y una persona confirma: nunca envía, firma, factura ni cobra.
- Tres capas: datos en `store`, lógica en el módulo, pantalla en `pages`. Lo vigila `tests/capas.rs`.
- Todo funciona en un móvil de 320 px, con teclado y, salvo lo imposible, sin JavaScript.
- Si cambia una pantalla, cambia su apartado en `manual/`: es lo que contesta el asistente.
- Dependencias nuevas, solo con un motivo de peso.

## Publicar una versión

La misma versión en `Cargo.toml` y en `CHANGELOG.md`, y una etiqueta `vX.Y.Z` (o `vX.Y.Z-beta.N`). `.github/workflows/version.yml` hace el resto.
