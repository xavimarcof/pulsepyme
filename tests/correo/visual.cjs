// Auditoría visual del correo sobre una instancia ficticia servida por `arnes.py --servir`.
// No toca datos reales ni envía nada: el proveedor es el simulador local.
//
//   python3 -B tests/correo/arnes.py /ruta/datos --servir &
//   DIR=/ruta/datos OUT=/ruta/capturas node tests/correo/visual.cjs
//
// Variables opcionales
//   MOTOR=chromium|webkit   (con webkit, WEBKIT=/ruta/al/lanzador)
//   WIDTHS=320,…,1920       anchos que se comprueban (por defecto los doce del encargo)
//   THEMES=claro,oscuro,auto
//   SHOTS=390,1440          anchos en los que además se guarda captura
//   ONLY=expresión          limita las pantallas por nombre
//   PANTALLAS=lista.json    otra lista de pantallas (la usa tests/integraciones)
//
// En cada pantalla, ancho y tema se aplican las mismas reglas que al resto del CRM
// (tests/auditoria.cjs: desbordes, objetivos táctiles, letra, contraste AA y solapes) y, en
// los anchos táctiles, las de tests/mobile.cjs (cada control dentro de su caja, campos de
// 16 px y botones de 43 px). Además: errores de consola y peticiones a otros servidores.
const pw=require('playwright-core'),fs=require('fs'),http=require('http'),https=require('https'),cp=require('child_process'),path=require('path');
const {AUDIT}=require(path.join(__dirname,'..','auditoria.cjs'));
const dir=process.env.DIR,out=process.env.OUT||'';
if(!dir||!fs.existsSync(dir+'/demo.json')){console.error('Falta DIR (directorio de la instancia servida por arnes.py --servir)');process.exit(2)}
const list=(v,d)=>(process.env[v]||d).split(',').filter(Boolean);
const WIDTHS=list('WIDTHS','320,360,375,390,430,600,768,844,1024,1366,1440,1920').map(Number);
const THEMES=list('THEMES','claro,oscuro,auto');
const SHOTS=list('SHOTS','').map(Number);
const ONLY=process.env.ONLY?new RegExp(process.env.ONLY):null;
const motor=process.env.MOTOR||'chromium';
// [nombre, persona, dirección, pasos]. Pasos: click:selector · wait:ms · key:Tecla · fill:selector=valor
// En los pasos, {n} es un número distinto en cada revisión (para no repetir siempre el mismo buzón).
const SCREENS=(process.env.PANTALLAS?JSON.parse(fs.readFileSync(process.env.PANTALLAS,'utf8')):[
 ['bandeja','ana','/buzon'],
 ['bandeja-no-leidos','ana','/buzon?v=noleidos'],
 ['bandeja-busqueda','ana','/buzon?q=presupuesto'],
 ['bandeja-sin-resultados','ana','/buzon?q=zzzxqj'],
 ['bandeja-seleccion','ana','/buzon','click:#filas li:nth-child(2) .mck input>>click:#filas li:nth-child(3) .mck input'],
 ['bandeja-carpetas','ana','/buzon','click:.mmenu'],
 ['bandeja-busqueda-avanzada','ana','/buzon','click:.madv>summary'],
 ['mensaje','ana','/buzon?m=25'],
 ['conversacion','ana','/buzon?m=162'],
 ['boletin','ana','/buzon?m=5'],
 ['factura-adjunto','ana','/buzon?m=253'],
 ['mensaje-texto','ana','/buzon?m=25&texto=1'],
 ['redactar','ana','/buzon/redactar'],
 ['responder','ana','/buzon/redactar?r=25'],
 ['reenviar','ana','/buzon/redactar?rv=253'],
 ['salida','ana','/buzon/salida'],
 ['preferencias','ana','/buzon/preferencias'],
 ['ajustes-correo','ana','/ajustes/correo'],
 ['ajustes-cuenta','ana','/ajustes/correo/cuenta/1'],
 ['ajustes-reglas','ana','/ajustes/correo/reglas'],
 ['bandeja-personal','carlos','/buzon'],
 ['mensaje-personal','carlos','/buzon','click:#filas li:first-child a.mlink'],
]).filter(s=>!ONLY||ONLY.test(s[0]));
// Las mismas reglas de tests/mobile.cjs, dentro de la página.
const BOXES=()=>{
 const errors=[];
 const shown=e=>{const s=getComputedStyle(e);if(s.visibility==='hidden'||s.display==='none')return false;return !e.closest('[hidden]')&&!e.closest('details:not([open]) > :not(summary)')};
 for(const e of document.querySelectorAll('input,button,select,textarea,nav a,.btn,article,form,summary,h1,h2,.row,code,svg')){
  const r=e.getBoundingClientRect();
  if(!r.width||!shown(e))continue;
  const parent=e.parentElement.closest('article,form,label,nav,main,section,header,body');
  const box=parent.getBoundingClientRect(),cs=getComputedStyle(parent);
  const name=e.tagName+'.'+(e.name||e.className.baseVal||e.className||'');
  if(r.left<box.left+parseFloat(cs.paddingLeft)-1||r.right>box.right-parseFloat(cs.paddingRight)+1)errors.push('fuera de su caja '+name+' '+Math.round(r.left)+'–'+Math.round(r.right)+' en '+parent.tagName+'.'+parent.className+' '+Math.round(box.left+parseFloat(cs.paddingLeft))+'–'+Math.round(box.right-parseFloat(cs.paddingRight)));
  if(e.matches('input:not([type=checkbox],[type=radio],[type=file],[type=hidden]),textarea,select')&&parseFloat(getComputedStyle(e).fontSize)<16)errors.push('campo <16px '+name);
  if(e.matches('button,nav a,summary')&&r.height<43)errors.push('control bajo '+name+' '+Math.round(r.height));
 }
 return [...new Set(errors)];
};
(async()=>{
 if(out)fs.mkdirSync(out,{recursive:true});
 const demo=JSON.parse(fs.readFileSync(dir+'/demo.json','utf8')),U=demo.usuarios;
 if(!fs.existsSync(dir+'/key'))cp.execFileSync('openssl',['req','-x509','-newkey','rsa:2048','-nodes','-keyout',dir+'/key','-out',dir+'/cert','-subj','/CN=localhost','-days','1'],{stdio:'ignore'});
 const tls={key:fs.readFileSync(dir+'/key'),cert:fs.readFileSync(dir+'/cert')};
 const ORIGIN='https://prueba.example';
 const ports={};let next=Number(process.env.PORT||(motor==='webkit'?18990:18940));
 const proxy=user=>new Promise(ok=>{const port=next++;const s=https.createServer(tls,(req,res)=>{const a=http.request({socketPath:dir+'/web.sock',path:req.url,method:req.method,headers:{...req.headers,...(req.headers.origin?{origin:ORIGIN}:{}),'tailscale-user-login':user}},u=>{res.writeHead(u.statusCode,u.headers);u.pipe(res)});a.on('error',()=>res.destroy());req.pipe(a)});s.listen(port,'127.0.0.1',()=>ok(port))});
 const browser=await pw[motor].launch(motor==='webkit'?{executablePath:process.env.WEBKIT}:{executablePath:process.env.CHROMIUM||'/usr/bin/chromium',args:['--ignore-certificate-errors','--no-sandbox']});
 let checks=0,incidents=0,shots=0;const t0=Date.now(),worst={};
 for(const theme of THEMES)for(const width of WIDTHS){
  // Hasta 1024 se prueba como pantalla táctil (móvil y tableta); a partir de ahí, con ratón.
  const touch=width<=1024,mobile=width<700;
  const byUser={};
  for(const [name,who,url,steps] of SCREENS){
   const login=U[who].login;
   if(!ports[who])ports[who]=await proxy(login);
   const base='https://127.0.0.1:'+ports[who];
   if(!byUser[who]){
    // «auto» sigue al sistema: se prueba con el sistema en oscuro, que es donde difiere de «claro».
    const ctx=await browser.newContext({ignoreHTTPSErrors:true,locale:'es-ES',timezoneId:'Europe/Madrid',viewport:{width,height:width===844?390:mobile?812:900},colorScheme:theme==='claro'?'light':'dark',reducedMotion:'reduce',hasTouch:touch,isMobile:touch&&motor!=='webkit'});
    const [cn,...v]=demo.sesiones[login].split('=');
    await ctx.addCookies([{name:cn,value:v.join('='),url:base+'/crm',secure:true,httpOnly:true,sameSite:'Strict'},{name:'pul_tema',value:theme,url:base+'/crm',secure:true}]);
    byUser[who]=ctx;
   }
   const p=await byUser[who].newPage();p.setDefaultTimeout(8000);
   const problems=[];
   p.on('console',m=>{if(m.type()==='error')problems.push('consola: '+m.text().slice(0,160))});
   p.on('pageerror',e=>problems.push('error de página: '+String(e).slice(0,160)));
   p.on('request',r=>{const u=r.url();if(!u.startsWith(base)&&!u.startsWith('data:')&&!u.startsWith('blob:')&&!u.startsWith('about:'))problems.push('petición externa: '+u.slice(0,120))});
   let status=0;
   try{
    const res=await p.goto(base+'/crm'+url,{waitUntil:'load'});status=res.status();
    for(const st of (steps||'').replaceAll('{n}',checks+1).split('>>').filter(Boolean)){
     const i=st.indexOf(':'),op=st.slice(0,i),arg=st.slice(i+1);
     if(op==='click'){const l=p.locator(arg).first();if(await l.isVisible())await l.click();}
     else if(op==='wait')await p.waitForTimeout(Number(arg));
     else if(op==='key')await p.keyboard.press(arg);
     else if(op==='fill'){const j=arg.lastIndexOf('=');await p.fill(arg.slice(0,j),arg.slice(j+1))}
    }
    await p.evaluate(()=>document.fonts.ready.then(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))));
    await p.waitForTimeout(120);
    if(status!==200)problems.push('estado '+status);
    problems.push(...await p.evaluate(AUDIT));
    if(touch)problems.push(...await p.evaluate(BOXES));
    // Un botón cuyo texto se parte en tres líneas o más es un botón roto, pase lo que pase con su caja.
    problems.push(...await p.evaluate(()=>[...document.querySelectorAll('button,.btn,summary.btn')].filter(e=>{const r=e.getBoundingClientRect(),s=getComputedStyle(e);if(!r.width||s.visibility==='hidden'||e.closest('details:not([open]) > :not(summary)'))return false;const tops=[],w=document.createTreeWalker(e,NodeFilter.SHOW_TEXT);for(let n;(n=w.nextNode());){if(!n.data.trim())continue;const g=document.createRange();g.selectNodeContents(n);for(const q of g.getClientRects())if(q.width>0&&!tops.some(t=>Math.abs(t-q.top)<3))tops.push(q.top)}const words=e.textContent.trim().split(/\s+/).length;return tops.length>=3||tops.length>words}).map(e=>'botón partido en varias líneas «'+e.textContent.trim().slice(0,24)+'»')));
    // Los logotipos no se estiran ni se encogen: ocupan justo el tamaño con el que se piden.
    problems.push(...await p.evaluate(()=>[...document.querySelectorAll('.logo')].filter(e=>{const r=e.getBoundingClientRect(),s=parseFloat(getComputedStyle(e).getPropertyValue('--s'));return r.width&&(Math.abs(r.width-s)>1||Math.abs(r.height-s)>1)}).map(e=>{const r=e.getBoundingClientRect();return 'logotipo deformado '+Math.round(r.width)+'×'+Math.round(r.height)+' en '+e.parentElement.className})));
    // El contenido del correo vive en un marco aislado: no debe poder ejecutar nada.
    for(const f of p.frames().slice(1)){
     const sandbox=await f.frameElement().then(e=>e.getAttribute('sandbox')).catch(()=>null);
     if(sandbox===null||/allow-scripts|allow-forms|allow-top-navigation|allow-modals|allow-downloads|allow-pointer-lock/.test(sandbox))problems.push('marco sin aislar: sandbox='+JSON.stringify(sandbox));
    }
    if(out&&SHOTS.includes(width)){await p.screenshot({path:`${out}/${name}-${width}-${theme}.png`});shots++}
   }catch(e){problems.push('excepción: '+String(e).slice(0,200))}
   checks++;
   if(problems.length){incidents+=problems.length;worst[name]=(worst[name]||0)+problems.length;console.log(`${name} [${theme} ${width}] `+problems.slice(0,6).join(' | ')+(problems.length>6?` (+${problems.length-6})`:''))}
   await p.close();
  }
  for(const c of Object.values(byUser))await c.close();
 }
 await browser.close();
 const top=Object.entries(worst).sort((a,b)=>b[1]-a[1]).slice(0,8).map(([k,v])=>k+' '+v).join(', ');
 console.log(`Auditoría visual del correo (${motor}): ${SCREENS.length} pantallas × ${WIDTHS.length} anchos × ${THEMES.length} temas = ${checks} revisiones · ${incidents} incidencias · ${shots} capturas · ${Math.round((Date.now()-t0)/1000)} s`+(top?` · por pantalla: ${top}`:''));
 process.exit(incidents?1:0);
})().catch(e=>{console.error(e);process.exit(2)});
