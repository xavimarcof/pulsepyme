# Importar y exportar datos

## Importar desde Excel o CSV
<!-- ruta: /crm/datos | permiso: datos.importar | palabras: importar, excel, csv, subir archivo, cargar datos, migrar, traer clientes, plantilla, columnas, otro programa, xlsx | pantallas: /crm/datos | preguntas: ¿Cómo preparo mi Excel?; ¿Puedo deshacer una importación?; ¿Cómo me llevo una copia? -->
Aquí traes tus datos desde un Excel y te llevas una copia cuando quieras. **Nada se guarda hasta el último paso**, así que puedes probar sin miedo.

Se pueden traer clientes, productos, oportunidades, proyectos con sus tareas y facturas históricas.

1. **Tipo de datos.** En **Importar y exportar**, elige qué vas a traer.
2. **Archivo.** Sube tu Excel o CSV. Si empiezas de cero, descarga antes la plantilla.
3. **Configurar.** Comprueba la hoja y la fila de los encabezados.
4. **Columnas.** El CRM relaciona cada columna tuya con un campo suyo. Corrige las que no haya acertado.
5. **Revisar.** Mira cuántas filas son nuevas, cuáles cambian algo que ya existe y cuáles tienen errores.
6. **Confirmar.** Lee el resumen y confirma.
7. **Resultado.** El informe de lo que ha entrado y lo que no.

![El paso 4: relacionar las columnas](imagenes/importar-columnas.webp)

Caben archivos de hasta 20 MB, 20.000 filas y 80 columnas. Se procesan en vuestro servidor y no se mandan a ningún servicio externo.

## Filas repetidas y filas con errores
<!-- ruta: /crm/datos | permiso: datos.importar | palabras: duplicados, repetidos, filas repetidas, errores al importar, corregir fila, ya existe, actualizar datos, omitir, excluir, ya existen, tienen fallos, me avisa -->
![El paso 5: revisar antes de guardar](imagenes/importar-revisar.webp)

- **Con errores:** abre la fila, corrígela ahí mismo o exclúyela. Las demás pueden entrar igual.
- **Ya existe en el CRM:** de entrada se omite. Para cambiarlo, abre «Duplicados y opciones de importación» y elige «Completar solo los campos vacíos» o «Actualizar los campos seleccionados».
- **Solo se parece a otro** (mismo NIF con otro nombre, por ejemplo): queda «Por decidir» y no entra hasta que elijas. Puedes ir fila a fila o usar «Crear todas como nuevas» o «No importar ninguna», que valen para todas a la vez.
- **Repetida en el archivo:** si dos filas son el mismo registro, vale la primera y se dice cuál manda. Si comparten el correo o el código pero el nombre es otro, entran las dos, y la segunda sin ese dato.

Un dato que venga vacío no borra el que ya había, salvo que marques esa opción.

## Deshacer una importación
<!-- ruta: /crm/datos/historial | permiso: datos.restaurar | palabras: deshacer importacion, revertir, me he equivocado al importar, historial de importaciones, quitar lo importado, archivo equivocado, volver atras, retroceder, subi un archivo por error -->
En **Importar y exportar**, abre la importación en «Últimas importaciones» y pulsa «Deshacer esta importación». Si no te sale, pídeselo a quien administra. Las más antiguas están en «Ver todo el historial», donde se buscan por el archivo, el tipo o la persona. Antes de aplicarlo te enseña qué se va a quitar y qué va a volver a como estaba. Lo que hayáis cambiado a mano después se respeta y te lo dice. Un contacto con el que ya habéis hablado por WhatsApp también se queda.

## Los datos de ejemplo
<!-- ruta: /crm/datos/ejemplo | permiso: datos.importar | palabras: datos de ejemplo, ejemplo, prueba, probar, demo, demostracion, empresa inventada, datos inventados, datos falsos, borrar los datos de ejemplo, quitar los ejemplos, limpiar -->
Para probar el CRM sin escribir nada puedes cargar una empresa inventada: doce contactos, sus presupuestos, unos seguimientos, tres proyectos y dos facturas. Se cargan al estrenar el CRM o en «Importar y exportar», en «Cargar datos de ejemplo».

Mientras estén, todas las páginas avisan arriba. Los correos son falsos, así que no se puede escribir a nadie por error, y lo que ya tuvieras no se toca.

Para quitarlos, pulsa «Borrar los datos de ejemplo». Se van de una vez y **lo que hayas creado tú se queda**. Si has cambiado alguno de los inventados o le has añadido algo, te pregunta si también quieres borrarlo.

## Exportar
<!-- ruta: /crm/datos | permiso: datos.exportar | palabras: exportar, descargar datos, sacar listado, excel, copia, backup, llevarme los datos, hoja de calculo, bajar mis datos, bajarme, clientes de un comercial, filtrar por responsable, excel con los clientes -->
En **Importar y exportar**, elige qué quieres sacar, los filtros y el formato, Excel o CSV. Por ejemplo, para los clientes de un comercial, elige su nombre en «Responsable»; en «Estado» se quedan solo los que estén en esa situación. También hay un botón «Exportar» en Contactos, Presupuestos, Proyectos, la agenda y Facturación.

Si usas la IA, pídeselo al asistente: «Hazme un Excel con los clientes de Marta». Te prepara el archivo con esos filtros, y a la IA no se le mandan los datos.

El archivo solo lleva lo que tú puedes ver. Trátalo con cuidado: contiene datos personales de clientes.
