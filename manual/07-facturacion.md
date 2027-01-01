# Facturación, cobros e informes

## Qué hace el CRM con las facturas, y qué no
<!-- ruta: /crm/cobros | palabras: factura, facturas, facturar, emitir factura, hacienda, aeat, verifactu, validez fiscal, numero de factura, borrador de factura, hacer factura, cuanto me deben, quien me debe dinero, deuda, dinero que me deben, deuda | pantallas: /crm/cobros | preguntas: ¿Cómo hago una factura?; ¿Cómo apunto un cobro?; ¿Quién me debe dinero? -->
Aquí llevas la cuenta de lo que te deben y de lo que has cobrado. **El CRM no emite facturas**: prepara los datos, la factura se hace fuera y después se apunta aquí.

Fuera quiere decir en la aplicación de la Agencia Tributaria o en vuestro programa de facturación. Después se registra aquí para llevar la cuenta de lo que se debe y lo que se cobra.

Por eso los PDF que salen de esta pantalla llevan la palabra **borrador** y no tienen validez fiscal: no se los mandes al cliente como factura.

![Facturación y cobros](imagenes/cobros.webp)

1. **Totales**: neto a cobrar, cobrado, saldo sin confirmar o pendiente, y vencido.
2. **Por facturar y en preparación**: presupuestos aceptados sin factura registrada.
3. **Facturas registradas**, con su saldo y su vencimiento.

El buscador, debajo de los totales, encuentra por el cliente, el número del presupuesto o el de la factura.

## Preparar y registrar una factura
<!-- ruta: /crm/cobros | permiso: facturacion.crear | palabras: preparar factura, registrar factura, ficha fiscal, nif, razon social, irpf, retencion, fecha de emision, vencimiento, referencia, anotar factura, factura emitida, otro programa -->
1. En **Facturación y cobros**, busca el presupuesto en «Por facturar y en preparación» y abre «Ficha fiscal y facturación».
2. Escribe los datos fiscales del cliente: nombre o razón social, NIF y domicilio completo. Añade la fecha de la operación y la retención de IRPF **en euros** (0,00 si no hay). Pulsa «Guardar preparación».
3. **Emite la factura fuera del CRM** con esos datos.
4. Vuelve a la ficha fiscal y, en «Registrar factura emitida», escribe el vencimiento, el importe a cobrar (el total menos la retención), la serie y el número, y la fecha de emisión. Marca la casilla y pulsa «Confirmar registro». Si tu programa redondea el IVA de otra manera y baila algún céntimo, pon el importe de la factura: es el que vale.
5. Si quieres, guarda el PDF definitivo, de hasta 5 MB, con «Archivar PDF». Se guarda tal cual y no se puede sustituir.

![Preparar los datos de una factura](imagenes/factura.webp)

Si el formulario no aparece, faltan los datos fiscales de vuestra empresa en **Ajustes → Empresa**.

¿La registraste por error? Si lo hiciste sin preparar la ficha fiscal y aún no tiene cobros ni PDF, ábrela en «Facturación», al final de la página, marca la casilla y pulsa «Retirar registro». Si la habías marcado como cobrada, cambia antes su estado de cobro.

> Revisa el NIF antes de emitir. El CRM solo comprueba que tenga nueve letras o números: no detecta una letra equivocada ni sabe de quién es.

## Apuntar un cobro o una devolución
<!-- ruta: /crm/cobros | permiso: cobros.crear | palabras: cobro, cobrar, pago, pagado, ha pagado, registrar cobro, ingreso, transferencia, parcial, devolucion, saldo, pendiente, vencida, impago, corregir cobro -->
1. En **Facturación y cobros**, busca la factura en «Facturas registradas».
2. Abre «Registrar un cobro o una corrección».
3. Escribe el importe y un concepto, por ejemplo «Transferencia, primer 50 %», y pulsa «Registrar movimiento». El importe no puede pasar del saldo pendiente.

Puedes apuntar varios cobros parciales: el saldo baja con cada uno. Si te equivocas o hay que devolver dinero, usa el movimiento «Registrar devolución o corregir cobro». Los movimientos no se borran, se compensan.

Las facturas que se registraron sin preparar la ficha fiscal se pueden marcar también como cobradas cambiando su estado en «Facturación», al final de la página. Se guarda el día en que la marcas, que puede no ser el del ingreso. Para que consten el importe y el concepto, apunta el cobro.

![Los movimientos de una factura](imagenes/cobro.webp)

## Anular una factura con una rectificativa
<!-- ruta: /crm/cobros | permiso: rectificativas.crear | palabras: rectificativa, abono, anular factura, factura mal, equivocada, devolver, corregir factura, cancelar factura, me equivoque en una factura -->
Cuando hay que anular una factura entera, emite primero la rectificativa fuera del CRM. Después:

1. Si la factura ya tiene cobros, registra antes su devolución en los movimientos. Si solo la habías marcado como cobrada, cambia su estado a «Pendiente» en «Facturación», al final de la página.
2. Abre la ficha fiscal de la original y despliega «Registrar una rectificativa de abono total».
3. Escribe el motivo, el importe neto en positivo, el número y la fecha. Marca las casillas y pulsa «Registrar abono total».

El saldo queda a cero y la original se conserva.

Solo se registran abonos por el total. Los parciales no están previstos.

## Facturas antiguas y el informe
<!-- ruta: /crm/informe | palabras: informe, resultados, historico, facturacion historica, facturas antiguas, programa anterior, cuanto hemos vendido, porcentaje, exportar facturas, csv, gestoria | pantallas: /crm/informe | preguntas: ¿Qué es lo cobrado y qué lo pendiente?; ¿Cómo saco los datos para la gestoría? -->
**Informe** resume cómo va el negocio: lo que te han aceptado, lo que has cobrado y lo que falta por cobrar.

También dice qué está en espera de respuesta y qué proporción de los presupuestos contestados te aceptan.

**Facturación histórica**, dentro de Facturación y cobros, guarda las facturas de tu programa anterior solo para consultarlas. Se traen con «Importar y exportar».

Para la gestoría, usa «Exportar» o «Descargar facturas en CSV» en Facturación y cobros.
