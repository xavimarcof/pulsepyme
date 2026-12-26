// Mide la parte visible de cada logotipo de una carpeta y propone su encuadre: el cuadrado que hay que
// enseñar para que todos parezcan igual de grandes. Uno macizo (una placa) se deja algo más pequeño que uno
// de trazo fino. Lo llama preparar.py: NODE_PATH=… node medir.cjs CARPETA → JSON
const {chromium} = require('playwright-core'), fs = require('fs'), path = require('path');
(async () => {
  const d = process.argv[2], b = await chromium.launch({executablePath: process.env.CHROMIUM || '/usr/bin/chromium', args: ['--no-sandbox']});
  const p = await b.newPage(), out = {};
  for (const f of fs.readdirSync(d)) {
    const datos = fs.readFileSync(path.join(d, f)), svg = f.endsWith('.svg');
    const caja = svg ? /viewBox="([^"]+)"/.exec(datos.toString())[1].split(/[\s,]+/).map(Number) : null;
    out[f] = await p.evaluate(async ({src, caja}) => {
      const N = 900, i = new Image(); i.src = src; await i.decode();
      const [x0, y0, w, h] = caja || [0, 0, i.naturalWidth, i.naturalHeight], e = N / Math.max(w, h);
      const c = document.createElement('canvas'); c.width = Math.ceil(w * e); c.height = Math.ceil(h * e);
      const g = c.getContext('2d'); g.drawImage(i, 0, 0, w * e, h * e);
      const a = g.getImageData(0, 0, c.width, c.height).data;
      let l = 1e9, t = 1e9, r = -1, q = -1, tinta = 0;
      for (let y = 0; y < c.height; y++) for (let x = 0; x < c.width; x++) {
        const v = a[4 * (y * c.width + x) + 3]; if (v < 24) continue;
        tinta += v / 255; l = Math.min(l, x); r = Math.max(r, x); t = Math.min(t, y); q = Math.max(q, y);
      }
      const W = r - l + 1, H = q - t + 1, m = Math.max(W, H), lleno = tinta / (m * m);
      const escala = Math.min(1, Math.max(.86, Math.sqrt(.68 / lleno))), lado = m / escala / e;
      const n = v => +v.toFixed(3);
      return {encuadre: [n(x0 + (l + W / 2) / e - lado / 2), n(y0 + (t + H / 2) / e - lado / 2), n(lado)], placa: [n(x0 + (l + W / 2 - m / 2) / e), n(y0 + (t + H / 2 - m / 2) / e), n(m / e)], lleno: n(lleno)};
    }, {src: `data:image/${svg ? 'svg+xml' : 'png'};base64,${datos.toString('base64')}`, caja});
  }
  await b.close(); process.stdout.write(JSON.stringify(out));
})();
