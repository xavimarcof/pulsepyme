// Revisión visual del CRM con datos ficticios en una instancia aislada.
// No toca la base real ni envía correos: arranca el binario en un directorio temporal.
//
//   BIN=target/release/pulsepyme OUT=/ruta/capturas node tests/visual.cjs
//
// Variables opcionales
//   WIDTHS=320,375,…   anchos en los que se comprueba el diseño (por defecto, los once de abajo)
//   SHOTS=390,1440     anchos en los que además se guarda captura
//   THEMES=claro,oscuro
//   ONLY=expresión     limita las pantallas por nombre
//   HOLD=/ruta         deja la instancia en marcha y escribe sesion.json hasta que exista /ruta/stop
//   KEEP=/ruta         conserva el directorio de datos (para montar una vista previa)
const {chromium}=require('playwright-core'),fs=require('fs'),http=require('http'),https=require('https'),net=require('net'),cp=require('child_process'),crypto=require('crypto'),path=require('path');
const BIN=path.resolve(process.env.BIN||'target/release/pulsepyme');
const OUT=process.env.OUT||'';
const WIDTHS=(process.env.WIDTHS||'320,375,390,430,768,900,1024,1100,1366,1440,1920').split(',').map(Number);
const SHOTS=(process.env.SHOTS||'').split(',').filter(Boolean).map(Number);
const THEMES=(process.env.THEMES||'claro').split(',');
const ONLY=process.env.ONLY?new RegExp(process.env.ONLY):null;
const PORT=Number(process.env.PORT||18760);
const OWNER=process.env.OWNER_LOGIN||'direccion@example.com',REP='lucia@example.com',NUEVO='nuevo@example.com';
const ORIGIN='https://127.0.0.1:'+PORT;
const dir=process.env.KEEP||fs.mkdtempSync('/tmp/pul-visual-');
const MAIL={CRM_GOOGLE_DIR:dir+'/google',CRM_BUZONES_DIR:dir+'/imap'};
fs.mkdirSync(dir,{recursive:true});
if(OUT)fs.mkdirSync(OUT,{recursive:true});
const day=n=>{const d=new Date(Date.now()+n*864e5);return new Intl.DateTimeFormat('sv-SE',{timeZone:'Europe/Madrid'}).format(d)};
const utcDay=()=>new Date().toISOString().slice(0,10);
const sessions={};
function call(user,method,url,form,extra={}){
 return new Promise((ok,bad)=>{
  const body=form==null?null:typeof form==='string'?form:new URLSearchParams(form).toString();
  const req=http.request({socketPath:dir+'/web.sock',path:url,method,headers:{'tailscale-user-login':user,origin:ORIGIN,cookie:sessions[user]||'',...(body?{'content-type':'application/x-www-form-urlencoded','content-length':Buffer.byteLength(body)}:{}),...extra}},res=>{
   let data='';res.on('data',c=>data+=c);res.on('end',()=>ok({status:res.statusCode,headers:res.headers,body:data}));
  });
  req.on('error',bad);if(body)req.write(body);req.end();
 });
}
const get=(user,url)=>call(user,'GET','/crm'+url);
let seedErrors=0;
async function post(user,url,form,expect=303){
 const r=await call(user,'POST','/crm'+url,form);
 if(r.status!==expect){seedErrors++;console.log('SIEMBRA',url,JSON.stringify(form).slice(0,110),'→',r.status)}
 return r;
}
function otp(secret){
 const alphabet='ABCDEFGHIJKLMNOPQRSTUVWXYZ234567';let bits='';
 for(const ch of secret.replace(/=+$/,''))bits+=alphabet.indexOf(ch).toString(2).padStart(5,'0');
 const key=Buffer.from(bits.match(/.{8}/g).map(b=>parseInt(b,2)));
 const counter=Buffer.alloc(8);counter.writeBigUInt64BE(BigInt(Math.floor(Date.now()/30000)));
 const mac=crypto.createHmac('sha1',key).update(counter).digest(),i=mac[19]&15;
 return String((mac.readUInt32BE(i)&0x7fffffff)%1000000).padStart(6,'0');
}
const LLAVE=crypto.randomBytes(32).toString('hex'),SETUP=crypto.createHash('sha256').update(LLAVE).digest('hex')+':'+(Math.floor(Date.now()/1000)+86400);
const CLAVE='tres tristes tigres 26',seeds={};
async function enroll(user){
 // La primera persona estrena la instalación con el enlace; las demás eligen su contraseña al entrar.
 const nueva=!Object.keys(sessions).length,ruta=nueva?'/crm/unirse/'+LLAVE:'/crm/acceso';
 const start=await call(user,'POST',ruta,{...(nueva?{nivel:'experto',nombre:'Dirección',correo:user,ir:'seguir'}:{action:'crear'}),clave:CLAVE,clave2:CLAVE});
 const seed=seeds[user]=/id=seed>([A-Z2-7]+)</.exec(start.body)[1],ticket=/name=ticket value="([^"]+)"/.exec(start.body)[1];
 const done=await call(user,'POST',ruta,{ticket,code:otp(seed)});
 sessions[user]=/^([^;]+)/.exec(done.headers['set-cookie'].find(c=>c.startsWith('__Secure-PulsePyme=')))[1];
}
// Lo que llega al correo, y lo que la IA dice de ello.
function mail(correos){
 cp.execFileSync('python3',['-B',path.join(__dirname,'correo/revision.py')],{input:JSON.stringify({dir,exe:BIN,origen:ORIGIN,quien:OWNER,cookie:sessions[OWNER],entorno:MAIL,correos}),stdio:['pipe','ignore','inherit']});
}
async function seed(){
 const o=OWNER;
 await post(o,'/ajustes/empresa',{name:'PulsePyme',legal:'Estudio Demo S.L.',tax:'12345678Z',address:'Calle de la Prueba 1, 28001 Madrid',site:'',sender:''});
 // Dos personas con el perfil Comercial: una entra ya y la otra está a la espera de activar su acceso.
 for(const [login,nombre] of [[REP,'Lucía'],[NUEVO,'Nuevo']])
  await post(o,'/ajustes/equipo/usuarios',{op:'crear',login,nombre,rol:'comercial',modo:'activar'});
 await enroll(REP);
 for(const [text,price] of [['Página web corporativa','1200'],['Tienda online','2400'],['Mantenimiento mensual','60'],['Automatización con IA','900']])
  await post(o,'/guardar',{op:'producto',text,price,rate:21});
 const people=[
  ['Marta Ferrer','Clínica Dental Sonrisa','marta@clinicasonrisa.example','600 111 222','Cliente'],
  ['Jordi Puig','Talleres Puig e Hijos','jordi@tallerespuig.example','600 222 333','Cliente'],
  ['Lucía Navarro','Navarro Abogados','lucia@navarroabogados.example','600 333 444','Oportunidad'],
  ['Andrés Molina','Restaurante La Brasa','andres@labrasa.example','600 444 555','Oportunidad'],
  ['Carmen Ortiz','Floristería Ortiz','carmen@floristeriaortiz.example','600 555 666','Lead'],
  ['Pablo Serrano','Gimnasio Impulso','pablo@gimnasioimpulso.example','','Lead'],
  ['Elena Vidal','Academia Vidal','elena@academiavidal.example','600 777 888','Lead'],
  ['Sergio Campos','Reformas Campos','sergio@reformascampos.example','','Archivado'],
  ['EmpresaDeEjemploConNombreMuyLargoSinEspacios','','ejemplo-de-contacto-muy-largo@example.com','','Lead'],
 ];
 for(const [i,[name,company,email,phone,stage]] of people.entries()){
  await post(o,'/guardar',{op:'alta',name,company,email,phone});
  if(stage!=='Lead')await post(o,'/guardar',{op:'fase',id:i+1,stage});
 }
 const quote=async(id,index,lines,states)=>{
  const [first,...rest]=lines;
  await post(o,'/guardar',{op:'presupuesto',id,index:0,text:first[0],qty:first[1],price:first[2],rate:21});
  for(const l of rest)await post(o,'/guardar',{op:'linea',id,index,text:l[0],qty:l[1],price:l[2],rate:21});
  for(const status of states)await post(o,'/guardar',{op:'estado',id,index,status});
 };
 await quote(1,0,[['Página web corporativa',1,'1200'],['Mantenimiento mensual',12,'60']],['Enviado','Aceptado']);
 await quote(1,1,[['Automatización de recordatorios de cita',1,'900']],['Enviado']);
 await quote(2,0,[['Tienda online de recambios',1,'2400']],['Enviado','Aceptado']);
 await quote(3,0,[['Página web corporativa',1,'1200'],['Redacción de contenidos',6,'85']],['Enviado']);
 await quote(4,0,[['Carta digital y reservas',1,'750']],[]);
 await quote(4,1,[['Tienda online',1,'2400']],['Enviado','Rechazado']);
 await quote(2,1,[['Mantenimiento mensual',12,'60']],['Enviado','Aceptado']);
 for(const [id,text,date] of [[1,'Enviar propuesta de mantenimiento ampliado',day(-3)],[3,'Llamar para resolver dudas del presupuesto',day(0)],[4,'Reunión para revisar la carta digital',day(0)],[5,'Primera llamada de presentación',day(2)],[2,'Recoger fotografías del taller',day(5)],[7,'Enviar ejemplos de academias',day(9)]])
  await post(o,'/guardar',{op:'tarea',id,text,date});
 await post(o,'/guardar',{op:'nota',id:1,text:'Prefiere reuniones por la tarde. Decide junto a su socia.'});
 await post(o,'/guardar',{op:'nota',id:3,text:'Comparan con otra agencia. Valoran el plazo de entrega.'});
 await post(o,'/guardar',{op:'asignar',id:5,name:REP});
 await post(o,'/guardar',{op:'asignar',id:6,name:REP});
 await post(REP,'/guardar',{op:'tarea',id:6,text:'Enviar tarifas del plan básico',date:day(1)});
 // Contratos
 await post(o,'/guardar',{op:'contrato',id:1,index:0,text:'PRIMERA. Objeto: diseño y desarrollo de la página web corporativa.\nSEGUNDA. Plazo de entrega: seis semanas desde la aceptación.\nTERCERA. Forma de pago: 50 % al inicio y 50 % a la entrega.'});
 const sheet=(await get(o,'/p/1/0')).body;
 const revision=/name=status value='([^']+)'><label class=wide>Nombre completo/.exec(sheet);
 if(revision)await post(o,'/guardar',{op:'firmar',id:1,index:0,status:revision[1],name:'Marta Ferrer',stage:'acepto'});
 else {seedErrors++;console.log('SIEMBRA sin formulario de firma')}
 await post(o,'/guardar',{op:'contrato',id:2,index:0,text:'PRIMERA. Objeto: tienda online de recambios.\nSEGUNDA. Plazo: ocho semanas.'});
 // Objetivo, facturas y cobros
 const today=utcDay();
 await post(o,'/mando',{op:'goal',key:today.slice(0,7),value:'6000'});
 await post(o,'/mando',{op:'invoice',key:'P-0001-001',value:'F-2026-014',date:today});
 await post(o,'/mando',{op:'payment',key:'P-0001-001',value:'F-2026-014',payment:'Pendiente',due:day(15)});
 await post(o,'/cobros',{key:'P-0001-001',reference:'F-2026-014',rev:0,amount:'1161,60',note:'Transferencia · primer 50 %',op:'pay'});
 const fiscal=(await get(o,'/facturas/P-0002-001')).body,rev=/name=rev value='([^']*)'/.exec(fiscal);
 if(rev){
  await post(o,'/facturas/P-0002-001',{rev:rev[1],op:'draft',name:'Talleres Puig e Hijos S.L.',tax:'12345678Z',address:'Polígono Industrial Norte 4, 08201 Sabadell',operation:today,withheld:'0'});
  const next=(await get(o,'/facturas/P-0002-001')).body,rev2=/name=rev value='([^']*)'/.exec(next);
  await post(o,'/facturas/P-0002-001',{rev:rev2[1],op:'register',reference:'F-2026-015',date:today,due:day(30),amount:'2904',confirm:'yes'});
 }else{seedErrors++;console.log('SIEMBRA sin ficha fiscal')}
 // Proyectos
 const prev=async key=>Number(/name=rev value=(\d+)/.exec((await get(o,'/proyectos?open='+key)).body)?.[1]??0);
 const p1='P-0001-001';
 for(const task of ['Arquitectura y contenidos','Diseño de la página de inicio','Maquetación y pruebas'])
  await post(o,'/proyectos',{key:p1,rev:await prev(p1),task});
 await post(o,'/proyectos',{key:p1,rev:await prev(p1),toggle:0});
 await post(o,'/proyectos',{op:'move',key:p1,rev:await prev(p1),phase:1});
 await post(o,'/proyectos',{op:'time',key:p1,rev:await prev(p1),minutes:90,text:'Reunión de arranque'});
 await post(o,'/proyectos',{op:'comment',key:p1,rev:await prev(p1),text:'La clienta envía los textos el lunes.'});
 for(const [title,tag,priority,phase,start,due,brief] of [
  ['Campaña de captación de enero','Marketing',3,0,day(-10),day(-2),'Landing, anuncios y secuencia de correos.'],
  ['Plantilla de propuestas','Interno',1,1,day(-4),day(12),'Unificar el formato de las propuestas comerciales.'],
  ['Migración del alojamiento','Sistemas',2,2,day(-20),day(3),''],
  ['Auditoría de accesibilidad','Diseño web',0,0,'','',''],
 ]){
  const made=await post(o,'/proyectos',{op:'create',key:'',rev:0,back:'card',title,tag,priority,phase,start,due,brief,client:0,assigned:''});
  const key=/K-[0-9a-f]{16}/.exec(made.headers.location||'');
  if(key&&phase)for(const task of ['Preparar plan','Ejecutar','Revisar con el cliente'])
   await post(o,'/proyectos',{key:key[0],rev:await prev(key[0]),task});
  if(key&&phase===2)await post(o,'/proyectos',{key:key[0],rev:await prev(key[0]),toggle:0});
 }
 // Correo recibido y clasificación
 mail([
  {de:'ana@delta.example',asunto:'Consulta web',texto:'Soy Ana de Delta. Necesito presupuesto para una web con reservas.',categoria:'lead',resumen:'Solicitud de presupuesto para una página web con reservas.',
   propuesta:{nombre:'Ana Beltrán',empresa:'Delta Formación',prioridad:'alta',faltan:'Número de páginas y fecha de lanzamiento.',seguimiento:'Confirmar alcance de la web',asunto:'Tu proyecto web',respuesta:'Hola Ana, gracias por escribirnos. ¿Qué secciones necesitas para tu web y para cuándo te gustaría publicarla?'}},
  {de:'proveedor@hosting.example',asunto:'Renovación de dominio',texto:'Tu dominio se renovará el próximo mes.',categoria:'administracion',resumen:'Aviso de renovación del dominio.',intencion:'otro'},
 ]);
 // Agente programado y conexión MCP
 await post(o,'/agentes',{op:'save',id:0,name:'Seguimiento comercial',kind:'compatible',url:'https://ia.example.org/v1/chat/completions',secret:'clave-ficticia-'+crypto.randomBytes(6).toString('hex'),model:'demo',job:'informe',instructions:'Resume cada mañana los seguimientos pendientes y los presupuestos sin respuesta.',metrics:'on',contacts:'on',tasks:'on',mode:'weekdays',hour:'08:30'});
 await post(o,'/agentes',{op:'save',id:0,name:'Informe de cobros',kind:'compatible',url:'https://ia.example.org/v1/chat/completions',secret:'clave-ficticia-'+crypto.randomBytes(6).toString('hex'),model:'demo',job:'informe',instructions:'Lista las facturas con saldo pendiente y su vencimiento.',metrics:'on',mode:'manual'});
 // Conversación de ejemplo con un asistente simulado
 const agent=net.createServer({allowHalfOpen:true},s=>{let d='';s.on('data',b=>d+=b);s.on('end',()=>s.end(JSON.stringify(d.startsWith('{')?{models:['gpt-6-luna']}:{text:JSON.stringify(d.includes('Propón')?{tipo:'propuesta',respuesta:'He preparado la tarea para que la confirmes.',accion:'tarea',id:3,texto:'Llamar a Lucía para cerrar el presupuesto',fecha:day(1)}:{tipo:'consulta',accion:'ninguna',respuesta:'Hoy conviene empezar por Lucía Navarro: su presupuesto de 1.816,50 € sigue sin respuesta y tienes una llamada programada. Después revisa la reunión con Andrés Molina.'})})))});
 await new Promise(ok=>agent.listen(dir+'/provider.sock',ok));
 await post(o,'/ajustes/ia',{op:'clave',p:'openai',clave:'clave-ficticia-'+crypto.randomBytes(6).toString('hex')});
 await post(o,'/ajustes/control',{limit:100,budget:'10',rate:'0,01'});
 await post(o,'/chat',{id:0,q:'¿Qué debería priorizar hoy?'});
 await post(o,'/chat',{id:0,q:'Propón una tarea para llamar a Lucía mañana'});
 agent.close();
}
const SCREENS=[
 ['inicio',''],['nuevo','?new=1'],['contactos','/contactos'],['leads','?stage=Lead'],['busqueda','?q=marta'],['agenda','/agenda'],
 ['ficha-cliente','/f/1'],['ficha-oportunidad','/f/3'],['ficha-propuesta','/f/10'],
 ['presupuesto-aceptado','/p/1/0'],['presupuesto-borrador','/p/4/0'],
 ['tablero','/tablero'],['informe','/informe'],
 ['proyectos','/proyectos'],['proyecto-nuevo','/proyectos?open=new'],['proyecto-detalle','/proyectos?open=P-0001-001'],
 ['proyectos-calendario','/proyectos?view=calendar'],['proyectos-gantt','/proyectos?view=gantt'],
 ['documentos','/documentos'],['contratos','/contratos'],['cobros','/cobros'],
 ['factura-registrada','/facturas/P-0002-001'],['factura-preparar','/facturas/P-0002-002'],
 ['chat','/chat'],['chat-ficha','/chat?id=1'],['bandeja','/buzon'],['revisar','/revisar'],
 ['equipo-ia','/equipo-ia'],['agentes','/agentes'],['catalogo','/catalogo'],
 ['ajustes','/ajustes'],['ajustes-equipo','/ajustes/equipo'],['ajustes-objetivo','/ajustes/objetivo'],
 ['ajustes-servicios','/ajustes/automatizaciones'],['ajustes-correo','/ajustes/correo'],['ajustes-mcp','/ajustes/mcp'],
 ['ajustes-whatsapp','/ajustes/whatsapp'],['ajustes-avisar','/ajustes/avisar'],['ajustes-formulario','/ajustes/formulario'],['agenda-calendario','/agenda/calendario'],['ajustes-empresa','/ajustes/empresa'],['ajustes-limites','/ajustes/control'],
 ['ajustes-app','/ajustes/iphone'],['mi-cuenta','/cuenta'],['quien-entra','/ajustes/equipo/dominios'],
 ['busqueda-agenda','/agenda?q=llamar'],['busqueda-documentos','/documentos?q=ferrer%20sonrisa'],['busqueda-cobros','/cobros?q=puig'],['busqueda-sin-nada','/cobros?q=zzz'],['importaciones','/datos/historial'],['importaciones-busqueda','/datos/historial?q=zzz'],
 ...(process.env.EXTRA||'').split(',').filter(Boolean).map(p=>[p.replace(/[^a-z0-9]+/gi,'-').replace(/^-|-$/g,''),p]),
];
const REP_SCREENS=[['comercial-inicio',''],['comercial-ficha','/f/5'],['comercial-tarifas','/catalogo'],['comercial-proyectos','/proyectos'],['comercial-documentos','/documentos'],['comercial-chat','/chat'],['comercial-cuenta','/cuenta'],['comercial-app','/ajustes/iphone']];
const {AUDIT}=require('./auditoria.cjs');
// El correo tiene su propia revisión (tests/correo/visual.cjs)
const CORREO=/^(bandeja|ajustes-correo)$/;
(async()=>{
 fs.writeFileSync(dir+'/pulsepyme-totp',crypto.randomBytes(32));
 fs.writeFileSync(dir+'/pulsepyme-agents',crypto.randomBytes(32));
 const server=cp.spawn(BIN,['serve'],{cwd:dir,stdio:['ignore','ignore','inherit'],env:{...process.env,CRM_PUSH_PUBLIC:'test',CRM_SIGNING:'1',CRM_MCP_ORIGIN:'https://mcp.example.org',TZ:'Europe/Madrid',CREDENTIALS_DIRECTORY:dir,CRM_RUN:dir,CRM_ORIGIN:ORIGIN,CRM_SETUP:SETUP,...MAIL}});
 let browser,failures=0;const report=[];
 try{
  for(let i=0;i<50&&!fs.existsSync(dir+'/web.sock');i++)await new Promise(r=>setTimeout(r,100));
  await enroll(OWNER);
  await seed();
  console.log('Datos ficticios preparados · incidencias de siembra:',seedErrors);
  if(process.env.SEED_ONLY){return}
  cp.execFileSync('openssl',['req','-x509','-newkey','rsa:2048','-nodes','-keyout',dir+'/key','-out',dir+'/cert','-subj','/CN=localhost','-days','1'],{stdio:'ignore'});
  const tls={key:fs.readFileSync(dir+'/key'),cert:fs.readFileSync(dir+'/cert')};
  const proxy=(port,user)=>new Promise(ok=>{const s=https.createServer(tls,(req,res)=>{const a=http.request({socketPath:dir+'/web.sock',path:req.url,method:req.method,headers:{...req.headers,...(req.headers.origin?{origin:ORIGIN}:{}),'tailscale-user-login':user}},u=>{res.writeHead(u.statusCode,u.headers);u.pipe(res)});a.on('error',()=>res.destroy());req.pipe(a)});s.listen(port,'127.0.0.1',ok);s.unref()});
  await proxy(PORT,OWNER);await proxy(PORT+1,REP);await proxy(PORT+2,NUEVO);
  if(process.env.HOLD){
   // Mantiene la instancia en pie para herramientas externas (p. ej. Lighthouse) hasta que exista HOLD/stop.
   fs.mkdirSync(process.env.HOLD,{recursive:true});
   fs.writeFileSync(process.env.HOLD+'/sesion.json',JSON.stringify({origin:ORIGIN,cookie:sessions[OWNER]}));
   while(!fs.existsSync(process.env.HOLD+'/stop'))await new Promise(r=>setTimeout(r,500));
   return;
  }
  browser=await chromium.launch({executablePath:process.env.CHROMIUM||'/usr/bin/chromium',args:['--ignore-certificate-errors','--no-sandbox']});
  for(const theme of THEMES){
   const run=async(user,port,screens,cookie,menu)=>{
    const ctx=await browser.newContext({ignoreHTTPSErrors:true,locale:'es-ES',timezoneId:'Europe/Madrid',viewport:{width:1440,height:900},deviceScaleFactor:1,colorScheme:theme==='oscuro'?'dark':'light',reducedMotion:'reduce'});
    const base='https://127.0.0.1:'+port,jar=[];
    if(cookie){const [name,...v]=cookie.split('=');jar.push({name,value:v.join('='),url:base+'/crm',secure:true,httpOnly:true,sameSite:'Strict'})}
    if(theme!=='auto')jar.push({name:'pul_tema',value:theme,url:base+'/crm',secure:true});
    if(menu)jar.push({name:'pul_menu',value:menu,url:base+'/crm',secure:true});
    await ctx.addCookies(jar);
    const p=await ctx.newPage();p.setDefaultTimeout(8000);
    const problems=[];p.on('console',m=>{if(m.type()==='error')problems.push(m.text())});p.on('pageerror',e=>problems.push(String(e)));
    for(const [name,url] of screens){
     if(ONLY&&!ONLY.test(name))continue;
     problems.length=0;
     const res=await p.goto(base+(url.startsWith('/crm')||url.startsWith('/firma')?url:'/crm'+url),{waitUntil:'load'});
     const status=res?res.status():0;
     if(status>=400&&!name.startsWith('error')){failures++;report.push(`${name} [${theme}] HTTP ${status}`);continue}
     for(const width of WIDTHS){
      // 1366 × 768 es un portátil corriente: ahí el menú no cabe entero.
      await p.setViewportSize({width,height:width<700?844:width===1366?768:900});
      await p.evaluate(()=>document.fonts.ready.then(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))));
      const bad=await p.evaluate(AUDIT,!CORREO.test(name));
      if(bad.length){failures+=bad.length;report.push(`${name} [${theme} ${width}] `+bad.slice(0,6).join(' | ')+(bad.length>6?` (+${bad.length-6})`:''))}
      if(OUT&&SHOTS.includes(width))await p.screenshot({path:`${OUT}/${name}-${width}-${theme}.png`,fullPage:true});
     }
     if(problems.length){failures++;report.push(`${name} [${theme}] consola: `+problems.slice(0,2).join(' | '))}
    }
    await ctx.close();
   };
   await run(OWNER,PORT,SCREENS,sessions[OWNER]);
   await run(OWNER,PORT,[['menu-plegado-inicio',''],['menu-plegado-ajustes','/ajustes']],sessions[OWNER],'mini');
   await run(REP,PORT+1,REP_SCREENS,sessions[REP]);
   await run(NUEVO,PORT+2,[['acceso-alta','/acceso']],null);
  }
  // Cada paso de la entrada, como lo ve una persona: se cierra la sesión del comercial y vuelve a entrar.
  // La última pantalla de cada lista queda abierta para la siguiente.
  await call(REP,'POST','/crm/salir','');
  for(const theme of THEMES){
   const ctx=await browser.newContext({ignoreHTTPSErrors:true,locale:'es-ES',viewport:{width:1440,height:900},colorScheme:theme==='oscuro'?'dark':'light',reducedMotion:'reduce'});
   if(theme!=='auto')await ctx.addCookies([{name:'pul_tema',value:theme,url:'https://127.0.0.1:'+(PORT+1)+'/crm',secure:true}]);
   const p=await ctx.newPage();p.setDefaultTimeout(8000);
   const mira=async name=>{
    if(!ONLY||ONLY.test(name))for(const width of WIDTHS){
     await p.setViewportSize({width,height:width<700?844:900});
     const bad=await p.evaluate(AUDIT,true);
     if(bad.length){failures+=bad.length;report.push(`${name} [${theme} ${width}] `+bad.slice(0,6).join(' | '))}
     if(OUT&&SHOTS.includes(width))await p.screenshot({path:`${OUT}/${name}-${width}-${theme}.png`,fullPage:true});
    }
   };
   const envia=()=>Promise.all([p.waitForNavigation(),p.keyboard.press('Enter')]);
   const primera='https://127.0.0.1:'+(PORT+2)+'/crm/acceso';
   await p.goto('https://127.0.0.1:'+(PORT+1)+'/crm/acceso');await mira('acceso');
   await p.fill('[name=correo]',REP);await p.fill('[name=clave]','no es esta');await envia();await mira('acceso-equivocado');
   await p.fill('[name=clave]',CLAVE);await envia();await p.waitForSelector('[name=code]');await mira('acceso-codigo');
   await p.goto(primera);await p.fill('[name=clave]',CLAVE);await p.fill('[name=clave2]','otra distinta');await envia();await mira('acceso-alta-equivocada');
   await p.fill('[name=clave]',CLAVE);await p.fill('[name=clave2]',CLAVE);await envia();await p.waitForSelector('#seed',{state:'attached'});await mira('acceso-qr');
   await ctx.close();
  }
  for(const line of report)console.log(line);
  console.log('Incidencias de diseño:',failures,'· incidencias de siembra:',seedErrors);
  if(failures||seedErrors)process.exitCode=1;
 }finally{
  if(browser)await browser.close();
  server.kill();await new Promise(ok=>server.exitCode===null?server.once('exit',ok):ok());
  if(!process.env.KEEP)fs.rmSync(dir,{recursive:true,force:true});
 }
})().catch(e=>{console.error(e);process.exit(1)});
