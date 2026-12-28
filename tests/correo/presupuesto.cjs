// Enviar un presupuesto como lo hace una persona, en Chromium: con el dedo, con el ratón y solo con el teclado.
// Lo lanza `prueba_presupuesto.py navegador`, que deja preparada la empresa ficticia en DIR. Imprime una línea por
// comprobación: «BIEN nombre» o «MAL nombre | detalle». Con FOTOS=carpeta guarda capturas. Nada sale de la máquina.
const pw = require('playwright-core'), fs = require('fs'), http = require('http'), https = require('https'), cp = require('child_process');
const dir = process.env.DIR, fotos = process.env.FOTOS, demo = JSON.parse(fs.readFileSync(dir + '/demo.json', 'utf8'));
const ver = (nombre, ok, detalle) => console.log((ok ? 'BIEN ' : 'MAL ') + nombre + (ok ? '' : ' | ' + JSON.stringify(detalle ?? '').slice(0, 500)));

(async () => {
  cp.execFileSync('openssl', ['req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-keyout', dir + '/key', '-out', dir + '/cert', '-subj', '/CN=localhost', '-days', '1'], { stdio: 'ignore' });
  const tls = { key: fs.readFileSync(dir + '/key'), cert: fs.readFileSync(dir + '/cert') }, login = demo.usuarios.carlos.login;
  const server = https.createServer(tls, (req, res) => {
    const a = http.request({ socketPath: dir + '/web.sock', path: req.url, method: req.method, headers: { ...req.headers, ...(req.headers.origin ? { origin: 'https://prueba.example' } : {}), 'tailscale-user-login': login } }, u => { res.writeHead(u.statusCode, u.headers); u.pipe(res); });
    a.on('error', () => res.destroy());
    req.pipe(a);
  });
  await new Promise(ok => server.listen(0, '127.0.0.1', ok));
  const base = 'https://127.0.0.1:' + server.address().port;
  const [cn, ...cv] = demo.sesiones[login].split('=');
  const browser = await pw.chromium.launch({ executablePath:process.env.CHROMIUM||'/usr/bin/chromium', args: ['--ignore-certificate-errors', '--no-sandbox'] });
  const abre = async movil => {
    const ctx = await browser.newContext({ ignoreHTTPSErrors: true, locale: 'es-ES', timezoneId: 'Europe/Madrid', viewport: movil ? { width: 390, height: 844 } : { width: 1366, height: 768 }, hasTouch: movil, isMobile: movil, reducedMotion: 'reduce' });
    await ctx.addCookies([{ name: cn, value: cv.join('='), url: base + '/crm', secure: true, httpOnly: true, sameSite: 'Strict' }]);
    const p = await ctx.newPage();
    p.setDefaultTimeout(30000);
    p.errores = [];
    p.on('pageerror', e => p.errores.push(String(e)));
    p.on('console', m => { if (m.type() === 'error' && !/Failed to load resource/.test(m.text())) p.errores.push(m.text()); });
    return p;
  };
  const foto = (p, n) => fotos && p.screenshot({ path: `${fotos}/${n}.png`, fullPage: true });
  const sobra = p => p.evaluate(() => document.documentElement.scrollWidth - innerWidth);
  // Dentro de la pantalla y sin nada encima.
  const seVe = l => l.evaluate(e => { const r = e.getBoundingClientRect(), t = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2); return r.width > 0 && r.top >= 0 && r.bottom <= innerHeight && !!t && (e.contains(t) || t.contains(e)); });
  const alto = l => l.evaluate(e => e.getBoundingClientRect().height);
  const num = i => `P-${String(i).padStart(4, '0')}-001`;

  // ── móvil, desde la ficha, con dos toques seguidos ──
  let p = await abre(true);
  await p.goto(`${base}/crm/f/${demo.uno}`);
  let boton = p.getByRole('link', { name: 'Enviar al cliente' });
  ver('móvil: la ficha no se sale de lado', await sobra(p) <= 0, await sobra(p));
  ver('móvil: el botón se pulsa con el dedo', await alto(boton) >= 44, await alto(boton));
  await foto(p, 'ficha-390');
  await p.goto(`${base}/crm/p/${demo.uno}/0`);
  ver('móvil: el presupuesto no se sale de lado', await sobra(p) <= 0, await sobra(p));
  await foto(p, 'presupuesto-390');
  await p.getByRole('link', { name: 'Enviar al cliente' }).tap();
  await p.waitForURL(/redactar/);
  const manda = p.locator('[data-send]');
  ver('móvil: la pantalla se titula con el presupuesto', (await p.locator('h1').innerText()) === `Enviar ${num(demo.uno)}`, await p.locator('h1').innerText());
  ver('móvil: no se sale de lado', await sobra(p) <= 0, await sobra(p));
  ver('móvil: «Enviar presupuesto» se ve sin bajar', await seVe(manda) && /Enviar presupuesto/.test(await manda.innerText()) && await alto(manda) >= 44, await alto(manda));
  const pdf = p.locator('#adjuntos a').first();
  ver('móvil: el PDF se abre con el dedo', /Presupuesto-P-.*\.pdf/.test(await pdf.innerText()) && await alto(pdf) >= 44, [await pdf.innerText(), await alto(pdf)]);
  await foto(p, 'enviar-390');
  const r = await p.request.get(base + await pdf.getAttribute('href'));
  ver('móvil: y se abre en el navegador', r.status() === 200 && /^inline/.test(r.headers()['content-disposition']) && r.headers()['content-type'] === 'application/pdf', r.headers());
  await manda.dblclick();
  await p.waitForURL(/salida/);
  ver('móvil: dos toques seguidos llevan a la salida', /queda marcado como «Enviado»/.test(await p.locator('main').innerText()), p.url());
  await foto(p, 'salida-390');
  await p.goto(`${base}/crm/p/${demo.uno}/0`);
  ver('móvil: el presupuesto cuenta cómo va el correo', /Saliendo|Correo enviado/.test(await p.locator('.note').innerText()), await p.locator('.note').innerText());
  ver('móvil: sigue sin salirse de lado', await sobra(p) <= 0, await sobra(p));
  await foto(p, 'enviado-390');
  ver('móvil: sin errores en la página', p.errores.length === 0, p.errores);
  await p.context().close();

  // ── escritorio, con un fallo por medio ──
  p = await abre(false);
  await p.goto(`${base}/crm/f/${demo.dos}`);
  await foto(p, 'ficha-1366');
  await p.goto(`${base}/crm/p/${demo.dos}/0`);
  await foto(p, 'presupuesto-1366');
  await p.getByRole('link', { name: 'Enviar al cliente' }).click();
  await p.waitForURL(/redactar/);
  ver('escritorio: no se sale de lado', await sobra(p) <= 0, await sobra(p));
  await foto(p, 'enviar-1366');
  await p.locator('.ced').click();
  await p.keyboard.press('Control+End');
  await p.keyboard.type(' Añadido a mano.');
  const para = await p.inputValue('[name=para]');
  await p.fill('[name=para]', '');
  let recargas = 0;
  p.on('framenavigated', f => { if (f === p.mainFrame() && !/redactar/.test(f.url())) recargas++; });
  await p.click('[data-send]');
  await p.locator('[data-fallo] .cfail').waitFor();
  ver('escritorio: sin destinatario se dice sin recargar', recargas === 0 && /No se ha enviado todavía\..*Añade al menos un destinatario/s.test(await p.locator('[data-fallo] .cfail').innerText()), await p.locator('[data-fallo] .cfail').innerText());
  ver('escritorio: lo escrito y el PDF siguen ahí', /Añadido a mano/.test(await p.locator('.ced').innerText()) && /Presupuesto-P-/.test(await p.locator('#adjuntos').innerText()), await p.locator('#adjuntos').innerText());
  await foto(p, 'fallo-1366');
  await p.fill('[name=para]', para);
  await p.click('[data-send]');
  await p.waitForURL(/salida/);
  ver('escritorio: corregido, sale', /queda marcado como «Enviado»/.test(await p.locator('main').innerText()), p.url());
  await p.reload();
  await foto(p, 'salida-1366');
  await p.goBack();
  await p.waitForLoadState();
  // Volver atrás no reenvía nada (los correos los cuenta `prueba_presupuesto.py`): enseña cómo está.
  const vuelta = await p.locator('main').innerText();
  ver('escritorio: al volver atrás se ve que ya se ha enviado', /ya no es un borrador/.test(vuelta) && await p.locator('[data-send]').count() === 0, [p.url(), vuelta.slice(0, 300)]);
  ver('escritorio: sin errores en la página', p.errores.length === 0, p.errores);
  await p.context().close();

  // ── solo con el teclado ──
  p = await abre(false);
  await p.goto(`${base}/crm/p/${demo.tres}/0`);
  const hasta = async (que, tope = 90) => {
    for (let i = 0; i < tope; i++) {
      await p.keyboard.press('Tab');
      if (await p.evaluate(q => { const e = document.activeElement; return !!e && (e.innerText || '').trim().startsWith(q); }, que)) return true;
    }
    return false;
  };
  ver('teclado: se llega a «Enviar al cliente»', await hasta('Enviar al cliente'));
  await p.keyboard.press('Enter');
  await p.waitForURL(/redactar/);
  ver('teclado: se llega al PDF', await hasta('Presupuesto-P-'));
  ver('teclado: y a «Enviar presupuesto»', await hasta('Enviar presupuesto'));
  await p.keyboard.press('Enter');
  await p.waitForURL(/salida/);
  ver('teclado: se envía', /queda marcado como «Enviado»/.test(await p.locator('main').innerText()), p.url());
  ver('teclado: sin errores en la página', p.errores.length === 0, p.errores);
  await browser.close();
  server.close();
  process.exit(0);
})().catch(e => { console.error(e); process.exit(1); });
