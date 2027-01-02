# Usarlo desde Claude u otra aplicación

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

**ChatGPT, de momento no.** [No admite claves propias](https://developers.openai.com/plugins/build/auth), y PulsePyme solo entra con clave. Sí puedes poner a OpenAI como IA del CRM, con una clave de su API.

Si lo estás probando en tu ordenador, la dirección es `http://localhost:8080/mcp`, y solo llegan las aplicaciones instaladas en ese mismo ordenador, no las que se abren en la web.

## Qué puede hacer y qué no

Cada clave es de quien la crea y **nunca puede más que esa persona**: si no ves los importes, tu asistente tampoco. Aparte de lo que marques:

- Mover un proyecto, cancelar un seguimiento o poner en marcha un agente se queda esperando a que lo autorices en el CRM, una vez cada vez.
- Los cambios de permisos solo los puede dejar preparados. Los aplica una persona, con su código.
- Enviar, firmar, facturar, cobrar y borrar no están. No es que haya que marcarlos: no existen.

Todo lo que hace queda en el historial con el nombre de la conexión. Se retira en la misma pantalla y deja de funcionar en ese momento.

## Agentes que avisan al CRM

Un agente de Ajustes → Agentes puede ponerse en marcha cuando otro programa le avisa. Al activarlo, su pantalla te da una dirección y una clave: con un `POST` a esa dirección y la clave en `Authorization: Bearer`, trabaja con lo que le mandes.

## El CRM avisa a n8n, Make, Zapier o a otro programa

En **Ajustes → Integraciones → n8n, Make, Zapier y otros** se pone la dirección de un webhook y de qué se le avisa. Cada aviso es un `POST` con JSON:

```json
{
  "evento": "presupuesto.aceptado",
  "id": "8JbVq0m3rXyKf2aT",
  "fecha": "2026-12-28T10:15:00+01:00",
  "datos": {
    "contacto": {
      "id": 12, "nombre": "Rosa Gil", "empresa": "Bar Rosa", "correo": "rosa@bar.example", "telefono": "600111222",
      "fase": "Lead", "responsable": "laura@tuempresa.com", "origen": "Web", "enlace": "https://tu-direccion/crm/f/12"
    },
    "presupuesto": { "numero": "P-0012-001", "fecha": "2026-12-20", "concepto": "Página web", "total": 1210.0 }
  }
}
```

| `evento` | Cuándo | Además de `contacto` |
|---|---|---|
| `contacto.nuevo` | Hay una ficha nueva, de donde venga | |
| `cliente.nuevo` | Una ficha pasa a la fase de cliente | |
| `presupuesto.aceptado` | Se acepta un presupuesto | `presupuesto` |
| `factura.registrada` | Se registra una factura | `factura`: `referencia`, `presupuesto`, `fecha`, `vencimiento`, `total`, `cobrada` |
| `factura.cobrada` | Se marca como cobrada | `factura` |
| `prueba` | Se pulsa «Mandar una prueba» | |

Los importes van en euros, con el IVA. En una factura, `contacto` es `null` si a esa persona se la ha borrado.

- **Tarda hasta un minuto**, y de cada cosa se avisa una vez. De lo que había antes de ponerlo no se avisa, ni de lo que llega de golpe: si aparecen más de 50 a la vez, es una importación.
- **Vale cualquier respuesta 2xx.** Si no llega, se vuelve a intentar al minuto, a los 5, a la media hora, a las 2 horas y después cada 6, durante tres días. El `id` y la `fecha`, que es cuándo pasó, son los mismos en cada intento; los datos, los del momento en que sale. «Mandar una prueba» no gasta ninguno. Un 400, 413, 415 o 422 lo descarta. Las redirecciones no se siguen.
- **La dirección** va por `https://` o, si el programa está en tu red, por `http://`, como `http://192.168.1.20:5678/webhook/…`. Si PulsePyme está en Docker y el otro programa en el mismo equipo, `http://host.docker.internal:5678/webhook/…`.
- **La firma** va en `x-pulsepyme-firma`: `sha256=` y el HMAC-SHA256 del cuerpo, en hexadecimal, con la clave que enseña esa pantalla. `x-pulsepyme-evento` y `x-pulsepyme-entrega` repiten el nombre y el número.
