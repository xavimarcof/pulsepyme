# Equipo y permisos, por dentro

Para quien vaya a cambiar quién ve qué. Lo que trae cada perfil de fábrica está en [perfiles](../perfiles.md); cómo se usa, en [el manual](../../manual/11-equipo.md).

| Archivo | Qué hay |
|---|---|
| `perms.rs` | **La única fuente de verdad**: módulos, acciones, alcances, dependencias, los doce perfiles y la regla de cada dirección. No lee ni escribe nada |
| `team.rs` | Las preguntas que hace el resto del programa sobre quien pide |
| `org.rs` y su carpeta | El directorio: personas, roles, equipos, invitaciones, solicitudes y registro de actividad. Sus operaciones, en `org/ops/` |
| `people.rs` y su carpeta | Las pantallas, la matriz que se edita (`matrix`), lo que pasa después de un cambio (`effects`) y las peticiones por el asistente (`assistant`) |
| `guard.rs` | Lo que se comprueba antes de llegar a una pantalla |
| `auth.rs` y su carpeta | Contraseña, código, enlaces y sesiones |

## El modelo

Un permiso es **módulo + acción + alcance**. Un rol es una tabla con esos alcances (`Cells`) y, aparte, los campos que oculta.

- **Módulos** (44) y **acciones** (16). Cada módulo declara solo las acciones que existen de verdad en él (`Info::acts`): la pantalla no ofrece casillas sin efecto.
- **Alcances** (6): sin acceso, solo lo suyo, lo suyo y lo compartido, su equipo, su departamento, toda la empresa. Cada uno incluye los anteriores. Se guardan por acción: se puede ver todo y editar solo lo propio.
- **Módulos sin alcance.** Muchos son de toda la empresa o de nadie. Tres de ellos cambian registros que sí lo tienen (Tareas, Vencimientos y Por revisar): llegan hasta donde llegue «Editar» en el módulo del registro o, si no se puede editar ninguno, hasta donde llegue «Ver» (`team::measure`).
- **Dependencias** (`Info::needs`). Editar sin ver no tiene sentido. Al leer, lo que no se sostiene se quita (`normalized`); en el editor, lo que falta se añade (`completed`), y se dice.
- **Importes.** «Consultar importes» es una acción con su propio alcance, que nunca pasa del de «Ver».
- **Campos ocultables** (2): información fiscal, y notas internas y actividad.

### Cómo se calcula lo de una persona

`Org::effective` parte de lo que dice su rol, pone encima los ajustes de la persona (que también pueden quitar) y, al final, retira lo que no se sostiene por las dependencias. A quien tiene la propiedad no se le recorta nada. A quien viene de una empresa de fuera se le recorta todo al rol de esa empresa, que es también su tope: ni un ajuste personal ni otro rol lo pasan.

El resultado vive en memoria (`org::live`) y se cambia entero en cuanto se guarda. Por eso quitar un permiso vale desde la petición siguiente.

## Las tres comprobaciones

Esconder un botón es comodidad. Lo que protege es esto, y va siempre en el servidor:

1. **Quién es** (`guard.rs`): la sesión, o la cabecera de Tailscale en una red privada. Un `POST` tiene que venir de una página del propio CRM.
2. **La dirección** (`perms::route`). Una tabla con lo que pide cada una. **La que no está en la tabla contesta 404 a todos**, y `todas_las_rutas_tienen_regla` falla si falta alguna.
3. **El registro y el campo**, en la lógica. La dirección solo dice que se puede en algún registro; aquí se mira en este:

| Pregunta | Función |
|---|---|
| ¿Puede hacerlo en algún registro? | `team::can(m, a)` |
| ¿Y en esta ficha? | `team::on(m, a, &ficha)` · `team::card(a, &ficha)` para la propia ficha |
| ¿La ve? | `team::sees(&ficha)`. Si no, 404: para esa persona no existe |
| ¿Ve su importe? | `team::priced(m, &ficha)`, o pintarla dentro de `team::with_money_of` |
| ¿Puede ver una suma? | `team::sums(m)` |
| ¿Ve este campo? | `team::shows(Field::…)` |

Listas, buscador, tablero, informes, PDF, avisos, exportaciones, asistente y conectores salen todos de la misma lista ya filtrada. Así los contadores cuentan solo lo que se ve.

## Lo que no se puede hacer aunque se tenga permiso

Está en `org/ops/rules.rs` y vale igual desde la pantalla, el asistente o un conector:

- Nadie da más de lo que tiene (`may_grant`), ni toca su propia cuenta, ni la de alguien con más permisos (`may_touch`).
- A un propietario solo lo toca otro. Quien estrenó la instalación (`Org::root`) no se puede suspender ni degradar: cede la propiedad ella misma. Siempre queda un propietario activo.
- Una jerarquía no puede dar la vuelta sobre sí misma.
- **Lo delicado pide el código otra vez** (`Op::critical`), si no se ha dado en los últimos 10 minutos: cambiar permisos o roles, restablecer un acceso, decidir quién puede entrar, aprobar una solicitud…

Todo cambio pasa por `org::apply`: se prueba sobre una copia, y el directorio y su apunte en el registro se guardan en la misma escritura. Lo de fuera del directorio (cerrar sesiones, retirar claves, pasar registros a otra persona) se hace después, en `people/effects.rs`.

## Entrar

- **Tres pasos**: correo y contraseña, código y sesión. El aviso es el mismo falle lo que falle, y tarda lo mismo: si no hay nadie con ese correo se compara con una huella inventada. En una prueba en el propio ordenador, quien no ha vinculado la aplicación entra solo con la contraseña.
- **Contraseñas**: argon2id, de una en una y con cola, para que probar muchas no tumbe el programa.
- **Intentos**: cinco fallos, cinco minutos. Se cuentan por correo y, aparte, por cada navegador en el que esa persona ya ha entrado: quien insiste con un correo ajeno no deja fuera a su dueño.
- **Sesiones**: 8 horas, o 30 minutos sin usarla. Solo en memoria.
- **Invitaciones**: un enlace que vale una vez y 7 días. Se guarda su huella, nunca el enlace.
- **Dominios admitidos** (`org/entry.rs`): **no dan acceso a nadie**. Deciden a quién se puede dar de alta y quién deja de poder entrar.
- **Empresas de fuera**: un nombre, sus dominios o correos y un rol que es su tope. Lo que administra el CRM no se les puede abrir (`lendable`).

## El asistente y los conectores

- **El asistente** entiende «dale acceso a Marta a facturación» con reglas fijas, sin preguntar a ningún modelo. Nunca lo aplica: deja una solicitud, y al aprobarla se comprueba otra vez con los permisos de quien aprueba. Caduca a las 24 horas. El texto de un correo o de una ficha no llega nunca a este intérprete.
- **Un conector** puede lo que coincida en cuatro cosas: lo que puede su titular, a qué registros llega, lo que se marcó en la clave y lo que pide cada herramienta (`mcp::permitted`, una lista cerrada). Si el titular pierde el acceso, la clave deja de valer al instante. Las dos herramientas de equipo no vienen marcadas y, como mucho, dejan una solicitud.
- **Lo que hace el programa solo**, como revisar el correo, actúa como `Principal::Agent(None)`: ve todo, pero solo puede lo que diga `team::may_change`, donde no hay nada de personas ni de permisos.

## El registro de actividad

Cada apunte lleva la huella SHA-256 del anterior: borrar o cambiar uno rompe la cadena, y se comprueba al abrir la pantalla y al restaurar una copia. Se anotan los cambios, los accesos y las **escrituras** denegadas. Las lecturas denegadas no, para que nadie llene el registro abriendo direcciones. Nunca se anotan contraseñas, códigos, claves ni enlaces.

## Trampas

- **Una suma delata lo que falta.** Quien ve unos importes sí y otros no, no ve ningún total. Lo mismo con un contador o con «3 resultados» en un buscador.
- **Un dato de un módulo que sale en la pantalla de otro** pide los permisos de los dos. El saldo de un cliente en el centro de mando pide Cobros.
- **Un buscador compara solo con lo que la persona ve.** Si tiene oculto el NIF, buscar uno no encuentra a nadie.
- **Una vista previa («Ver como») no es una sesión**: la petición sigue siendo de quien mira, con el recorte de los dos (`Grant::observer`). No se escribe ni se descarga nada, y caduca a los 30 minutos. Una pantalla nueva con datos personales de quien mira va en `people::preview_allows`.
- **Compartir una ficha** no sirve con quien tiene «solo lo suyo»: la pantalla lo dice y el servidor lo rechaza.
- **Un correo repetido confirma que existe.** Al dar de alta a alguien con el correo de una ficha que no se ve, se contesta que no se puede usar. No dice de quién es, pero sí que está. Es el precio de no duplicar fichas.
- **Quien crea sin ver toda la empresa se queda de responsable**: si no, perdería de vista lo que acaba de crear.

## Las pruebas

`python3 -B tests/permisos.py` recorre cada perfil por cada pantalla y manda cada operación sobre un registro propio y otro ajeno. Falla si aparece una dirección o una operación que no está en su inventario. Con un nombre detrás (`importar`, `historial`…) lanza solo ese bloque.
