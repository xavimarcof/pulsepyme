// Las capturas del manual, sobre la empresa ficticia que sirve `empresa.py`.
//
//   DIR=/ruta/datos OUT=/ruta/capturas node manual/capturas.cjs
//
// Variables opcionales
//   ONLY=expresión   limita las capturas por nombre
//   LISTA=archivo    otra lista de capturas; docs/imagenes/capturas.json es la del README
//
// Cada captura dice quién mira, qué pantalla, qué se hace antes, qué trozo se recorta y qué se
// señala con un número. Los números son los que cita el texto del manual. Se paran si lo que hay
// que señalar no está: una captura que ya no corresponde a la pantalla no se puede colar.
const pw=require('playwright-core'),fs=require('fs'),http=require('http'),https=require('https'),cp=require('child_process'),path=require('path');
const dir=process.env.DIR,out=process.env.OUT;
if(!dir||!out||!fs.existsSync(dir+'/demo.json')){console.error('Faltan DIR (la empresa servida por empresa.py) y OUT');process.exit(2)}
const ONLY=process.env.ONLY?new RegExp(process.env.ONLY):null;
const CAPTURAS=JSON.parse(fs.readFileSync(process.env.LISTA||__dirname+'/capturas.json','utf8')).filter(s=>!ONLY||ONLY.test(s.id));
const COLOR='#c2410c';
// Dibuja los números y los marcos encima de la página.
const SENALA=marks=>{
 document.getElementById('senales')?.remove();
 const capa=document.createElement('div');capa.id='senales';capa.style.cssText='position:absolute;left:0;top:0;z-index:2147483647;pointer-events:none';
 for(const m of marks){
  const f=document.createElement('div'),b=document.createElement('div');
  f.style.cssText=`position:absolute;left:${m.x-4}px;top:${m.y-4}px;width:${m.w+8}px;height:${m.h+8}px;border:2px solid ${m.color};border-radius:10px;box-sizing:border-box`;
  b.textContent=m.n;
  const d=24,[bx,by]={izq:[m.x-4-d-4,m.y+m.h/2-d/2],der:[m.x+m.w+8,m.y+m.h/2-d/2],arriba:[m.x+m.w/2-d/2,m.y-4-d-3],abajo:[m.x+m.w/2-d/2,m.y+m.h+7]}[m.lado]||[m.x-4-d/2,m.y-4-d/2];
  b.style.cssText=`position:absolute;left:${bx}px;top:${by}px;width:${d}px;height:${d}px;border-radius:50%;background:${m.color};color:#fff;font:700 14px/24px system-ui,sans-serif;text-align:center;box-shadow:0 0 0 2px #fff`;
  capa.append(f,b);
 }
 document.body.append(capa);
};
(async()=>{
 fs.mkdirSync(out,{recursive:true});
 const demo=JSON.parse(fs.readFileSync(dir+'/demo.json','utf8')),U=demo.usuarios;
 if(!fs.existsSync(dir+'/key'))cp.execFileSync('openssl',['req','-x509','-newkey','rsa:2048','-nodes','-keyout',dir+'/key','-out',dir+'/cert','-subj','/CN=localhost','-days','1'],{stdio:'ignore'});
 const tls={key:fs.readFileSync(dir+'/key'),cert:fs.readFileSync(dir+'/cert')};
 const ports={};
 const proxy=user=>new Promise(ok=>{const s=https.createServer(tls,(req,res)=>{const a=http.request({socketPath:dir+'/web.sock',path:req.url,method:req.method,headers:{...req.headers,...(req.headers.origin?{origin:'https://prueba.example'}:{}),'tailscale-user-login':user}},u=>{res.writeHead(u.statusCode,u.headers);u.pipe(res)});a.on('error',()=>res.destroy());req.pipe(a)});s.listen(0,'127.0.0.1',()=>ok(s.address().port))});
 const browser=await pw.chromium.launch({executablePath:process.env.CHROMIUM||'/usr/bin/chromium',args:['--ignore-certificate-errors','--no-sandbox','--lang=es-ES'],env:{...process.env,LANGUAGE:'es_ES',LANG:'es_ES.UTF-8'}});
 let fallos=0;
 for(const s of CAPTURAS){
  const login=s.login||U[s.quien||'ana'].login,movil=!!s.movil;
  ports[login]??=await proxy(login);
  const base='https://127.0.0.1:'+ports[login];
  const ctx=await browser.newContext({ignoreHTTPSErrors:true,locale:'es-ES',timezoneId:'Europe/Madrid',viewport:{width:s.ancho||(movil?390:1280),height:s.alto||(movil?800:900)},deviceScaleFactor:2,colorScheme:s.tema==='oscuro'?'dark':'light',reducedMotion:'reduce',hasTouch:movil,isMobile:movil});
  const galletas=[{name:'pul_tema',value:s.tema||'claro',url:base+'/crm',secure:true}];
  if(!s.sinsesion){const [cn,...v]=demo.sesiones[login].split('=');galletas.push({name:cn,value:v.join('='),url:base+'/crm',secure:true,httpOnly:true,sameSite:'Strict'})}
  await ctx.addCookies(galletas);
  const p=await ctx.newPage();p.setDefaultTimeout(s.espera||8000);
  try{
   const r=await p.goto(base+'/crm'+s.ruta,{waitUntil:'load'});
   if(r.status()!==200)throw Error('estado '+r.status());
   for(const paso of s.pasos||[]){
    const [op,que,valor]=paso;
    if(op==='pulsa')await p.locator(que).first().click();
    else if(op==='va')await Promise.all([p.waitForNavigation({waitUntil:'load',timeout:30000}),p.locator(que).first().click()]);
    else if(op==='abre')await p.locator(que).first().evaluate(e=>{e.open=true});
    else if(op==='cierra')await p.locator(que).evaluateAll(es=>es.forEach(e=>{e.open=false}));
    else if(op==='escribe')await p.locator(que).first().fill(valor);
    else if(op==='elige')await p.locator(que).first().selectOption(valor);
    else if(op==='fecha')await p.locator(que).first().fill(new Date(Date.now()+valor*864e5).toISOString().slice(0,10));
    else if(op==='marcasi'){if(await p.locator(que).count())await p.locator(que).first().check()}
    else if(op==='esperaurl')await p.waitForURL(u=>u.pathname.endsWith(que),{timeout:60000});
    else if(op==='marca')await p.locator(que).first().check();
    else if(op==='archivo')await p.locator(que).first().setInputFiles(path.resolve(__dirname,valor));
    else if(op==='quita')await p.locator(que).evaluateAll(es=>es.forEach(e=>e.remove()));
    else if(op==='espera')await p.waitForTimeout(que);
    else if(op==='ve')await p.goto(base+'/crm'+que,{waitUntil:'load'});
    else throw Error('paso desconocido '+op);
   }
   await p.evaluate(()=>{document.activeElement?.blur?.();document.querySelectorAll('.flash,[data-flash]').forEach(e=>e.remove())});
   // El navegador de las capturas no trae el idioma español: sus campos de fecha saldrían en inglés.
   await p.evaluate(()=>{for(const e of document.querySelectorAll('input[type=date],input[type=time]')){const f=e.type==='date',v=e.value;e.type='text';e.removeAttribute('min');e.value=f?v.split('-').reverse().join('/'):v;e.placeholder=f?'dd/mm/aaaa':'--:--'}
    for(const e of document.querySelectorAll('input[type=file]')){if(e.files.length||!e.offsetWidth)continue;const c=getComputedStyle(e),d=document.createElement('div');d.style.cssText=`width:${e.offsetWidth}px;height:${e.offsetHeight}px;border:${c.border};border-radius:${c.borderRadius};background:${c.background};font:${c.font};color:${c.color};display:flex;align-items:center;gap:10px;padding:0 5px;box-sizing:border-box`;d.innerHTML='<span style="background:var(--fill);border:1px solid var(--line-2);border-radius:6px;padding:3px 9px;font-weight:600">Seleccionar archivo</span><span>Ningún archivo seleccionado</span>';e.replaceWith(d)}});
   await p.addStyleTag({content:'*{caret-color:transparent!important}'+(s.estilo||'')});
   await p.evaluate(()=>document.fonts.ready.then(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))));
   const {cw,ch}=await p.evaluate(()=>({cw:document.documentElement.scrollWidth,ch:document.documentElement.scrollHeight}));
   const caja=async q=>{const l=p.locator(q).first();await l.waitFor({state:'visible'});return l.evaluate(e=>{const r=e.getBoundingClientRect();return {x:r.x+scrollX,y:r.y+scrollY,w:r.width,h:r.height}})};
   const marks=[];
   for(const [q,n,lado] of s.marcas||[]){const c=await caja(q);marks.push({...c,n,lado,color:COLOR})}
   if(marks.length)await p.evaluate(SENALA,marks);
   let clip;
   if(s.recorte){
    const cs=[];for(const q of [].concat(s.recorte))cs.push(await caja(q));
    const m=s.margen??18,x=Math.max(0,Math.min(...cs.map(c=>c.x))-m),y=Math.max(0,Math.min(...cs.map(c=>c.y))-m);
    clip={x,y,width:Math.min(cw,Math.max(...cs.map(c=>c.x+c.w))+m)-x,height:Math.min(ch,Math.max(...cs.map(c=>c.y+c.h))+m)-y};
    if(s.ampliaDerecha)clip.width=Math.min(cw-x,clip.width+s.ampliaDerecha);
    if(s.maximo)clip.height=Math.min(clip.height,s.maximo);
   }
   await p.screenshot({path:`${out}/${s.id}.png`,...(clip?{clip,fullPage:true}:{fullPage:!!s.entera})});
   console.log(s.id,clip?Math.round(clip.width)+'×'+Math.round(clip.height):'');
  }catch(e){fallos++;console.log('FALLO',s.id,String(e).split('\n').slice(0,3).join(' '))}
  await ctx.close();
 }
 await browser.close();
 console.log(CAPTURAS.length,'capturas ·',fallos,'fallos');
 process.exit(fallos?1:0);
})().catch(e=>{console.error(e);process.exit(2)});
