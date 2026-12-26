// Iconos y pantallas de arranque de la app instalada, a partir de src/iphone/brand.svg.
//   node tests/iphone-assets.cjs
const fs = require('fs'), { chromium } = require('playwright-core');
(async () => {
  const dir = 'src/iphone/', b = await chromium.launch({ executablePath: process.env.CHROMIUM || '/usr/bin/chromium', args: ['--no-sandbox'] });
  const svg = fs.readFileSync(dir + 'brand.svg', 'utf8');
  const loose = svg.replace(/<rect width="64" height="64"[^>]*>/, m => m.replace('<rect', '<rect rx="14"'));
  // Android recorta el suyo en círculo: el símbolo, más pequeño, para que no pierda las esquinas.
  const round = svg.replace(/(<rect width="64" height="64"[^>]*>)(.*)<\/svg>/s, '$1<g transform="translate(4.5 4.5) scale(.86)">$2</g></svg>');
  let tags = '', routes = '';
  try {
    const shot = async (w, h, d, name, art = svg) => {
      const p = await b.newPage({ viewport: { width: w, height: h }, deviceScaleFactor: d });
      // Los iconos van a sangre: cada sistema les pone su forma. En el arranque, el símbolo suelto sobre liso.
      await p.setContent(w === h ? `<style>*{margin:0}svg{display:block;width:${w}px}</style>${art}`
        : `<style>*{margin:0}body{height:100vh;display:grid;place-items:center;background:#fff}svg{width:112px}</style>${loose}`);
      await p.screenshot({ path: dir + name + '.png' });
      await p.close();
      routes += `"${name}.png"=>include_bytes!("${name}.png"),\n`;
    };
    for (const n of [180, 192, 512]) await shot(n, n, 1, 'icon' + n);
    await shot(512, 512, 1, 'iconround', round);
    for (const [w, h, d] of [[320, 568, 2], [375, 667, 2], [414, 736, 3], [375, 812, 3], [390, 844, 3], [393, 852, 3], [402, 874, 3], [414, 896, 2], [414, 896, 3], [428, 926, 3], [430, 932, 3], [440, 956, 3], [420, 912, 3]]) {
      const name = `screen${w}x${h}-${d}`;
      await shot(w, h, d, name);
      tags += `<link rel=apple-touch-startup-image href="/crm/app/${name}.png" media="(device-width: ${w}px) and (device-height: ${h}px) and (-webkit-device-pixel-ratio: ${d}) and (orientation: portrait)">\n`;
    }
    fs.writeFileSync(dir + 'startup.html', tags);
    fs.writeFileSync(dir + 'images.inc', 'match name.as_str(){\n' + routes + '_=>return StatusCode::NOT_FOUND.into_response()\n}\n');
  } finally { await b.close(); }
})();
