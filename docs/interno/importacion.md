# Importar y exportar, por dentro

Para quien vaya a cambiar cómo entra o cómo sale una hoja de cálculo. Cómo se usa está en [el manual](../../manual/10-importar-exportar.md).

La idea de fondo: **perder o pisar un registro en silencio es peor que preguntar.** El programa solo decide solo cuando es seguro.

## El recorrido

| Paso | Dónde | Qué pasa |
|---|---|---|
| 1. Subir | `wizard/start.rs` | El archivo queda en `import-tmp/`, en un borrador de esa persona |
| 2. Leer | `worker.rs` | Un proceso aparte lo convierte en filas sueltas |
| 3. Hoja, encabezados y formato | `wizard/file.rs` | Se elige y se vuelve a leer si hace falta |
| 4. Columnas | `wizard/columns.rs`, `fields.rs` | Se reconocen los encabezados en español, catalán e inglés |
| 5. Revisar | `analysis.rs` y su carpeta | Se comprueba cada fila y se escribe qué se enseña (`revision.jsonl`) y qué se hará (`plan.jsonl`) |
| 6. Confirmar | `apply/write.rs` | Se aplica el plan entero, en una sola escritura |
| Deshacer | `apply/revert.rs` | Se devuelve lo que diga el diario del lote |

Decisiones que lo explican:

- **El archivo lo lee otro proceso** (`pulsepyme import-worker`) con tope de memoria, de CPU, de tamaño y de tiempo. Un ZIP que se infla o un Excel roto solo lo tumban a él. El formato se reconoce por el contenido, nunca por la extensión, y no se ejecutan fórmulas ni macros.
- **El análisis va en otro hilo y no escribe.** Lee una foto fija de la base. En ese hilo no hay persona: `wizard` recoge antes quién es y la lleva, porque lo que se compara depende de lo que alcanza.
- **Guardar es todo o nada.** Va en el hilo principal y en una transacción. Mientras dura, los demás esperan: por eso hay tope de filas.
- **Se deshace con un diario, no restaurando una copia.** Cada lote apunta qué creó, con su huella, y qué campos cambió, con el valor de antes. Al deshacer se borra lo creado si nadie lo ha tocado y se devuelven los campos que siguen como se importaron. Lo demás se conserva y se dice.
- **Nada de memoria retenida ni de escrituras acumuladas.** El asignador se queda con la memoria si no se le pide (`tune`, `relax`), y el núcleo frena en seco a quien acumula mucho sin volcar (`Steady`, `Flushing`). Sin esos cuatro, una importación grande se come la memoria o para el programa un par de segundos.

## Qué obliga a comprobar otra vez

Entre revisar y confirmar pueden cambiar los datos. `analysis::stamp` resume lo que el análisis ha mirado para ese tipo, y nada más: lo que no se ha consultado puede cambiar sin molestar. **Si el análisis empieza a consultar algo nuevo, hay que añadirlo ahí**, o se guardaría con una comprobación caducada.

Además, el registro que se va a actualizar se compara entero, y se vuelve a mirar si la persona lo alcanza.

## De quién es una fila

La regla es la misma para clientes, productos, oportunidades, proyectos y facturas, y está en `analysis/order.rs`. Cada registro y cada fila se reducen a lo mismo (`Thing`): cómo se llama, la clave que es solo suya y la huella de cada dato. El archivo se lee entero antes de decidir ninguna fila, así que el resultado no depende del orden, salvo donde se dice abajo.

| Tipo | Clave que es solo suya | Clave que no lo es |
|---|---|---|
| Clientes | El correo | El nombre con el NIF, el teléfono o la empresa |
| Productos | La referencia | El nombre, si no hay referencias |
| Oportunidades | — | El cliente y el nombre |
| Proyectos | — | El cliente y el nombre |
| Facturas | Serie, número y ejercicio | — |

Un dato **contradice** si lo traen las dos partes y es distinto, se escriba como se escriba. Lo que falta en una de las dos no dice nada.

1. **Es seguro** si coincide la clave y nada la desmiente, o si coincide el identificador externo y lo demás lo confirma. Se omite o se actualiza sin preguntar, según lo elegido.
2. **Es dudoso** si coincide la clave pero algo la contradice, o si solo coincide el identificador. Frente a lo que ya hay en el CRM queda «Por decidir». Dentro del archivo entra como nueva, con un aviso que nombra la otra fila.
3. **Cada registro es de una fila.** Si dos encajan con el mismo, se lo queda la que dice lo mismo y más, o la que lo reconoce por algo más seguro. Si ninguna gana, se deciden las dos.
4. **Un identificador no vale si el propio archivo lo desmiente**: si se repite en registros distintos, o si es el número de línea y al añadir una fila se han corrido todos. Ni sirve para reconocer ni contradice.
5. **La casilla «Cada registro tiene su propio ID externo»** resuelve la duda del punto 2 cuando solo coincide el identificador. La revisión la aconseja solo si serviría de algo.
6. **Se dice todo**: por qué coincide, en qué más y en qué no. Menos lo que la persona no puede ver.

Lo que tiene que seguir cumpliéndose siempre: importar otra vez el mismo archivo no crea ni cambia nada, y lo que se exporta vuelve a su sitio aunque se corrija cualquier columna, porque lleva su «ID PulsePyme» (los proyectos no lo llevan). Lo prueban `analysis/tests/orden.rs`, con los mismos casos en los cinco tipos, y `azar.rs`, con archivos al azar.

Lo que no se puede saber:

- Con la clave única repetida en dos filas distintas vale la primera: ahí sí cuenta el orden.
- Si dos fichas son de la misma empresa, un proyecto exportado con el nombre de la empresa da error al volver y pide el NIF o el correo del cliente.
- La primera factura de un año, igual que la del anterior y sola en el archivo, se toma por aquella con la fecha corregida.

## Reglas que sorprenden

- **Vaciar es para lo que llega vacío.** Un dato mal escrito, un error de Excel o una columna que no viene conservan lo que hubiera, también con la casilla de vaciar.
- **Los valores por defecto son para lo que se crea.** En lo que ya está, un dato que falta se deja como está.
- **Un guion no es un identificador**, ni cualquier texto hecho solo de signos.
- **«Código cliente» no es el identificador de una factura**: es el de su ficha, y no se asocia solo.
- **El NIF lo comparten las personas de una empresa.** Solo dice de quién es una fila si nada más lo dice.
- **El cero de un código postal se recupera** (las hojas de cálculo se lo comen), pero no si se sabe que es de otro país.
- **Una fila sin apellidos no recorta el nombre** que ya tiene la ficha.
- **Una factura importada es un registro de consulta.** No numera, no genera borradores ni suma en las cifras de facturación (`facturas_historicas`).
- **Lo que trae la fila y no entra** queda en el informe del lote. En las observaciones, solo si no es un dato con permiso propio: las observaciones las lee más gente.

## Permisos

Hacen falta dos «Importar»: el de Importación y exportación y el del módulo donde va el dato (`import::kind_may`). Con eso se crea. Lo que ya hay solo se toca si la persona lo alcanza (`import::card_may`), y se mira dos veces, al comprobar y al guardar.

- **Si no alcanza la ficha, la fila se omite sin decir con qué coincide.** Ni nombre ni enlace, tampoco en el informe. Si solo se parece (mismo teléfono, por ejemplo), no se avisa y entra como nueva, igual que al darla de alta a mano.
- **Un campo que no ve** no se compara, no se escribe y no se ofrece (`records::visible`). Ni siquiera se dice que estaba vacío. En un registro nuevo sí se guarda, porque lo aporta ella.
- **Importar no salta los permisos de la ficha.** Elegir responsable pide «Asignar»; cambiar la fase, lo mismo que a mano; el correo que pone quien solo ve lo suyo queda pendiente de aprobar. Cada regla es una función de `src/import.rs`, y la usan la comprobación y el guardado.
- **El historial** (`history.rs`) enseña las importaciones de lo que se ve en toda la empresa y las de uno mismo. El diario se guarda completo: lo que se recorta es la lectura, campo a campo.
- **Deshacer** pide «Restaurar» y poder importar ese tipo. Lo que no se alcanza se conserva y queda pendiente para otra persona.
- **Exportar** saca lo que la persona ve, y nada más. En CSV, una celda que empiece como una fórmula se neutraliza.

## Límites

| | |
|---|---|
| Archivo | 20 MB, 20.000 filas, 80 columnas, 4.000 letras por celda |
| El proceso lector | 128 MB de memoria, 25 s de CPU, 60 s en total, 96 MB de salida |
| Borradores | 2 por persona; caducan a las 2 horas sin tocarlos |
| Un solo trabajo pesado a la vez | Leer o comprobar. Los demás esperan |
| Contactos en total | 30.000 |
| Productos, facturas históricas, proyectos | 20.000, 30.000 y 2.000 |
| Lo que no entra y se guarda en el informe | 200 letras por dato, 2 MB por lote |

Están en `wizard.rs`, `worker.rs`, `analysis.rs` y `apply/write.rs`. El techo lo pone la memoria: antes de subir uno, mídelo con `tests/importacion/rendimiento.py`, y en un disco de verdad. En `/tmp`, si es memoria, el frenazo del núcleo no se ve.

Un archivo sin fila de encabezados no se admite.

## Añadir un campo

En `fields.rs`, el campo y las palabras con las que se reconoce su columna; en `records.rs`, cómo se lee, cómo se escribe y quién lo ve; en `export/gather.rs`, para que salga. Si sirve para reconocer un registro, en el `SHAPE` de su tipo y en `stamp`.

## Las pruebas

- `cargo test import`: valores, columnas, de quién es cada fila y permisos. `PULSEPYME_AZAR=20` prueba veinte veces más archivos al azar.
- `python3 tests/importacion.py`: de punta a punta, con una instancia por prueba. Con una palabra detrás, solo las que la lleven en el nombre.
- `python3 -B tests/permisos.py importar` y `… historial`: quién puede qué, contra el servidor.
- `tests/importacion/visual.cjs`: el asistente en un navegador.
