// Lo que ve quien escribe un correo que falla y quien recibe uno devuelto, en Chromium.
// Lo lanza `prueba_redactor.py navegador`, que deja preparada la empresa ficticia en DIR. Imprime una
// línea por comprobación: «BIEN nombre» o «MAL nombre | detalle». Nada sale de la máquina.
const pw = require('playwright-core'), fs = require('fs'), http = require('http'), https = require('https'), cp = require('child_process');
const dir = process.env.DIR, demo = JSON.parse(fs.readFileSync(dir + '/demo.json', 'utf8'));
const ver = (nombre, ok, detalle) => console.log((ok ? 'BIEN ' : 'MAL ') + nombre + (ok ? '' : ' | ' + JSON.stringify(detalle ?? '').slice(0, 500)));

(async () => {
  cp.execFileSync('openssl', ['req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-keyout', dir + '/key', '-out', dir + '/cert', '-subj', '/CN=localhost', '-days', '1'], { stdio: 'ignore' });
  fs.writeFileSync(dir + '/video.mp4', Buffer.alloc(16 * 1048576, 1));
  const tls = { key: fs.readFileSync(dir + '/key'), cert: fs.readFileSync(dir + '/cert') };
  let login = demo.usuarios.ana.login;
  const server = https.createServer(tls, (req, res) => {
    const a = http.request({ socketPath: dir + '/web.sock', path: req.url, method: req.method, headers: { ...req.headers, ...(req.headers.origin ? { origin: 'https://prueba.example' } : {}), 'tailscale-user-login': login } }, u => { res.writeHead(u.statusCode, u.headers); u.pipe(res); });
    a.on('error', () => res.destroy());
    req.pipe(a);
  });
  await new Promise(ok => server.listen(0, '127.0.0.1', ok));
  const base = 'https://127.0.0.1:' + server.address().port;
  const de = w => { const [cn, ...cv] = demo.sesiones[w].split('='); return { name: cn, value: cv.join('='), url: base + '/crm', secure: true, httpOnly: true, sameSite: 'Strict' }; };
  const sesion = de(login);
  const browser = await pw.chromium.launch({ executablePath:process.env.CHROMIUM||'/usr/bin/chromium', args: ['--ignore-certificate-errors', '--no-sandbox'] });
  const abre = async (extra = {}) => {
    const ctx = await browser.newContext({ ignoreHTTPSErrors: true, locale: 'es-ES', timezoneId: 'Europe/Madrid', viewport: { width: 1100, height: 900 }, reducedMotion: 'reduce', ...extra });
    await ctx.addCookies([sesion]);
    const p = await ctx.newPage();
    p.setDefaultTimeout(30000);
    p.errores = [];
    p.on('pageerror', e => p.errores.push(String(e)));
    p.on('console', m => { if (m.type() === 'error' && !/Failed to load resource/.test(m.text())) p.errores.push(m.text()); });
    return p;
  };
  // Dentro de la pantalla y sin nada encima.
  const seVe = l => l.evaluate(e => { const r = e.getBoundingClientRect(), t = document.elementFromPoint(r.left + Math.min(12, r.width / 2), r.top + r.height / 2); return r.width > 0 && r.top >= 0 && r.bottom <= innerHeight && !!t && (e.contains(t) || t.contains(e)); }).catch(e => String(e));
  const foco = p => p.evaluate(() => document.activeElement.name || document.activeElement.className);
  const escribe = async (p, para, asunto) => {
    await p.fill('[name=para]', para);
    await p.fill('[name=asunto]', asunto);
    await p.locator('.ced').click();
    await p.keyboard.type('Hola, esto me ha costado escribirlo.');
  };
  const texto = p => p.locator('.ced').innerText();

  // ── con JavaScript ──
  let p = await abre();
  await p.goto(base + '/crm/buzon/redactar?c=' + demo.hola);
  await escribe(p, 'Luis <luis@externo-zx.example>, pepe@', 'ZXN con JS');
  await p.keyboard.press('Control+Home');
  let recargas = 0;
  p.on('framenavigated', f => { if (f === p.mainFrame() && !/redactar\?b=/.test(f.url())) recargas++; });
  await p.click('[data-send]');
  const arriba = p.locator('[data-fallo] .cfail'), nota = p.locator('[data-notas=para] .cnote');
  await arriba.waitFor();
  ver('con una dirección mala, la página no se recarga', recargas === 0, p.url());
  ver('el aviso se ve arriba, sin buscarlo', await seVe(arriba) === true && /No se ha enviado todavía\..*Falta el dominio después de la @: «pepe@»/.test(await arriba.innerText()), await arriba.innerText());
  ver('y otra vez debajo del campo', await seVe(nota) === true && /Falta el dominio después de la @/.test(await nota.innerText()), await nota.innerText());
  ver('el cursor está en la dirección mala', await foco(p) === 'para' && await p.evaluate(() => { const f = document.activeElement; return f.selectionStart === f.value.length; }), await foco(p));
  ver('todo lo escrito sigue ahí', /me ha costado/.test(await texto(p)) && await p.inputValue('[name=asunto]') === 'ZXN con JS');
  await p.keyboard.type('empresa');
  ver('al corregir, el aviso del campo se quita', await nota.count() === 0);
  await p.fill('[name=para]', 'luis@externo-zx.example');
  await p.fill('[name=asunto]', '');
  await p.click('[data-send]');
  await p.locator('[data-notas=asunto] .cnote').waitFor();
  ver('sin asunto, el cursor va al asunto', await foco(p) === 'asunto');
  await p.fill('[name=asunto]', 'ZXN con JS');
  await p.keyboard.press('Enter');
  await p.waitForTimeout(700);
  ver('Intro en el asunto guarda, no envía', /redactar\?b=/.test(p.url()) && /Borrador guardado/.test(await p.locator('[data-saved]').innerText()), p.url());
  await p.click('[data-send]');
  await p.waitForURL(/salida\?hecho=/);
  ver('corregido, sale', true);
  const marcha = p.locator('[data-marcha]');
  let vueltas = 0;
  const cuenta = f => { if (f === p.mainFrame()) vueltas++; };
  p.on('framenavigated', cuenta);
  await p.locator('[data-marcha]', { hasText: 'El correo ha salido.' }).waitFor();
  const suyo = p.locator('.orow.on, .orow', { hasText: 'ZXN con JS' }).first();
  ver('la bandeja de salida se pone al día sola, sin recargar la página', vueltas === 0 && /Enviado/.test(await suyo.innerText()) && await suyo.getAttribute('data-sale') === null, [vueltas, await marcha.innerText(), await suyo.innerText()]);
  p.off('framenavigated', cuenta);

  // Errata conocida, según se escribe.
  await p.goto(base + '/crm/buzon/redactar?c=' + demo.hola);
  await p.fill('[name=para]', 'Eva <eva@gmial.com>');
  await p.fill('[name=asunto]', 'ZXN errata');
  const cambia = p.locator('[name=cambiar]');
  await cambia.waitFor();
  ver('la errata se avisa sin esperar a enviar', /Cambiar a eva@gmail\.com/.test(await cambia.innerText()) && await p.inputValue('[name=para]') === 'Eva <eva@gmial.com>');
  await cambia.click();
  ver('el botón la cambia', await p.inputValue('[name=para]') === 'Eva <eva@gmail.com>' && await cambia.count() === 0, await p.inputValue('[name=para]'));

  // Un archivo que no cabe.
  await p.locator('[name=archivo]').setInputFiles(dir + '/video.mp4');
  const pesa = p.locator('[data-notas=archivo] .cnote');
  await pesa.waitFor();
  ver('un archivo que no cabe se dice junto a los adjuntos, y se queda dicho', /«video\.mp4» no cabe: ocupa 16,0 MB y el máximo son 15 MB/.test(await pesa.innerText()), await pesa.innerText());
  await p.locator('[name=archivo]').setInputFiles({ name: 'oferta.pdf', mimeType: 'application/pdf', buffer: Buffer.from('%PDF-1.4\n1 0 obj\n<< /Type /Catalog >>\nendobj\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n') });
  await p.locator('.catts li').waitFor();
  ver('y el que cabe se añade', /oferta\.pdf/.test(await p.locator('.catts').innerText()) && await pesa.count() === 0);

  // Descartar: ni lo escrito a última hora ni un guardado que venía de camino lo vuelven a crear.
  await p.goto(base + '/crm/buzon/redactar?c=' + demo.hola);
  await escribe(p, 'luis@externo-zx.example', 'ZXN a la basura');
  await p.keyboard.press('Control+s').catch(() => {});
  await p.waitForURL(/redactar\?b=/);
  const tirado = +new URL(p.url()).searchParams.get('b');
  await p.goto(base + '/crm/buzon/redactar?b=' + tirado);
  let guarda = 0;
  p.on('request', q => { if (/\/buzon\/borrador$/.test(q.url())) guarda++; });
  await p.locator('.ced').click();
  await p.keyboard.type(' Esto se escribe justo antes.');
  const previos = guarda;
  await p.locator('.cwide [form=cdescarta]').click();
  await p.waitForURL(/buzon\/salida/);
  await p.waitForTimeout(3000);
  ver('«Descartar» lo borra y lo dice', /Descartado/.test(await p.locator('.mnote').first().innerText()) && guarda === previos, [guarda, previos, await p.locator('.mnote').first().innerText()]);
  const quedan = async () => (await (await p.request.get(base + '/crm/buzon/salida?sola=1')).text()).includes('ZXN a la basura');
  ver('y no reaparece como borrador', !await quedan());

  // Cancelar.
  const borradores = async () => (await (await p.request.get(base + '/crm/buzon/salida?e=borrador')).text()).split('class=orow').length;
  const habia = await borradores();
  await p.goto(base + '/crm/buzon/redactar?c=' + demo.hola);
  await p.locator('.cwide [data-salir]').click();
  await p.waitForURL(u => /\/crm\/buzon$/.test(u.pathname));
  ver('«Cancelar» sin haber escrito nada sale sin dejar rastro', await borradores() === habia, [habia, await borradores()]);
  await p.goto(base + '/crm/buzon/redactar?c=' + demo.hola);
  await escribe(p, 'luis@externo-zx.example', 'ZXN a medias');
  await p.locator('.cwide [data-salir], .cwide [form=cdescarta]').first().waitFor();
  const cancela = p.locator('.cwide [data-salir]');
  if (await cancela.count()) {
    await cancela.click();
    await p.waitForURL(/buzon\/salida\?hecho=/);
    ver('«Cancelar» con algo escrito lo guarda como borrador y lo dice', /se queda aquí como borrador/.test(await p.locator('.mnote').first().innerText()) && /ZXN a medias/.test(await p.locator('.orow').first().innerText()), await p.locator('.mnote').first().innerText());
  } else ver('«Cancelar» con algo escrito lo guarda como borrador y lo dice', false, 'no hay «Cancelar»');

  // Sin conexión y con la sesión caducada.
  await p.goto(base + '/crm/buzon/redactar?c=' + demo.hola);
  await escribe(p, 'luis@externo-zx.example', 'ZXN sin conexión');
  await p.context().setOffline(true);
  await p.click('[data-send]');
  await arriba.waitFor();
  ver('sin conexión se dice y no se pierde nada', /No hay conexión/.test(await arriba.innerText()) && /me ha costado/.test(await texto(p)), await arriba.innerText());
  await p.context().setOffline(false);
  await p.context().clearCookies();
  await p.click('[data-send]');
  await p.locator('[data-fallo] a').waitFor();
  ver('con la sesión caducada, lleva a entrar en otra pestaña', /Tu sesión ha caducado/.test(await arriba.innerText()) && await p.getAttribute('[data-fallo] a', 'target') === '_blank' && /me ha costado/.test(await texto(p)), await arriba.innerText());
  await p.context().addCookies([sesion]);
  await p.click('[data-send]');
  await p.waitForURL(/salida\?hecho=/);
  ver('y al volver a entrar, sale desde ahí mismo', true);

  // Caduca la sesión con un correo a medias y en la otra pestaña entra otra persona.
  await p.goto(base + '/crm/buzon/redactar?c=' + demo.hola);
  let intentos = 0;
  p.on('request', q => { if (/\/buzon\/(borrador|enviar)$/.test(q.url())) intentos++; });
  await p.context().clearCookies();
  await escribe(p, 'luis@externo-zx.example', 'ZXN de Ana');
  await arriba.waitFor();
  const suya = login;
  login = demo.usuarios.carlos.login;
  await p.context().addCookies([de(login)]);
  await p.locator('[data-fallo]', { hasText: 'Este correo lo escribió otra persona' }).waitFor();
  ver('el guardado automático no lo mete en la cuenta de quien ha entrado: lo dice y no borra nada', /me ha costado/.test(await texto(p)) && await p.inputValue('[name=asunto]') === 'ZXN de Ana' && /redactar\?c=/.test(p.url()), p.url());
  const antes = intentos;
  await p.locator('.ced').click();
  await p.keyboard.type(' Y sigo.');
  await p.waitForTimeout(24000);
  ver('y deja de intentarlo solo', intentos === antes, [antes, intentos]);
  login = suya;
  await p.context().addCookies([sesion]);
  await p.click('[data-send]');
  await p.waitForURL(/salida\?hecho=/);
  ver('cuando vuelve quien lo escribió, sale', true);

  // ── en el móvil ──
  for (const ancho of [320, 360, 390]) {
    const m = await abre({ viewport: { width: ancho, height: 844 }, isMobile: true, hasTouch: true });
    await m.goto(base + '/crm/buzon/redactar?c=' + demo.hola);
    const cabe = () => m.evaluate(() => document.documentElement.scrollWidth <= innerWidth);
    const pie = await m.evaluate(() => { const f = document.querySelector('.cfoot'), a = [...f.children].map(e => e.getBoundingClientRect()).filter(r => r.width); return { filas: new Set(a.map(r => Math.round(r.top + r.height / 2))).size, alto: f.offsetHeight, textos: f.innerText.replace(/\s+/g, ' ') }; });
    ver(ancho + ' px: «Enviar», «Programar» y «⋯» en una sola fila', pie.filas === 1 && pie.alto < 70 && /^ ?Enviar Programar ?$/.test(pie.textos) && await m.locator('.cmas summary').isVisible() && await cabe(), pie);
    await m.locator('.cmas summary').tap();
    ver(ancho + ' px: el resto está tras los tres puntos', await seVe(m.locator('.cmas button', { hasText: 'Guardar borrador' })) === true && await seVe(m.locator('.cmas button', { hasText: 'Vista previa' })) === true && await cabe());
    await m.locator('.cmas summary').tap();
    await m.locator('[name=archivo]').setInputFiles({ name: 'Presupuesto_definitivo_revisado_por_la_gerencia_y_por_administracion_2026.pdf', mimeType: 'application/pdf', buffer: Buffer.from('%PDF-1.4\n%%EOF\n') });
    await m.locator('.catts li').waitFor();
    ver(ancho + ' px: un adjunto de nombre largo no ensancha la página', await cabe());
    await m.locator('.ced').tap();
    for (let i = 1; i < 28; i++) { await m.keyboard.type('Línea ' + i + ' del correo'); await m.keyboard.press('Enter'); }
    await m.keyboard.type('Aquí va el cursor');
    await m.waitForTimeout(300);
    const donde = await m.evaluate(() => {
      const s = getSelection(), r = document.createRange();
      r.setStart(s.focusNode, s.focusOffset);
      const c = r.getClientRects()[0] || s.focusNode.parentNode.getBoundingClientRect(), caja = x => document.querySelector(x).getBoundingClientRect();
      return { cursor: [c.top, c.bottom], barra: caja('.cfoot').top, formato: caja('.ctools').bottom, menu: getComputedStyle(document.querySelector('.dock')).display };
    });
    ver(ancho + ' px: escribiendo, el cursor queda entre las dos barras y el menú inferior se esconde', donde.cursor[0] >= donde.formato && donde.cursor[1] <= donde.barra && donde.menu === 'none', donde);
    await m.evaluate(() => document.activeElement.blur());
    ver(ancho + ' px: al dejar de escribir, el menú inferior vuelve', await m.evaluate(() => getComputedStyle(document.querySelector('.dock')).display) !== 'none');
    ver(ancho + ' px: sin errores en la página', m.errores.length === 0, m.errores);
    await m.waitForTimeout(500);
    await m.context().close();
  }

  // ── un correo devuelto ──
  const movil = await abre({ viewport: { width: 360, height: 740 }, isMobile: true, hasTouch: true });
  await movil.goto(base + '/crm');
  const banda = movil.locator('.reviewlink.bad');
  ver('en el móvil, Inicio lo dice sin desplazarse', await seVe(banda) === true && /No ha llegado a pepe@cliente-nav\.example/.test(await banda.innerText()) && await movil.evaluate(() => document.documentElement.scrollWidth <= innerWidth), await banda.innerText().catch(String));
  await movil.context().close();
  await p.goto(base + '/crm');
  const fila = p.locator('a.row.hot', { hasText: 'No ha llegado a pepe@cliente-nav.example: esa dirección no existe' });
  ver('en Inicio se ve sin buscarlo', await fila.count() === 1 && await seVe(fila) === true, await p.locator('.attn').first().innerText().catch(String));
  await fila.click();
  const bloque = p.locator('.mfail'), boton = p.locator('.mfail a.primary');
  await bloque.waitFor();
  ver('abre el correo con lo que ha pasado encima del texto', await seVe(bloque) === true && /No ha llegado a pepe@cliente-nav\.example: esa dirección no existe\./.test(await bloque.innerText()) && await bloque.evaluate(e => { const t = document.querySelector('.mframe,.mtext'); return !!t && e.getBoundingClientRect().bottom <= t.getBoundingClientRect().top; }), await bloque.innerText());
  ver('y dice que al otro sí', /A luis@externo-zx\.example sí se le ha enviado/.test(await bloque.innerText()), await bloque.innerText());
  const rojo = await p.locator('.mrow.on .mtag.bad').evaluate(e => getComputedStyle(e).color).catch(String);
  ver('la etiqueta «Rebotado» es roja', /rgb\((1[5-9]\d|2\d\d), ?\d{1,2}, ?\d{1,3}\)/.test(rojo), rojo);
  ver('el botón principal se ve sin desplazarse', await seVe(boton) === true && (await boton.innerText()).trim() === 'Corregir y reenviar');
  ver('el detalle técnico está plegado', !await p.locator('.mfail code').first().isVisible());
  await boton.click();
  await p.waitForURL(/corregir=/);
  ver('el redactor trae el mismo texto y solo a quien ha fallado', await p.inputValue('[name=para]') === 'Pepe <pepe@cliente-nav.example>' && /Te paso el presupuesto & las fechas\./.test(await texto(p)), await p.inputValue('[name=para]'));
  ver('con el cursor al final de la dirección mala', await p.evaluate(() => { const f = document.activeElement; return f.name === 'para' && f.selectionStart === f.value.length - 1; }));
  await p.fill('[name=para]', 'pepe.bien@cliente-nav.example');
  await p.check('[name=ficha]');
  await p.click('[data-send]');
  await p.waitForURL(/salida\?hecho=/);
  const dicho = p.locator('.mnote', { hasText: 'La ficha de Pepe Nav ya tiene pepe.bien@cliente-nav.example' });
  ver('se envía y se dice que la ficha ya tiene la buena', await dicho.count() === 1);
  await p.waitForTimeout(3500);
  await p.goto(base + '/crm');
  ver('arreglado, desaparece de Inicio', await fila.count() === 0);
  ver('sin errores en la página', p.errores.length === 0, p.errores);

  // ── sin JavaScript ──
  p = await abre({ javaScriptEnabled: false });
  await p.goto(base + '/crm/buzon/redactar?c=' + demo.hola);
  await p.fill('[name=para]', 'luis@externo-zx.example, pepe@');
  await p.fill('[name=asunto]', 'ZXN sin JS');
  await p.fill('textarea[name=html]', 'Hola.\nEscrito a <pepe@x.example> sin JavaScript.');
  await p.locator('[name=archivo]').setInputFiles({ name: 'plano.pdf', mimeType: 'application/pdf', buffer: Buffer.from('%PDF-1.4\n%%EOF\n') });
  await p.locator('button[value=enviar]').click();
  await p.locator('.cfail').waitFor();
  ver('sin JavaScript: vuelve con todo, el archivo también', await p.inputValue('[name=para]') === 'luis@externo-zx.example, pepe@' && await p.inputValue('[name=asunto]') === 'ZXN sin JS' && await p.inputValue('textarea[name=html]') === 'Hola.\nEscrito a <pepe@x.example> sin JavaScript.' && /plano\.pdf/.test(await p.locator('.catts').innerText()), await p.locator('.compose').innerText());
  ver('sin JavaScript: el aviso se ve y el cursor va al campo', await seVe(p.locator('.cfail')) === true && await seVe(p.locator('[data-notas=para] .cnote')) === true && await foco(p) === 'para', await foco(p));
  await p.fill('[name=para]', 'luis@externo-zx.example');
  await p.locator('button[value=enviar]').click();
  await p.waitForURL(/salida\?hecho=/);
  ver('sin JavaScript: corregido, sale', true);
  await p.goto(base + '/crm/buzon/redactar?c=' + demo.hola);
  await p.fill('[name=para]', 'luis@externo-zx.example');
  await p.fill('[name=asunto]', 'ZXN a la basura sin JS');
  await p.locator('.cwide button[value=guardar]').click();
  await p.locator('.cwide [form=cdescarta]').click();
  await p.waitForURL(/buzon\/salida/);
  ver('sin JavaScript: «Descartar» lo borra y lo dice', /Descartado/.test(await p.locator('.mnote').first().innerText()) && !(await p.content()).includes('ZXN a la basura sin JS'), await p.locator('.mnote').first().innerText());
  await browser.close();
  server.close();
  process.exit(0);
})().catch(e => { console.error(e); process.exit(1); });
