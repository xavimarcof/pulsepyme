// Revisión visual de «Equipo y permisos» con la empresa ficticia de tests/permisos/demo.py.
// Arranca una instancia aislada, entra con cada perfil y comprueba el diseño (desbordes,
// objetivos táctiles, contraste, solapes) en móvil y escritorio, tema claro y oscuro.
//
//   OUT=/ruta/capturas node tests/permisos/visual.cjs
//
// Variables opcionales
//   WIDTHS=390,900,…    anchos que se comprueban         SHOTS=390,1440  anchos con captura
//   THEMES=claro,oscuro                                  ONLY=expresión  limita las pantallas
//   MOTOR=chromium|webkit   (webkit necesita WEBKIT=/ruta/al/lanzador)
//   DSF=2             densidad de las capturas (2 para enseñarlas a una persona)
const pw=require('playwright-core'),fs=require('fs'),http=require('http'),https=require('https'),cp=require('child_process'),path=require('path');
const {AUDIT}=require('../auditoria.cjs');
const OUT=process.env.OUT||'';
const WIDTHS=(process.env.WIDTHS||'390,900,1024,1366,1440').split(',').map(Number);
const SHOTS=(process.env.SHOTS||'390,1440').split(',').filter(Boolean).map(Number);
const THEMES=(process.env.THEMES||'claro,oscuro').split(',');
const ONLY=process.env.ONLY?new RegExp(process.env.ONLY):null;
const MOTOR=process.env.MOTOR||'chromium';
const PORT=Number(process.env.PORT||18790);
const dir=fs.mkdtempSync('/tmp/mos-permisos-');
if(OUT)fs.mkdirSync(OUT,{recursive:true});
const eq='/ajustes/equipo';
// La misma comprobación de tests/mobile.cjs (nada se sale de su caja, campos de 16 px y
// botones de 43 px de alto), para pasarla también por las pantallas nuevas.
const CAJA=()=>{
 const errors=[];
 if(document.documentElement.scrollWidth>innerWidth)errors.push('la página se desborda');
 // Solo el contenido: el menú y la barra de la aplicación ya los revisa tests/mobile.cjs.
 for(const e of (document.querySelector('main')||document.body).querySelectorAll('input,button,select,textarea,nav a,.btn,article,form,summary,h1,h2,.row,code,svg')){
  const r=e.getBoundingClientRect();
  if(!r.width||e.matches('.sr[aria-hidden=true][tabindex="-1"]'))continue;
  const parent=e.parentElement.closest('article,form,label,nav,main,section,header,body');
  const box=parent.getBoundingClientRect();
  const cs=getComputedStyle(parent);
  // Una tira que se desplaza de lado a propósito (pestañas de la lista de contactos) no es un desborde.
  const tira=/auto|scroll/.test(cs.overflowX)&&parent.scrollWidth>parent.clientWidth;
  const fuera=!tira&&(r.left<box.left+parseFloat(cs.paddingLeft)-1||r.right>box.right-parseFloat(cs.paddingRight)+1);
  const tactil=innerWidth<900; // con ratón los controles son más compactos a propósito
  const letra=tactil&&e.matches('input:not([type=checkbox],[type=file]),textarea,select')&&parseFloat(getComputedStyle(e).fontSize)<16;
  const bajo=tactil&&e.matches('button,nav a,summary')&&r.height<43;
  if(fuera||letra||bajo)errors.push(`${fuera?'fuera de su caja':letra?'letra menor de 16 px':'menos de 43 px de alto'}: ${e.tagName.toLowerCase()}${e.name?'[name='+e.name+']':''}${typeof e.className==='string'&&e.className?'.'+e.className.split(' ')[0]:''} «${(e.innerText||e.getAttribute('aria-label')||'').trim().slice(0,24)}» en ${parent.tagName.toLowerCase()}${typeof parent.className==='string'&&parent.className?'.'+parent.className.split(' ')[0]:''} (${Math.round(r.left)}–${Math.round(r.right)} en ${Math.round(box.left)}–${Math.round(box.right)})`);
 }
 return errors;
};
// Captura de la página entera. Se alarga la ventana en vez de componer trozos: así los
// elementos fijos (la barra inferior del móvil) salen una vez y en su sitio.
const shot=async(p,file,width)=>{
 const h=await p.evaluate(()=>Math.max(document.documentElement.scrollHeight,document.body.scrollHeight));
 const base=width<700?844:900;
 await p.setViewportSize({width,height:Math.min(Math.max(h,base),12000)});
 await p.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r))));
 await p.screenshot({path:file});
 await p.setViewportSize({width,height:base});
};
(async()=>{
 const seed=cp.spawn('python3',[path.join(__dirname,'demo.py'),dir,'--servir'],{stdio:['ignore','inherit','inherit'],env:{...process.env,BIN:process.env.BIN||''}});
 let browser,failures=0;const report=[];
 try{
  for(let i=0;i<600&&!fs.existsSync(dir+'/demo.json');i++){if(seed.exitCode!==null)throw Error('la siembra ha fallado');await new Promise(r=>setTimeout(r,200))}
  const demo=JSON.parse(fs.readFileSync(dir+'/demo.json','utf8')),U=demo.usuarios;
  cp.execFileSync('openssl',['req','-x509','-newkey','rsa:2048','-nodes','-keyout',dir+'/key','-out',dir+'/cert','-subj','/CN=localhost','-days','1'],{stdio:'ignore'});
  const tls={key:fs.readFileSync(dir+'/key'),cert:fs.readFileSync(dir+'/cert')};
  const ORIGIN='https://prueba.example';
  const proxy=(port,user)=>new Promise(ok=>{const s=https.createServer(tls,(req,res)=>{const a=http.request({socketPath:dir+'/web.sock',path:req.url,method:req.method,headers:{...req.headers,...(req.headers.origin?{origin:ORIGIN}:{}),'tailscale-user-login':user}},u=>{res.writeHead(u.statusCode,u.headers);u.pipe(res)});a.on('error',()=>res.destroy());req.pipe(a)});s.listen(port,'127.0.0.1',()=>ok(s))});
  const claves=Object.keys(U).filter(k=>U[k].perfil);
  for(const [i,k] of claves.entries())await proxy(PORT+i,U[k].login);
  // Pantallas de administración, vistas por la propietaria
  const ADMIN=[
   ['perfil-ana-inicio',''],['equipo-usuarios',eq],['equipo-usuarios-suspendidos',eq+'/usuarios?estado=suspendido'],['equipo-alta-paso-1',eq+'/usuarios/nuevo'],
   ['equipo-ficha-usuario',`${eq}/usuarios/${U.carlos.id}`],['equipo-permisos-efectivos',`${eq}/usuarios/${U.carlos.id}?ver=permisos`],
   ['equipo-roles',eq+'/roles'],['equipo-matriz-completa',eq+'/roles?ver=matriz'],['equipo-rol-comercial',eq+'/roles/comercial'],
   ['equipo-rol-a-medida',`${eq}/roles/${demo.rol_a_medida}`],['equipo-grupos',eq+'/grupos'],['equipo-grupo',`${eq}/grupos/${demo.grupos['Ventas Norte']}`],
   ['equipo-seguridad',eq+'/seguridad'],['equipo-quien-entra',eq+'/dominios'],['equipo-registro',eq+'/registro'],['mi-cuenta','/cuenta'],['conectores-mcp','/ajustes/mcp'],['ajustes','/ajustes'],
  ];
  // Lo que ve cada perfil al entrar y en su pantalla más característica
  const PROPIA={bruno:eq,carla:'/tablero',carlos:'/contactos',laura:'/f/2',fede:'/cobros',gema:'/cobros',hugo:'/proyectos',ines:'/proyectos',javi:'/contactos',marta:'/contactos',nora:'/informe',oscar:'/f/7'};
  browser=await pw[MOTOR].launch(MOTOR==='webkit'?{executablePath:process.env.WEBKIT}:{executablePath:process.env.CHROMIUM||'/usr/bin/chromium',args:['--ignore-certificate-errors','--no-sandbox']});
  for(const theme of THEMES){
   const run=async(k,screens,before)=>{
    const port=PORT+claves.indexOf(k),base='https://127.0.0.1:'+port,cookie=demo.sesiones[U[k].login];
    const ctx=await browser.newContext({ignoreHTTPSErrors:true,locale:'es-ES',timezoneId:'Europe/Madrid',viewport:{width:1440,height:900},deviceScaleFactor:Number(process.env.DSF||1),colorScheme:theme==='oscuro'?'dark':'light',reducedMotion:'reduce'});
    const [name,...v]=cookie.split('=');
    await ctx.addCookies([{name,value:v.join('='),url:base+'/crm',secure:true,httpOnly:true,sameSite:'Strict'},{name:'mos_tema',value:theme,url:base+'/crm',secure:true}]);
    const p=await ctx.newPage();p.setDefaultTimeout(8000);
    const problems=[];p.on('console',m=>{if(m.type()==='error')problems.push(m.text())});p.on('pageerror',e=>problems.push(String(e)));
    if(before)await before(p,base);
    for(const [name,url] of screens){
     if(ONLY&&!ONLY.test(name))continue;
     problems.length=0;
     if(url!==null){
      const res=await p.goto(base+'/crm'+url,{waitUntil:'load'});
      const status=res?res.status():0;
      if(status>=400){failures++;report.push(`${name} [${theme}] HTTP ${status}`);continue}
     }
     for(const width of WIDTHS){
      await p.setViewportSize({width,height:width<700?844:900});
      await p.evaluate(()=>document.fonts.ready.then(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))));
      if(process.env.EVAL)console.log(name,width,JSON.stringify(await p.evaluate(process.env.EVAL)));
      const bad=(await p.evaluate(AUDIT,true)).concat(process.env.CAJA==='0'?[]:await p.evaluate(CAJA));
      if(bad.length){failures+=bad.length;report.push(`${name} [${theme} ${width}] `+bad.slice(0,6).join(' | ')+(bad.length>6?` (+${bad.length-6})`:''))}
      if(OUT&&SHOTS.includes(width))await shot(p,`${OUT}/${name}-${width}-${theme}.png`,width);
     }
     if(problems.length){failures++;report.push(`${name} [${theme}] consola: `+problems.slice(0,2).join(' | '))}
    }
    return {ctx,p,base};
   };
   // Una gestoría que solo ve las facturas: sin ella, «Quién puede entrar» saldría vacía.
   const externa=async(p,base)=>{
    await p.goto(base+'/crm'+eq+'/dominios',{waitUntil:'load'});
    if(await p.getByText('Gestoría Luna').count())return;
    await p.locator('details:has(select[name="m.facturacion"])').evaluate(e=>{e.open=true});
    const f=p.locator('form:has(select[name="m.facturacion"])');
    await f.locator('[name=nombre]').fill('Gestoría Luna');await f.locator('[name=direcciones]').fill('gestorialuna.example');
    for(const m of ['facturacion','cobros','vencimientos'])await f.locator(`[name="m.${m}"]`).selectOption('ver');
    await Promise.all([p.waitForNavigation({waitUntil:'load'}),f.locator('button.primary').click()]);
    if(!await p.getByText('Gestoría Luna').count())throw Error('no se ha abierto el CRM a la empresa de fuera');
   };
   const admin=await run('ana',ADMIN,externa);
   // Alta en cinco pasos: se recorre hasta el resumen sin llegar a crear a nadie
   if(!ONLY||ONLY.test('equipo-alta-paso-2')){
    const p=admin.p;
    await p.goto(admin.base+'/crm'+eq+'/usuarios/nuevo',{waitUntil:'load'});
    await p.fill('main input[name=nombre]','Sara');await p.fill('main input[name=apellidos]','Campos');await p.fill('main input[name=login]','sara.campos@demo.example');
    for(let paso=2;paso<=5;paso++){
     if(paso===3){const rol=p.locator("main input[name=rol][value=comercial]");if(await rol.count())await rol.check()}
     await Promise.all([p.waitForNavigation({waitUntil:'load'}),p.click(`main button.primary[name=paso][value='${paso}']`)]);
     for(const width of WIDTHS){
      await p.setViewportSize({width,height:width<700?844:900});
      const bad=(await p.evaluate(AUDIT,true)).concat(process.env.CAJA==='0'?[]:await p.evaluate(CAJA));
      if(bad.length){failures+=bad.length;report.push(`equipo-alta-paso-${paso} [${theme} ${width}] `+bad.slice(0,6).join(' | '))}
      if(OUT&&SHOTS.includes(width))await shot(p,`${OUT}/equipo-alta-paso-${paso}-${width}-${theme}.png`,width);
     }
    }
   }
   // Permisos de una persona: «Ve», también «Como el rol», es el tope de los otros dos selectores
   if(!ONLY||ONLY.test('equipo-topes')){
    const p=admin.p;
    await p.goto(admin.base+'/crm'+eq+'/usuarios/'+U.carlos.id,{waitUntil:'load'});
    const topes=await p.evaluate(()=>{
     const [ve,...otros]=['ov','ow','oi'].map(n=>document.querySelector(`select[name='${n}.presupuestos']`));
     const libres=()=>otros.map(s=>[...s.options].filter(o=>!o.disabled).map(o=>o.value).join('')).join(' ');
     const pon=(s,v)=>{s.value=v;s.dispatchEvent(new Event('change',{bubbles:true}))};
     const visto=[libres()];
     pon(ve,'5');visto.push(libres());
     otros.forEach(s=>pon(s,'5'));pon(ve,'3');visto.push(otros.map(s=>s.value).join(' '));
     pon(ve,'');visto.push(otros.map(s=>s.value).join(' '),libres());
     return visto.join(' · ');
    });
    if(topes!=='1 1 · 12345 12345 · 3 3 · 1 1 · 1 1'){failures++;report.push('equipo-topes: '+topes)}
   }
   // Asistente: una consulta y una propuesta pendiente de confirmar
   if(!ONLY||ONLY.test('asistente')){
    const p=admin.p;
    for(const q of ['¿Quién tiene acceso a la facturación?','Suspende a Laura y reasigna sus oportunidades a Carlos']){
     await p.goto(admin.base+'/crm/chat',{waitUntil:'load'});
     await p.fill('form.ask textarea[name=q]',q);await Promise.all([p.waitForNavigation({waitUntil:'load'}),p.click("form.ask button[aria-label='Preguntar']")]);
    }
    for(const width of WIDTHS){
     await p.setViewportSize({width,height:width<700?844:900});
     const bad=(await p.evaluate(AUDIT,true)).concat(process.env.CAJA==='0'?[]:await p.evaluate(CAJA));
     if(bad.length){failures+=bad.length;report.push(`asistente-equipo [${theme} ${width}] `+bad.slice(0,6).join(' | '))}
     if(OUT&&SHOTS.includes(width))await shot(p,`${OUT}/asistente-equipo-${width}-${theme}.png`,width);
    }
   }
   // «Ver como»: la propietaria mira el CRM con los ojos de un comercial, sin sesión de esa persona
   if(!ONLY||ONLY.test('vista-previa')){
    const p=admin.p;
    await p.goto(admin.base+'/crm'+eq+'/usuarios/'+U.carlos.id+'?ver=permisos',{waitUntil:'load'});
    const boton=p.locator("main button[name=ver]").first();
    if(await boton.count()){
     await Promise.all([p.waitForNavigation({waitUntil:'load'}),boton.click()]);
     for(const [name,url] of [['vista-previa-inicio',''],['vista-previa-contactos','/contactos']]){
      await p.goto(admin.base+'/crm'+url,{waitUntil:'load'});
      for(const width of WIDTHS){
       await p.setViewportSize({width,height:width<700?844:900});
       const bad=(await p.evaluate(AUDIT,true)).concat(process.env.CAJA==='0'?[]:await p.evaluate(CAJA));
       if(bad.length){failures+=bad.length;report.push(`${name} [${theme} ${width}] `+bad.slice(0,6).join(' | '))}
       if(OUT&&SHOTS.includes(width))await shot(p,`${OUT}/${name}-${width}-${theme}.png`,width);
      }
     }
     // Se sale de la vista previa para no dejar la sesión de la propietaria en solo lectura
     const salir=p.locator(".previewbar button").first();
     if(await salir.count())await Promise.all([p.waitForNavigation({waitUntil:'load'}),salir.click()]);
    }else{failures++;report.push('vista-previa: no hay botón «Ver como»')}
   }
   await admin.ctx.close();
   for(const k of claves.filter(k=>k!=='ana')){
    const r=await run(k,[[`perfil-${k}-inicio`,''],[`perfil-${k}-trabajo`,PROPIA[k]||'']]);
    await r.ctx.close();
   }
  }
  for(const line of report)console.log(line);
  console.log('Incidencias de diseño:',failures);
  if(failures)process.exitCode=1;
 }finally{
  if(browser)await browser.close();
  fs.writeFileSync(dir+'/parar','');
  await new Promise(r=>seed.exitCode!==null?r():seed.on('exit',r));
  fs.rmSync(dir,{recursive:true,force:true});
 }
 process.exit(process.exitCode||0);
})().catch(e=>{console.error(e);process.exit(1)});
