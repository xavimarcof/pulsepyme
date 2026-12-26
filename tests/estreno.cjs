// La primera vez, con un navegador de verdad y como la vive una persona: abre el enlace, elige cómo empezar y
// sigue los pasos en los tres niveles, en un ordenador de prueba (http://localhost) y en internet.
//
//   NODE_PATH=… node tests/estreno.cjs [PRUEBA]   BIN, PORT, OUT (carpeta de capturas) y ONLY (expresión) opcionales
//
// Todo pasa sin JavaScript: si un paso lo necesitara, aquí no se podría dar. Los datos son ficticios y no sale
// ningún correo ni petición de la instancia.
const {chromium}=require('playwright-core'),fs=require('fs'),os=require('os'),http=require('http'),https=require('https'),cp=require('child_process'),crypto=require('crypto'),path=require('path');
const {AUDIT}=require('./auditoria.cjs');
const BIN=process.env.BIN||path.join(__dirname,'../target/release/pulsepyme'),PORT=Number(process.env.PORT||12530),OUT=process.env.OUT||'',ONLY=process.env.ONLY?new RegExp(process.env.ONLY):null;
const CLAVE='tres tristes tigres 26',CORREO='ana@taller.example';
const VISTAS=[[1280,800,'claro'],[390,844,'claro'],[320,640,'oscuro']];
let fallos=0,hechas=0;
const ok=(que,bien,mas='')=>{hechas++;if(!bien){fallos++;console.log('FALLO · '+que+(mas?' · '+mas:''))}else if(process.env.VERBOSE)console.log('bien · '+que)};
const espera=ms=>new Promise(r=>setTimeout(r,ms));
const otp=seed=>{const a='ABCDEFGHIJKLMNOPQRSTUVWXYZ234567';let bits='';for(const c of seed)bits+=a.indexOf(c).toString(2).padStart(5,'0');const key=Buffer.from(bits.match(/.{8}/g).map(b=>parseInt(b,2))),n=Buffer.alloc(8);n.writeBigUInt64BE(BigInt(Math.floor(Date.now()/30000)));const h=crypto.createHmac('sha1',key).update(n).digest(),i=h[19]&15;return String((h.readUInt32BE(i)&0x7fffffff)%1e6).padStart(6,'0')};

/** Una instalación recién hecha, con su enlace. */
class Crm{
 constructor(modo,puerto){
  this.modo=modo;this.puerto=puerto;this.dir=fs.mkdtempSync(path.join(process.env.TMPDIR||os.tmpdir(),'estreno-'));
  this.origen=modo==='local'?`http://localhost:${puerto}`:`https://127.0.0.1:${puerto}`;
  for(const n of ['pulsepyme-totp','pulsepyme-agents'])fs.writeFileSync(path.join(this.dir,n),crypto.randomBytes(32));
  this.enlace();
 }
 enlace(){const llave=crypto.randomBytes(32).toString('hex');this.url=`${this.origen}/crm/unirse/${llave}`;this.setup=crypto.createHash('sha256').update(llave).digest('hex')+':'+(Math.floor(Date.now()/1000)+86400)}
 async abre(){
  
  fs.rmSync(this.dir+'/web.sock',{force:true});
  this.proc=cp.spawn(BIN,['serve'],{cwd:this.dir,stdio:['ignore','ignore',fs.openSync(this.dir+'/salida.log','a')],env:{PATH:'/usr/bin:/bin',HOME:'/nonexistent',CREDENTIALS_DIRECTORY:this.dir,CRM_RUN:this.dir,CRM_ACCESS:this.modo,CRM_ORIGIN:this.origen,CRM_SETUP:this.setup}});
  for(let i=0;i<100&&!fs.existsSync(this.dir+'/web.sock');i++)await espera(50);
  if(!fs.existsSync(this.dir+'/web.sock'))throw new Error('no arranca: '+fs.readFileSync(this.dir+'/salida.log','utf8'));
  if(this.puerta)return this;
  const pasa=(req,res)=>{const a=http.request({socketPath:this.dir+'/web.sock',path:req.url,method:req.method,headers:req.headers},u=>{res.writeHead(u.statusCode,u.headers);u.pipe(res)});a.on('error',()=>res.destroy());req.pipe(a)};
  if(this.modo==='local')this.puerta=http.createServer(pasa);
  else{cp.execFileSync('openssl',['req','-x509','-newkey','rsa:2048','-nodes','-keyout',this.dir+'/key','-out',this.dir+'/cert','-subj','/CN=localhost','-days','1'],{stdio:'ignore'});this.puerta=https.createServer({key:fs.readFileSync(this.dir+'/key'),cert:fs.readFileSync(this.dir+'/cert')},pasa)}
  await new Promise(r=>this.puerta.listen(this.puerto,'127.0.0.1',r));this.puerta.unref();
  return this;
 }
 async cierra(){this.proc.kill();await new Promise(r=>this.proc.exitCode===null?this.proc.once('exit',r):r())}
 async fin(){await this.cierra();if(this.puerta){this.puerta.closeAllConnections();await new Promise(r=>this.puerta.close(r))}if(!process.env.KEEP)fs.rmSync(this.dir,{recursive:true,force:true})}
}

/** Una persona delante de su navegador. Cuenta las pantallas que ve. */
class Persona{
 constructor(nav,crm,nombre){this.nav=nav;this.crm=crm;this.nombre=nombre;this.vistas=0}
 async llega(){this.ctx=await this.nav.newContext({javaScriptEnabled:false,ignoreHTTPSErrors:true,locale:'es-ES',viewport:{width:1280,height:800},reducedMotion:'reduce'});this.p=await this.ctx.newPage();this.p.setDefaultTimeout(8000);return this}
 async ve(url){const r=await this.p.goto(url.startsWith('http')?url:this.crm.origen+'/crm'+url);this.vistas++;return r.status()}
 async pulsa(que){await Promise.all([this.p.waitForNavigation(),this.p.locator(que).first().click()]);this.vistas++}
 boton(texto){return this.pulsa(`main button:has-text("${texto}")`)}
 texto(){return this.p.locator('body').innerText()}
 ruta(){return new URL(this.p.url()).pathname.replace('/crm','')||'/'}
 /** Mira la pantalla en los tres tamaños, la repasa y, si se piden, guarda las capturas. */
 async mira(nombre){
  nombre=this.nombre+'-'+nombre;
  if(ONLY&&!ONLY.test(nombre))return;
  const cookies=await this.ctx.cookies(),antes=cookies.filter(c=>c.name==='pul_tema');
  // Se mira en otra página con JavaScript, que es como se mide; lo que se pinta es lo mismo.
  const ctx=await this.nav.newContext({ignoreHTTPSErrors:true,locale:'es-ES',reducedMotion:'reduce'});
  const html=await this.p.content();
  for(const [w,h,tema] of VISTAS){
   const p=await ctx.newPage(),errores=[];await p.setViewportSize({width:w,height:h});p.on('pageerror',e=>errores.push(String(e)));
   await ctx.addCookies([...cookies.filter(c=>c.name!=='pul_tema'),{name:'pul_tema',value:tema,url:this.crm.origen+'/crm'}]);
   // Una pantalla que sale de un envío no se puede volver a pedir: se pinta lo que ha llegado.
   await p.route(this.p.url(),r=>r.fulfill({contentType:'text/html; charset=utf-8',body:html.replace(/<html[^>]*>/,t=>t.replace(/ data-theme="?\w+"?/,'').replace('<html','<html data-theme='+(tema==='oscuro'?'dark':'light')))}));
   await p.goto(this.p.url());await p.evaluate(()=>document.fonts.ready);
   // Los filtros del correo tienen su propia revisión, en tests/correo.
   const mal=(await p.evaluate(AUDIT,true)).filter(m=>!/a\.chip/.test(m));
   ok(`${nombre} a ${w} px (${tema}) se ve bien`,!mal.length,mal.slice(0,5).join(' | '));
   ok(`${nombre} a ${w} px (${tema}): sus guiones no fallan`,!errores.length,errores.join(' | '));
   if(OUT)await p.screenshot({path:`${OUT}/${nombre}-${w}-${tema}.png`,fullPage:true});
   await p.close();
  }
  await ctx.close();
 }
}
module.exports={Crm,Persona,otp,CLAVE,CORREO,ok};
if(require.main===module)(async()=>{
 const nav=await chromium.launch({executablePath:process.env.CHROMIUM||'/usr/bin/chromium',args:['--ignore-certificate-errors','--no-sandbox']});
 if(OUT)fs.mkdirSync(OUT,{recursive:true});
 try{
  for(const [nombre,prueba] of Object.entries(PRUEBAS)){if(process.argv[2]&&!nombre.includes(process.argv[2]))continue;console.log('· '+nombre);try{await prueba(nav)}catch(e){fallos++;console.log('FALLO · '+nombre+' · '+String(e.stack||e).slice(0,900))}}
 }finally{await nav.close()}
 console.log(`${hechas-fallos} de ${hechas} comprobaciones bien`);
 process.exitCode=fallos?1:0;
})();
const cuenta=async(a,mas={})=>{for(const [k,v] of Object.entries({nombre:'Ana',correo:CORREO,clave:CLAVE,clave2:CLAVE,...mas}))await a.p.fill(`[name=${k}]`,v)};
/** Vincula la aplicación del móvil con la clave que enseña la pantalla y la devuelve. */
const vincula=async(a,mira='')=>{
 const clave=(await a.p.locator('#seed').textContent()).trim();
 if(mira)await a.mira(mira);
 await a.p.fill('main form:not(:has(.plain)) input:not([type=hidden])',otp(clave));await a.boton('Verificar');
 ok('Salen los códigos de recuperación',await a.p.locator('.codes code').count()===8);
 return clave;
};
/** Espera a que cambie el código del móvil: cada uno sirve una vez. */
const otro=async()=>{const t=Math.floor(Date.now()/30000);while(Math.floor(Date.now()/30000)===t)await espera(500)};
const entra=async(a,clave='')=>{
 await a.ve('');await a.p.fill('[name=correo]',CORREO);await a.p.fill('[name=clave]',CLAVE);await a.boton('Continuar');
 if(clave){await otro();await a.p.fill('main form >> nth=0 >> input:not([type=hidden])',otp(clave));await a.boton('Entrar')}
};
/** Lo que no puede leer nadie en el nivel sencillo. */
const JERGA=/\b(leads?|pipeline|MCP|APIs?|webhooks?|tokens?|endpoints?|backend|dashboard|onboarding|kanban)\b/i;
// Palabras ajenas, que hay que decir como las dice quien las puso: la «clave de API» de cada proveedor de IA y la
// norma de Google sobre sus «servicios de API». Y los agentes a medida, que son de montar una conexión propia.
const AJENAS=/^\/crm\/(ajustes\/(ia|correo)|agentes)/;
/** Recorre lo que se ve en el nivel sencillo siguiendo los enlaces a la vista. */
const recorre=async(a,tope=70)=>{
 const vistas=new Set(),cola=['/crm'],mal=[];
 while(cola.length&&vistas.size<tope){
  const url=cola.shift(),clave=url.replace(/\d+/g,'N').replace(/([?&]\w+)=.*/,'$1');if(vistas.has(clave))continue;vistas.add(clave);
  const r=await a.p.goto(a.crm.origen+url).catch(()=>null);if(!r||!/html/.test(r.headers()['content-type']||''))continue;
  if(r.status()>=400){mal.push(url+' da '+r.status());continue}
  const texto=await a.texto(),campos=await a.p.locator('main [placeholder],main [title],main [aria-label]').evaluateAll(l=>l.map(e=>[e.placeholder,e.title,e.getAttribute('aria-label')].join(' ')).join(' '));
  const m=JERGA.exec(texto+' '+campos);if(m&&!AJENAS.test(url))mal.push(`${url}: «${(texto+' '+campos).slice(Math.max(0,m.index-40),m.index+40).replace(/\s+/g,' ')}»`);
  for(const h of await a.p.locator('a[href^="/crm"]:visible').evaluateAll(l=>l.filter(e=>e.checkVisibility()).map(e=>e.getAttribute('href'))))if(!/\/(pdf|borrador|exportar|descargar|adjunto)|\.\w+$|salir|#/.test(h))cola.push(h);
 }
 return [vistas,mal];
};
var PRUEBAS={
 async 'Sencillo, en su ordenador'(nav){
  const crm=await new Crm('local',PORT).abre();
  try{
   const a=await new Persona(nav,crm,'sencillo').llega();
   ok('Sin el enlace no hay formulario',await a.ve('')===403&&!(await a.p.locator('form').count())&&(await a.texto()).includes('pulsepyme enlace'));await a.mira('sin-enlace');
   a.vistas=0;
   await a.ve(crm.url);await a.mira('1-empezar');
   await a.pulsa('.levels a:has-text("Sencillo")');await a.mira('2-cuenta');
   await cuenta(a,{empresa:'Taller Demo',actividad:'Reformas de cocinas y baños'});
   await a.boton('Crear mi cuenta');ok('Tras la cuenta, los datos',a.ruta()==='/estreno/datos',a.ruta());await a.mira('3-datos');
   await a.boton('Con datos de ejemplo');ok('Y ya está dentro',a.ruta()==='/',a.ruta());
   ok('En cuatro pantallas como mucho',a.vistas<=4,String(a.vistas));await a.mira('4-inicio');
   const menu=await a.p.locator('.side nav > a:visible').evaluateAll(l=>l.map(e=>e.innerText.replace(/\d+/g,'').trim()));
   ok('El menú es corto',menu.join()==='Inicio,Contactos,Agenda,Presupuestos,Bandeja,Asistente,Nivel sencillo',menu.join());
   ok('Lo demás está detrás de «Más»',await a.p.locator('.side nav details.rest a[href="/crm/proyectos"]').count()===1);
   await a.p.locator('.side nav details.rest summary').click();await a.mira('menu-abierto');
   ok('Inicio dice lo que falta',(await a.texto()).includes('0 de 5 hechos'));
   // Cada pantalla principal explica para qué es, y se cierra para siempre.
   await a.ve('/contactos');ok('Hay explicación',await a.p.locator('.helpcard').count()===1);await a.mira('contactos');
   await a.pulsa('.helpcard .foot button');ok('Cerrada, no vuelve',a.ruta()==='/contactos'&&!(await a.p.locator('.helpcard').count()));
   await a.ve('/agenda');ok('Las demás siguen',await a.p.locator('.helpcard').count()===1);await a.mira('agenda');
   for(const [u,n] of [['/documentos','presupuestos'],['/chat','asistente'],['/buzon','bandeja'],['/ajustes','ajustes'],['/ayuda','ayuda'],['/ayuda?q=cobrar','ayuda-busca'],['/ayuda/pasar-de-la-prueba-a-internet','ayuda-apartado'],['/datos','datos'],['/datos/ejemplo','ejemplo-borrar'],['?new=1','contacto-nuevo'],['/catalogo','catalogo'],['/ajustes/empresa','empresa'],['/nivel','nivel'],['/cuenta','cuenta'],['/ajustes/equipo/usuarios/nuevo','persona-nueva'],['/estreno','primeros-pasos']]){ok(u+' se abre',await a.ve(u)===200);await a.mira(n)}
   // Nada de jerga en lo que se encuentra sin abrir «Más».
   const [vistas,jerga]=await recorre(a);ok(`Sin jerga en ${vistas.size} pantallas`,!jerga.length,'\n   '+jerga.join('\n   '));
   // Un contacto a mano, con su actividad: lo que casi nunca hace falta está plegado y no se pierde.
   await a.ve('?new=1');await a.p.fill('main [name=name]','Lucía Vega');await a.boton('Guardar');
   const ficha=a.ruta();ok('Contacto creado',/^\/f\/\d+$/.test(ficha),ficha);await a.mira('ficha');
   ok('Los campos de sobra están plegados',await a.p.locator('main form details.more:not([open]) [name=lugar]').count()>0);
   const tarea=a.p.locator('main form:has(input[value=tarea])').first();
   await tarea.locator('[name=text]').fill('Medir la cocina');await tarea.locator('[name=date]').fill('2030-05-02');await tarea.locator('details.more summary').click();await tarea.locator('[name=lugar]').fill('Calle Mayor 1');
   await Promise.all([a.p.waitForNavigation(),tarea.locator('button').click()]);
   ok('Y al rellenarlos quedan a la vista',await a.p.locator('main details.more[open] [name=lugar][value="Calle Mayor 1"]').count()===1);
   await a.ve('');ok('Solo se marca lo hecho',(await a.texto()).includes('1 de 5 hechos'));ok('Y queda plegado, para que se vea lo que falta',await a.p.locator('.starters details:not([open]) li.done').count()===1&&await a.p.locator('.starters>ul>li').count()===4);
   // Lo inventado se va de una vez; lo suyo se queda.
   await a.ve('/datos/ejemplo');await a.boton('Borrar los datos de ejemplo');
   await a.ve('/contactos');const lista=await a.texto();ok('Queda lo suyo y nada inventado',lista.includes('Lucía Vega')&&!lista.includes('Marta Vidal')&&!lista.includes('datos de ejemplo'));await a.mira('contactos-propios');
   // Un nivel más alto lo enseña todo, y cambiar es un clic.
   await a.pulsa('.levellink:visible');await a.boton('Experto');ok('Vuelve a donde estaba',a.ruta()==='/contactos',a.ruta());
   ok('En experto no hay ayuda ni «Más»',!(await a.p.locator('.helpcard,.howto,.side details.rest').count()));
   await a.ve(ficha);ok('Ni nada plegado',!(await a.p.locator('details.more').count())&&await a.p.locator('main [name=lugar]').count()>0);
   await a.ve('/nivel');await a.boton('Sencillo');
   // La protección que se dejó para luego.
   // Quien acaba de entrar ya ha dicho quién es; pasados unos minutos se pide otra vez la contraseña, que es lo que
   // prueba tests/permisos/bloque_entrada.py.
   await a.ve('');await a.pulsa('.starters a[href="/crm/cuenta/movil"]');
   const clave=await vincula(a,'movil-vincular');await a.mira('movil-codigos');
   await a.pulsa('.codes ~ a.btn');await a.ve('');ok('Y se marca hecha',(await a.texto()).includes('2 de 5 hechos')&&!(await a.p.locator('.starters a[href="/crm/cuenta/movil"]').count()));
   await a.pulsa('.starters button:has-text("Ocultar")');ok('La lista se puede ocultar',!(await a.p.locator('.starters').count()));
   // Desde ahora también aquí se entra con el código.
   await a.ctx.clearCookies();await a.ve('');await a.p.fill('[name=correo]',CORREO);await a.p.fill('[name=clave]',CLAVE);await a.boton('Continuar');
   ok('Con el móvil vinculado se pide su código',(await a.texto()).includes('Código de verificación'));
   await otro();await a.p.fill('main form >> nth=0 >> input:not([type=hidden])',otp(clave));await a.boton('Entrar');ok('Y entra',a.ruta()==='/',a.ruta());
  }finally{await crm.fin()}
 },
 async 'Sencillo, en internet'(nav){
  const crm=await new Crm('internet',PORT+1).abre();
  try{
   const a=await new Persona(nav,crm,'sencillo-internet').llega();
   await a.ve(crm.url);ok('No dice que sea de prueba',!(await a.texto()).includes('de prueba'));
   await a.pulsa('.levels a:has-text("Sencillo")');await a.mira('2-cuenta');
   await cuenta(a,{empresa:'Taller Demo'});await a.boton('Crear mi cuenta');
   ok('El móvil es obligatorio',!(await a.p.locator('button:has-text("para luego")').count())&&!(await a.ctx.cookies()).some(c=>/^__Secure-PulsePyme$/.test(c.name)));
   const n=a.vistas;await a.ve('');ok('Sin él no se entra',await a.p.locator('nav').count()===0);a.vistas=n;
   await a.ve(crm.url);await a.pulsa('.levels a:has-text("Sencillo")');ok('Lo escrito sigue ahí',await a.p.inputValue('[name=empresa]')==='Taller Demo'&&await a.p.inputValue('[name=correo]')===CORREO);
   await cuenta(a);await a.boton('Crear mi cuenta');a.vistas=3;await vincula(a,'3-movil');await a.mira('4-codigos');
   await a.pulsa('.codes ~ a.btn');ok('Y ya está dentro',a.ruta()==='/',a.ruta());ok('En cuatro pantallas',a.vistas<=5,String(a.vistas));await a.mira('5-inicio');
   const c=(await a.ctx.cookies()).filter(c=>c.name.includes('PulsePyme'));ok('Las cookies son seguras',c.length>0&&c.every(c=>c.name.startsWith('__Secure-')&&c.secure&&c.httpOnly),JSON.stringify(c.map(c=>c.name)));
   ok('El enlace ya no vale',(await a.ve(crm.url),!(await a.p.locator('.levels').count())));
  }finally{await crm.fin()}
 },
 async 'Intermedio, con idas y venidas'(nav){
  const crm=await new Crm('local',PORT+2).abre();
  try{
   const a=await new Persona(nav,crm,'intermedio').llega();
   await a.ve(crm.url);await a.pulsa('.levels a:has-text("Intermedio")');await a.mira('2-cuenta');
   // Lo mal escrito se dice en su sitio y no obliga a empezar de cero.
   await cuenta(a,{clave2:'otra cosa distinta'});await a.boton('Crear mi cuenta');
   ok('Dice que no coinciden',/no coinciden|no son iguales/i.test(await a.texto()),(await a.texto()).slice(0,300));ok('Sin perder lo escrito',await a.p.inputValue('[name=correo]')===CORREO);await a.mira('2-cuenta-mal');
   await a.boton('Atrás');ok('Se vuelve a elegir nivel',await a.p.locator('.levels a').count()===3);
   await a.pulsa('.levels a:has-text("Intermedio")');ok('Con lo escrito',await a.p.inputValue('[name=nombre]')==='Ana');
   await cuenta(a);await a.boton('Crear mi cuenta');await a.mira('3-movil');await a.boton('Dejarlo para luego');
   ok('Sigue por la empresa',a.ruta()==='/estreno/empresa',a.ruta());await a.mira('4-empresa');
   // Otro día: lo escrito se guarda aunque todavía falte lo obligatorio.
   await a.p.fill('[name=tax]','B00000000');await a.boton('Seguir otro día');ok('Se puede dejar',(await a.texto()).includes('Lo tienes guardado'));await a.mira('4-otro-dia');
   await crm.cierra();await crm.abre();await a.ctx.clearCookies();await entra(a);
   ok('Al volver sigue por donde iba',a.ruta()==='/estreno/empresa'&&await a.p.inputValue('[name=tax]')==='B00000000',a.ruta());
   await a.p.fill('[name=name]','Taller Demo');await a.boton('Continuar');ok('Los datos',a.ruta()==='/estreno/datos',a.ruta());
   await a.boton('Atrás');ok('Y se puede volver',a.ruta()==='/estreno/empresa'&&await a.p.inputValue('[name=name]')==='Taller Demo');await a.boton('Continuar');
   // Ir a hacer algo de verdad y volver a los pasos.
   await a.boton('desde un Excel');ok('Lleva a importar',a.ruta().startsWith('/datos/importar'),a.ruta());await a.mira('5-importar');
   await a.pulsa('.resume a');ok('Y desde allí se vuelve',a.ruta()==='/estreno/datos',a.ruta());await a.boton('En blanco');
   ok('El correo',a.ruta()==='/estreno/correo');await a.mira('6-correo');await a.boton('Gmail');ok('Lleva a conectarlo',a.ruta().startsWith('/ajustes/correo/conectar'),a.ruta());await a.mira('6-correo-conectar');
   await a.pulsa('.resume a');await a.boton('Saltar este paso');ok('El asistente',a.ruta()==='/estreno/asistente');await a.mira('7-asistente');
   await a.boton('Atrás');await a.boton('Seguir otro día');ok('Dentro, con lo que falta',(await a.texto()).includes('Seguir con los pasos'));await a.mira('7-otro-dia');
   await a.pulsa('.starters a:has-text("Seguir con los pasos")');ok('Por donde iba',a.ruta()==='/estreno/asistente',a.ruta());ok('En su ordenador es lo último: todavía no hay a quién invitar',(await a.texto()).includes('Es el último'));await a.boton('Terminar sin hacerlo');ok('Dentro',a.ruta()==='/',a.ruta());await a.mira('9-inicio');
   const menu=await a.p.locator('.side nav > a:visible').allInnerTexts();ok('El menú trae lo suyo',['Proyectos','Contratos','Catálogo'].every(m=>menu.some(t=>t.includes(m))),menu.join());
   await a.ve('/contactos');ok('La ayuda es un enlace',await a.p.locator('.howto a').count()===1&&!(await a.p.locator('.helpcard').count()));await a.mira('contactos');
   await a.pulsa('.howto a');ok('Que lleva al manual',a.ruta().startsWith('/ayuda/'),a.ruta());await a.mira('ayuda');
   await a.ve('/ajustes');await a.mira('ajustes');await a.ve('/chat');await a.mira('asistente');
  }finally{await crm.fin()}
 },
 async 'Experto, en internet'(nav){
  const crm=await new Crm('internet',PORT+3).abre();
  try{
   const a=await new Persona(nav,crm,'experto').llega();
   await a.ve(crm.url);await a.pulsa('.levels a:has-text("Experto")');await cuenta(a);await a.boton('Crear mi cuenta');await vincula(a,'3-movil');await a.pulsa('.codes ~ a.btn');
   ok('Sigue por la empresa',a.ruta()==='/estreno/empresa',a.ruta());await a.mira('4-empresa');
   await a.p.fill('[name=name]','Taller Demo');await a.p.selectOption('[name=zone]','Atlantic/Canary');await a.p.fill('[name=budget]','mucho');await a.boton('Continuar');
   ok('Un límite que no se entiende se dice',(await a.texto()).includes('No se ha guardado')&&await a.p.inputValue('[name=zone]')==='Atlantic/Canary');await a.mira('4-empresa-mal');
   await a.p.fill('[name=limit]','200');await a.p.fill('[name=budget]','15');await a.p.fill('[name=rate]','0,02');await a.boton('Continuar');
   ok('Los datos',a.ruta()==='/estreno/datos',a.ruta());await a.boton('En blanco');await a.boton('Saltar este paso');await a.boton('Saltar este paso');
   ok('El equipo es el último',a.ruta()==='/estreno/equipo'&&(await a.texto()).includes('Es el último'));await a.mira('8-equipo');
   await a.boton('Añadir a alguien');ok('Lleva al alta',a.ruta()==='/ajustes/equipo/usuarios/nuevo');ok('Con sus cinco pasos',await a.p.locator('.wzp li').count()===5);await a.pulsa('.resume a');
   await a.boton('Terminar sin hacerlo');ok('Dentro',a.ruta()==='/',a.ruta());await a.mira('9-inicio');
   ok('Ni ayudas ni menú corto',!(await a.p.locator('.helpcard,.howto,.side details.rest').count()));
   await a.ve('/contactos');await a.mira('contactos');ok('Tampoco en las demás',!(await a.p.locator('.helpcard,.howto').count()));
   await a.ve('/ajustes/empresa');ok('La zona elegida queda',await a.p.inputValue('[name=zone]')==='Atlantic/Canary');await a.mira('empresa');
   await a.ve('/ajustes');await a.mira('ajustes');
  }finally{await crm.fin()}
 },
 async 'De la prueba a internet'(nav){
  const crm=await new Crm('local',PORT+4).abre();
  try{
   const a=await new Persona(nav,crm,'mudanza').llega();
   await a.ve(crm.url);await a.pulsa('.levels a:has-text("Sencillo")');await cuenta(a,{empresa:'Taller Demo'});await a.boton('Crear mi cuenta');await a.boton('En blanco');ok('Dentro, sin el móvil',a.ruta()==='/');
   const antes=await a.ctx.cookies();await crm.cierra();crm.puerta.closeAllConnections();await new Promise(r=>crm.puerta.close(r));crm.puerta=null;
   crm.modo='internet';crm.origen=`https://127.0.0.1:${crm.puerto}`;crm.setup='';await crm.abre();
   const b=await new Persona(nav,crm,'mudanza').llega();
   // La sesión de la prueba no vale en internet, se llame como se llame la cookie.
   const s=antes.find(c=>/^PulsePyme-\d+$/.test(c.name));ok('En la prueba la cookie dice su puerto',!!s,antes.map(c=>c.name).join());
   for(const name of [s.name,'PulsePyme','__Secure-PulsePyme'])await b.ctx.addCookies([{name,value:s.value,url:crm.origen+'/crm',secure:true}]);
   await b.ve('');ok('La sesión de la prueba no entra',await b.p.locator('nav').count()===0&&(await b.texto()).includes('Entra en el CRM'),(await b.texto()).slice(0,200));
   await b.ctx.clearCookies();await b.ve('');await b.p.fill('[name=correo]',CORREO);await b.p.fill('[name=clave]',CLAVE);await b.boton('Continuar');
   // Quien supiera la contraseña vincularía su propio móvil: hace falta un enlace del servidor.
   ok('Con la contraseña sola no se entra ni se vincula un móvil',!(await b.p.locator('#seed').count())&&(await b.texto()).includes('pulsepyme enlace')&&await b.p.locator('nav').count()===0);await b.mira('sin-movil');
   await b.ve('/contactos');ok('Ni por otra dirección',await b.p.locator('nav').count()===0);
   await crm.cierra();crm.enlace();await crm.abre();
   await b.ve(crm.url);await b.p.fill('[name=clave]',CLAVE);await b.p.fill('[name=clave2]',CLAVE);await b.mira('enlace');await b.boton('Continuar');await vincula(b,'vincular');await b.pulsa('.codes ~ a.btn');ok('Con el móvil, sí',await b.p.locator('.side nav').count()===1,b.ruta());
   ok('Y ya no dice que sea de prueba',!(await b.texto()).includes('CRM de prueba'));
  }finally{await crm.fin()}
 },
};
