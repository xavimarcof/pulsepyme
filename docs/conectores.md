# Usarlo desde Claude, ChatGPT u otra aplicación

PulsePyme habla [MCP](https://modelcontextprotocol.io), que es como las aplicaciones de IA usan otros programas. Conectada, puedes pedirle a tu asistente de siempre «¿qué tengo pendiente esta semana?» o «crea una ficha para Marta, de la clínica».

## Conectarla

1. En el CRM, abre **Ajustes → Integraciones MCP → Nueva conexión**.
2. Ponle un nombre y marca lo que puede hacer. Empieza por poco: de fábrica solo viene marcado el informe.
3. Copia la clave. Se enseña una vez y vale 90 días.

**Claude (la aplicación o la web).** Añade un conector con la dirección `https://tu-direccion/mcp`, elige «API key» y «Authorization: Bearer», y pega la clave.

**Claude Code**

```bash
claude mcp add --transport http pulsepyme https://tu-direccion/mcp --header "Authorization: Bearer TU_CLAVE"
```

**Otra aplicación.** Cualquiera que admita MCP por HTTP con una clave en la cabecera `Authorization`.

Si lo estás probando en tu ordenador, la dirección es `http://localhost:8080/mcp`, y solo llegan las aplicaciones instaladas en ese mismo ordenador, no las que se abren en la web.

## Qué puede hacer y qué no

Cada clave es de quien la crea y **nunca puede más que esa persona**: si no ves los importes, tu asistente tampoco. Aparte de lo que marques:

- Mover un proyecto, cancelar un seguimiento o poner en marcha un agente se queda esperando a que lo autorices en el CRM, una vez cada vez.
- Los cambios de permisos solo los puede dejar preparados. Los aplica una persona, con su código.
- Enviar, firmar, facturar, cobrar y borrar no están. No es que haya que marcarlos: no existen.

Todo lo que hace queda en el historial con el nombre de la conexión. Se retira en la misma pantalla y deja de funcionar en ese momento.

## Agentes que avisan al CRM

Un agente de Ajustes → Agentes puede ponerse en marcha cuando otro programa le avisa. Al activarlo, su pantalla te da una dirección y una clave: con un `POST` a esa dirección y la clave en `Authorization: Bearer`, trabaja con lo que le mandes.
