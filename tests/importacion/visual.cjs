// Revisión visual de «Importar y exportar» recorriendo el asistente en un navegador real.
// Usa la instancia aislada y los datos ficticios de tests/visual.cjs (modo HOLD) y sus mismas
// comprobaciones de diseño (desbordes, objetivos táctiles, contraste, solapes).
//
//   OUT=/ruta/capturas node tests/importacion/visual.cjs
//
// Variables opcionales
//   MOTOR=chromium|webkit   navegador (por defecto chromium); WEBKIT_BIN=/ruta/al/lanzador
//   THEMES=claro,oscuro     temas que se recorren («auto» sigue al sistema, que se simula en oscuro)
//   WIDTHS=320,375,…        anchos comprobados      SHOTS=390,1440   anchos con captura
//   PORT=18790              puerto local de la instancia de prueba
const pw=require('playwright-core'),fs=require('fs'),cp=require('child_process'),path=require('path'),os=require('os');
const ROOT=path.resolve(__dirname,'../..');
const OUT=process.env.OUT||'';
const MOTOR=process.env.MOTOR||'chromium';
const WIDTHS=(process.env.WIDTHS||'320,375,390,430,768,900,1024,1100,1366,1440,1920').split(',').map(Number);
const SHOTS=(process.env.SHOTS||'').split(',').filter(Boolean).map(Number);
const THEMES=(process.env.THEMES||'claro,oscuro').split(',');
const PORT=Number(process.env.PORT||18790);
const FILES=path.join(__dirname,'archivos');
const {AUDIT}=require('../auditoria.cjs');
if(OUT)fs.mkdirSync(OUT,{recursive:true});
const tmp=fs.mkdtempSync(path.join(os.tmpdir(),'pul-importar-'));
// Archivo ficticio con un poco de todo: altas, duplicados (en el CRM y en el propio archivo) y errores.
const csv=n=>['Nombre;Empresa;NIF;Correo electrónico;Teléfono;Población;Provincia;Web;Observaciones',
 `Nuria Beltrán;Óptica Beltrán S.L.;B12345674;nuria${n}@opticabeltran.example;611 000 111;Girona;Girona;opticabeltran.example;Interesada en la tienda online`,
 `Óscar Gil;Carpintería Gil;;oscar${n}@carpinteriagil.example;611 000 222;Lleida;Lleida;;`,
 `Irene Soto;Soto Asesores;;irene${n}@sotoasesores.example;611 000 333;Tarragona;Tarragona;;Llamar por las mañanas`,
 `Raúl Peña;Peña Fisioterapia;;raul${n}@penafisio.example;611 000 444;Reus;Tarragona;;`,
 `Marta Ferrer;Clínica Dental Sonrisa;;marta@clinicasonrisa.example;600 111 222;Valencia;Valencia;;Dato nuevo de población`,
 `Jordi Puig;Talleres Puig e Hijos;;jordi@tallerespuig.example;600 999 000;Sabadell;Barcelona;;`,
 `Nuria Beltrán;Óptica Beltrán S.L.;;nuria${n}@opticabeltran.example;611 000 111;Girona;Girona;;Repetida en el archivo`,
 `Tomás Rey;Rey Instalaciones;12345678A;tomas(arroba)reyinstalaciones.example;611 000 555;Vic;Barcelona;;`,
 `Laura Cano;Cano Interiorismo;;laura@@canointeriorismo;611 000 666;Manresa;Barcelona;;`,
 `Diego Mora;Mora Transportes;;diego${n}@moratransportes.example;611 000 777;Figueres;Girona;;`,
 ''].join('\r\n');
(async()=>{
 const hold=path.join(tmp,'hold');
 const instance=cp.spawn('node',['tests/visual.cjs'],{cwd:ROOT,env:{...process.env,HOLD:hold,PORT:String(PORT),OUT:'',ONLY:''},stdio:['ignore','ignore','inherit']});
 let browser,failures=0;const report=[];
 try{
  for(let i=0;i<360&&!fs.existsSync(hold+'/sesion.json');i++){
   if(instance.exitCode!==null)throw new Error('La instancia de prueba no ha arrancado');
   await new Promise(r=>setTimeout(r,500));
  }
  const {origin,cookie}=JSON.parse(fs.readFileSync(hold+'/sesion.json','utf8'));
  browser=MOTOR==='webkit'?await pw.webkit.launch(process.env.WEBKIT_BIN?{executablePath:process.env.WEBKIT_BIN}:{})
   :await pw.chromium.launch({executablePath:process.env.CHROMIUM||'/usr/bin/chromium',args:['--ignore-certificate-errors','--no-sandbox']});
  for(const [turn,theme] of THEMES.entries()){
   const ctx=await browser.newContext({ignoreHTTPSErrors:true,locale:'es-ES',timezoneId:'Europe/Madrid',viewport:{width:1440,height:900},deviceScaleFactor:1,colorScheme:theme==='claro'?'light':'dark',reducedMotion:'reduce'});
   const [name,...v]=cookie.split('=');
   // En «auto» no hay preferencia guardada: el CRM sigue al sistema (aquí, en oscuro).
   await ctx.addCookies([{name,value:v.join('='),url:origin+'/crm',secure:true,httpOnly:true,sameSite:'Strict'},...(theme==='auto'?[]:[{name:'pul_tema',value:theme,url:origin+'/crm',secure:true}])]);
   const p=await ctx.newPage();p.setDefaultTimeout(15000);
   const problems=[];p.on('console',m=>{if(m.type()==='error')problems.push(m.text())});p.on('pageerror',e=>problems.push(String(e)));
   const audit=async(screen,open)=>{
    if(open)await p.evaluate(()=>{for(const d of document.querySelectorAll('main details'))d.open=true});
    for(const width of WIDTHS){
     await p.setViewportSize({width,height:width<700?844:900});
     await p.evaluate(()=>document.fonts.ready.then(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))));
     const bad=await p.evaluate(AUDIT,true);
     if(bad.length){failures+=bad.length;report.push(`${screen} [${theme} ${width}] `+bad.slice(0,6).join(' | ')+(bad.length>6?` (+${bad.length-6})`:''))}
     if(OUT&&SHOTS.includes(width))await p.screenshot({path:`${OUT}/${screen}-${width}-${theme}.png`,fullPage:true});
    }
    if(problems.length){failures++;report.push(`${screen} [${theme}] consola: `+problems.slice(0,2).join(' | '));problems.length=0}
    await p.setViewportSize({width:1440,height:900});
   };
   const go=async url=>{const r=await p.goto(origin+'/crm'+url,{waitUntil:'load'});if(!r||r.status()>=400){failures++;report.push(`${url} [${theme}] HTTP ${r?r.status():0}`)}};
   const main=p.locator('main');
   // Sube un archivo y avanza hasta la revisión; devuelve la base del borrador.
   const upload=async(kind,file,each)=>{
    await go('/datos/importar?tipo='+kind);
    if(each)await each('subir');
    await p.setInputFiles('main input[type=file]',file);
    if(each)await each('subir-archivo-elegido');
    await Promise.all([p.waitForURL(/\/archivo$/),main.locator('form.upl button').first().click()]);
    if(each)await each('archivo');
    await Promise.all([p.waitForURL(/\/columnas$/),main.locator('button[name=op][value=seguir]').click()]);
    if(each)await each('columnas');
    const seen=main.locator('input[name=visto]');if(await seen.count())await seen.check();
    await Promise.all([p.waitForURL(/\/revisar/,{timeout:60000}),main.locator('form.mapform button.primary').last().click()]);
    return new URL(p.url()).pathname.replace(/^\/crm/,'').replace(/\/revisar$/,'');
   };
   const confirm=async base=>{
    await go(base+'/confirmar');
    for(const box of ['repetir','confirmo']){const b=main.locator(`input[name=${box}]`);if(await b.count())await b.check()}
   };
   // ── Portada y asistente de clientes ──
   await go('/datos');await audit('01-importar-y-exportar');
   await go('/datos/importar');await audit('02-paso1-tipo');
   const file=path.join(tmp,`clientes-de-ejemplo-${turn}.csv`);fs.writeFileSync(file,'\ufeff'+csv(turn));
   const steps={subir:'03-paso2-subir','subir-archivo-elegido':'04-paso2-archivo-elegido',archivo:'05-paso3-archivo',columnas:'06-paso4-columnas'};
   const base=await upload('clientes',file,s=>audit(steps[s]));
   await audit('07-paso5-revisar');
   await go(base+'/revisar?f=E');await audit('08-paso5-errores');
   const fix=main.locator('a[href*="/fila/"]').first();
   if(await fix.count()){await Promise.all([p.waitForURL(/\/fila\//),fix.click()]);await audit('09-paso5-corregir-fila')}
   await go(base+'/revisar?f=R');await audit('10-paso5-duplicados',true);
   await go(base+'/revisar?f=E');
   const drop=main.locator('form:has(input[name=op][value=excluir_errores]) button');
   if(await drop.count())await Promise.all([p.waitForURL(/\/(revisar|progreso)/),drop.click()]);
   await p.waitForURL(/\/revisar/,{timeout:60000});
   await confirm(base);await audit('11-paso6-confirmar');
   await Promise.all([p.waitForURL(/\/datos\/lote\/[^/]+$/,{timeout:60000}),main.locator('form[action$="/confirmar"] button.primary').click()]);
   const batch=new URL(p.url()).pathname.replace(/^\/crm/,'');
   await audit('12-paso7-resultado',true);
   // ── Facturación histórica (sin asistente a la vista: solo para tener datos) ──
   const bills=path.join(tmp,`facturas-${turn}.csv`);fs.copyFileSync(path.join(FILES,'12-facturas-historicas.csv'),bills);
   const b2=await upload('facturas',bills);
   await audit('13-facturas-revisar');
   await confirm(b2);
   const ok=main.locator('form[action$="/confirmar"] button.primary');
   let bills_batch='';
   if(await ok.count()&&await ok.isEnabled()){await Promise.all([p.waitForURL(/\/datos\/lote\/[^/]+$/,{timeout:60000}),ok.click()]);bills_batch=new URL(p.url()).pathname.replace(/^\/crm/,'')}
   else{failures++;report.push(`facturas [${theme}] no se ha podido confirmar la importación`)}
   await go('/historico');await audit('14-facturacion-historica');
   // ── Historial, deshacer, exportar y accesos desde los módulos ──
   await go('/datos/historial');await audit('15-historial');
   await go(batch+'/deshacer');await audit('16-deshacer-vista-previa',true);
   for(const kind of ['clientes','facturas','oportunidades']){await go('/datos/exportar?tipo='+kind);await audit('17-exportar-'+kind)}
   await go('/datos');await audit('18-portada-con-historial');
   await go('/f/1');await audit('19-ficha-datos-y-oportunidades',true);
   for(const [n,u] of [['20-contactos','/contactos'],['21-catalogo','/catalogo'],['22-tablero','/tablero'],['23-proyectos','/proyectos'],['24-cobros','/cobros'],['25-documentos','/documentos'],['26-agenda','/agenda'],['27-ajustes','/ajustes']]){await go(u);await audit(n)}
   // Se deshacen los dos lotes para que el siguiente tema parta de los mismos datos.
   for(const [lot,shot] of [[bills_batch,''],[batch,'28-importacion-deshecha']]){
    if(!lot)continue;
    await go(lot+'/deshacer');
    const sure=main.locator('input[name=confirmo]');
    if(await sure.count()){await sure.check();await Promise.all([p.waitForURL(u=>!u.pathname.endsWith('/deshacer')),main.locator('form[action$="/deshacer"] button.primary').click()]);if(shot)await audit(shot,true)}
    else{failures++;report.push(`deshacer [${theme}] no se ofrece deshacer el lote ${lot}`)}
   }
   await ctx.close();
  }
  for(const line of report)console.log(line);
  console.log(`Incidencias de diseño (${MOTOR}):`,failures);
  if(failures)process.exitCode=1;
 }finally{
  if(browser)await browser.close();
  fs.mkdirSync(hold,{recursive:true});fs.writeFileSync(hold+'/stop','');
  await new Promise(ok=>instance.exitCode===null?instance.once('exit',ok):ok());
  fs.rmSync(tmp,{recursive:true,force:true});
 }
})().catch(e=>{console.error(e);process.exit(1)});
