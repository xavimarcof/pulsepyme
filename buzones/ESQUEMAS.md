# Esquemas de los catálogos locales

## `buzones/proveedores.json` (correo) — lo leen el operario (Python) y el CRM (Rust, `include_str!`)

```json
{"revisado":"AAAA-MM-DD","proveedores":[{
 "clave":"hostinger","nombre":"Hostinger","logo":"hostinger","tarjeta":true,
 "dominios":["outlook.com"],"mx":["hostinger.com"],
 "acceso":["clave"|"app"|"oauth"|"google"],
 "usuario":"direccion"|"parte_local"|"libre",
 "imap":{"host":"…","puerto":993,"tls":"tls"}|null,
 "smtp":{"host":"…","puerto":465,"tls":"tls"}|null,
 "pop3":{"host":"…","puerto":995,"tls":"tls"}|null,
 "alternativas":[{"nombre":"…","imap":{…},"smtp":{…},"pop3":{…}}],
 "enviados":"auto|append|server",
 "ayuda":{"titulo":"…","pasos":["…"],"url":"https://…"},
 "ayuda_app":{"titulo":"…","pasos":["…"],"url":"https://…"},
 "avisos":["…"],
 "fuentes":["https://…"],"verificado":true}]}
```

`mx`: sufijos de dominio del servidor MX. `acceso`: `clave` = contraseña del buzón, `app` = contraseña de
aplicación, `oauth` = OAuth del operario, `google` = conector de Google. Con varios se elige en el
asistente; `ayuda_app` son los pasos de la contraseña de aplicación cuando `ayuda` explica otra vía. Textos
en español de España, de tú, claros para una persona no técnica.

## `src/ia/proveedores.json` (IA)

```json
{"revisado":"…","tarifas":"AAAA-MM-DD","proveedores":[{
 "clave":"openai","nombre":"OpenAI","logo":"openai","formato":"openai|anthropic|gemini",
 "para":"para quién es, en una línea que conste en las fuentes","gratis":"qué se puede usar sin pagar y hasta dónde, o vacío",
 "gratis_modelo":"un modelo sin coste para quien no tiene saldo, o vacío",
 "url":"https://…/chat/completions","modelos_url":"https://…/models",
 "modelos_formato":"openai|anthropic|gemini|openrouter|cohere|dashscope","validacion_url":"dónde se comprueba la clave",
 "cabecera":"bearer|x-api-key|x-goog-api-key","sugeridos":["modelo"],"precios":{"modelo":[0.15,0.60]},"extra":{"campo":"que se añade a cada petición"},
 "consola":"https://… (dónde se crea la clave)","saldo":"https://… (dónde se recarga)",
 "limites":"texto breve o vacío","consumo_url":"endpoint oficial de saldo o límites con la propia clave, o vacío",
 "ayuda":["pasos, con sus enlaces: [así](https://…)"],"avisos":["…"],"fuentes":["https://…"],"verificado":true}]}
```

`precios`: dólares por millón de tokens, los que lee y los que escribe, de la página de tarifas del proveedor.
`tarifas`, junto a `revisado`, es el día en que se miraron, y se enseña en «Alertas y límites». Si cobra distinto
según la hora, la más cara. Un modelo cuya tarifa no conste no se pone: su gasto se queda en la estimación.

El orden es el de la pantalla de conectar. Dos casos especiales:

- `"local":true`: un servidor propio. `url` es la dirección que se propone, acabada en `/v1`, y quien administra
  puede cambiarla. No lleva `modelos_url`, `consola` ni `saldo`.
- `"zona":".dominio"`: cada cliente puede tener su propia dirección dentro de ese dominio.

## `src/ui/logos/logos.json`

```json
{"revisado":"…","logos":[{
 "clave":"openai","nombre":"OpenAI","grupo":"correo|ia|otros","fuente":"marca|simple-icons|lobe-icons|propio",
 "archivo":"openai.svg","oscuro":"openai-oscuro.svg"|null,"origen":"URL exacta de descarga","dentro":"archivo del paquete",
 "licencia":"la del archivo, no la de la marca","guia":"página de la marca","fecha":"…","sha256_original":"…","sha256":"…"}]}
```

Los ajustes de dibujo (`encuadre`, `tintas`, `solo`, `esquinas`, `fondo`) se explican en `tests/logos/preparar.py`.
