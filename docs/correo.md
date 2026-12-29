# Conectar el correo

Se conecta desde **Ajustes → Integraciones → Correo**. El asistente reconoce el proveedor por la dirección, rellena los servidores y comprueba la entrada y la salida antes de guardar nada. Casi siempre basta con la contraseña del buzón.

Aquí está lo que hay que preparar antes, fuera de PulsePyme, y qué puede hacer cada tipo de buzón. El uso de cada día está en [el manual](../manual/08-correo.md).

## Con qué se entra

| Tu correo | Con qué | Antes hay que… |
|---|---|---|
| Hostinger, IONOS, OVHcloud, Arsys, Nominalia | La contraseña del buzón, que no es la de tu cuenta de cliente | Nada |
| cdmon | La contraseña del buzón | Nada. Los servidores llevan tu dominio: `imap.tuempresa.com` y `smtp.tuempresa.com` |
| Gmail y Google Workspace | Una [contraseña de aplicación](#gmail-con-una-contraseña-de-aplicación), o el [botón de Google](#gmail-con-el-botón-de-google) | Tener la verificación en dos pasos, o registrar una aplicación |
| Outlook, Hotmail y Microsoft 365 | Solo el [botón de Microsoft](#outlook-y-microsoft-365) | Registrar una aplicación |
| iCloud | Una contraseña de aplicación | Crearla en account.apple.com → Inicio de sesión y seguridad → Contraseñas específicas para apps |
| Yahoo y AOL | Una contraseña de aplicación | Crearla en la seguridad de tu cuenta |
| Fastmail | Una contraseña de aplicación | Crearla en Settings → Privacy & Security. El plan Basic no lo admite |
| Zoho | La contraseña, o una de aplicación si tienes doble factor | Activar IMAP en la configuración de la cuenta y mirar ahí qué servidores te tocan: cambian según la región y el plan. El gratuito no lo incluye |
| GMX | La contraseña, o una de aplicación si tienes doble factor | Activar POP3 e IMAP en la configuración |
| Dinahosting | La contraseña del buzón | Activar TLS en su panel y apuntar el servidor seguro que enseña |
| Aruba | La contraseña, o una de aplicación si tienes doble factor | Tener activado el servicio IMAP en el dominio |
| Movistar y Telefónica | La contraseña del buzón | Nada, pero **solo se recibe**: el envío lo dan por el puerto 25, sin cifrar, y PulsePyme no lo usa |
| Proton | No se puede | Su correo solo se lee con un programa en tu ordenador, y un servidor no llega a él |
| Cualquier otro | La contraseña del buzón | Saber sus servidores IMAP o POP3 y SMTP. Tienen que admitir TLS y ser de internet, no de tu red |

Si un proveedor cambia sus servidores o sus pasos, están todos en un archivo: [`buzones/proveedores.json`](../buzones/proveedores.json), con las páginas de ayuda de donde sale cada dato. Una corrección ahí le sirve a todo el mundo.

## Gmail, con una contraseña de aplicación

Lo más corto para uno o dos buzones. No hay que registrar nada.

1. Activa la verificación en dos pasos en tu cuenta de Google.
2. Crea una contraseña en <https://myaccount.google.com/apppasswords>. Son 16 letras.
3. En PulsePyme, elige Gmail y pégala.

En Google Workspace puede que quien administra lo tenga desactivado. Con esta vía se marca, se destaca y se mueve también en Gmail, pero **no se archiva**: Gmail no tiene esa carpeta por IMAP, así que el archivado se queda en el CRM.

## Gmail, con el botón de Google

Para varias cuentas, o si no puedes usar contraseñas de aplicación. Hay que registrar una aplicación en Google Cloud, a tu nombre y una sola vez. Los pasos están en **Ajustes → Integraciones → Google**, con los enlaces y la dirección de retorno lista para copiar:

1. **Crea un proyecto** en Google Cloud y activa la API de Gmail. Si alguien va a conectar su calendario, activa también la de Google Calendar.
2. **Presenta la aplicación.** «Interno» si usáis Google Workspace y solo vais a conectar vuestras cuentas. Si no, «Externo», y **publícala**: mientras está en pruebas, Google corta el acceso a los siete días.
3. **Añade los permisos** `gmail.readonly` y `gmail.send`. Para el calendario, `calendar.app.created`: con él el CRM solo ve el calendario que crea él mismo, y se pide aparte, a quien lo conecta. No se pide nada de contactos ni de Drive. Con `gmail.modify`, que es opcional, lo que marques, muevas o archives se hace también en Gmail; sin él se queda en el CRM.
4. **Crea un cliente** de tipo «Aplicación web» con esta dirección de retorno:

   ```
   https://TU-DIRECCION/crm/ajustes/correo/google/retorno
   ```

5. **Sube el `client_secret.json`** en esa misma página de PulsePyme.

Dos cosas que conviene saber antes:

- Google solo devuelve a una dirección con `https` y un nombre, o a `http://localhost`. [Con una IP no funciona](https://developers.google.com/identity/protocols/oauth2/web-server#uri-validation).
- Los permisos de lectura son de los que Google llama restringidos. Una aplicación «Externo» sin verificar enseña un aviso a cada persona y tiene un máximo de usuarios. Una «Interno» no pasa por ahí.

## Outlook y Microsoft 365

Microsoft no admite contraseñas, tampoco de aplicación: hace falta registrar una, una sola vez. Los pasos están en **Ajustes → Integraciones → Microsoft**:

1. En <https://entra.microsoft.com>, **App registrations → New registration**. Pide una cuenta de Azure, que puede ser gratuita.
2. **Supported account types**: el que incluye cualquier organización y las cuentas personales. Si solo es para tu empresa, «Single tenant», y entonces hay que poner también el identificador del directorio en PulsePyme.
3. **Redirect URI**, de tipo «Web», exactamente:

   ```
   https://TU-DIRECCION/crm/ajustes/integraciones/retorno
   ```

4. **API permissions → Microsoft Graph → Delegated**: `IMAP.AccessAsUser.All`, `SMTP.Send` y `offline_access`.
5. **Certificates & secrets → New client secret.** Se enseña una vez y dura 24 meses como mucho. **Apunta cuándo caduca**: ese día dejan de entrar los buzones hasta que pongas otro.
6. Pega el identificador y el secreto en PulsePyme.

En una cuenta personal hay que activar además IMAP, en la configuración de Outlook.com. En una empresa con **Microsoft 365**, quien la administra tiene que hacer tres cosas:

- **Aprobar la aplicación**: Entra ID → Enterprise apps → la aplicación → Permissions → Grant admin consent.
- **Activar IMAP y SMTP autenticado** en cada buzón: en <https://admin.microsoft.com>, la persona → Correo → Administrar aplicaciones de correo.
- **Mirar los «security defaults».** Según Microsoft, si están activos bloquean IMAP y SMTP. Quitarlos sin poner otra cosa en su lugar rebaja la seguridad de toda la empresa: que lo decida quien la lleve.

## Si cambias o quitas la aplicación

Google y Microsoft dan cada permiso a una aplicación concreta. Al cambiarla o quitarla, las cuentas que entraban con ella quedan en «Volver a conectar». Su correo sigue en el CRM.

## Qué puede hacer cada tipo de buzón

| | IMAP | POP3 | Botón de Google |
|---|---|---|---|
| Carpetas | Todas | Solo la entrada | Etiquetas |
| Marcar, destacar y mover | En el buzón | Solo en el CRM | En Gmail, si diste `gmail.modify` |
| Enviar | Sí | Sí | Sí |
| Borrar del todo | Nunca | Nunca | Nunca |

Cuando un cambio se queda solo en el CRM, la pantalla lo dice. Los borradores se guardan siempre en el CRM: no aparecen en el buzón. Desconectar una cuenta no borra nada en el proveedor.

## Analizar los adjuntos con ClamAV

Si tienes [ClamAV](https://www.clamav.net) en el mismo equipo, pon la ruta de su socket en `CRM_MAIL_CLAMD` ([configuración](configuracion.md#para-casos-especiales)) y los adjuntos se analizan al bajarlos. Sin él salen como «Sin analizar».
