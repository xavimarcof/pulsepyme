const {chromium,webkit}=require('playwright-core'),fs=require('fs'),http=require('http'),cp=require('child_process'),crypto=require('crypto');
(async()=>{
const port=process.env.WEBKIT?18737:18736;
const dir=fs.mkdtempSync('/tmp/pul-auth-'), origin='https://127.0.0.1:'+port;
fs.writeFileSync(dir+'/pulsepyme-totp',crypto.randomBytes(32));
fs.writeFileSync(dir+'/pulsepyme-agents',crypto.randomBytes(32));
const llave=crypto.randomBytes(32).toString('hex'),setup=crypto.createHash('sha256').update(llave).digest('hex')+':'+(Math.floor(Date.now()/1000)+86400);
const server=cp.spawn(process.env.BIN||process.cwd()+'/target/release/pulsepyme',['serve'],{cwd:dir,env:{...process.env,CRM_SIGNING:"1",CRM_MCP_ORIGIN:"https://mcp.example.org",TZ:"Europe/Madrid",CREDENTIALS_DIRECTORY:dir,CRM_RUN:dir,CRM_ORIGIN:origin,CRM_SETUP:setup,CRM_GOOGLE_DIR:dir+'/google',CRM_BUZONES_DIR:dir+'/imap'}})
const b=process.env.WEBKIT ? await webkit.launch({executablePath:process.env.WEBKIT_BIN}) : await chromium.launch({executablePath:process.env.CHROMIUM||'/usr/bin/chromium',args:['--ignore-certificate-errors','--no-sandbox']});
let failures=0;
try {
// Se presenta como un iPhone: allí los avisos piden instalar antes la app. Los demás móviles, en avisos.cjs.
const iphone='Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1';
const p=await b.newPage({ignoreHTTPSErrors:true,isMobile:true,hasTouch:true,locale:'es-ES',userAgent:iphone,viewport:{width:375,height:812}});
cp.execFileSync('openssl',['req','-x509','-newkey','rsa:2048','-nodes','-keyout',dir+'/key','-out',dir+'/cert','-subj','/CN=localhost','-days','1'],{stdio:'ignore'});
const proxy=require('https').createServer({key:fs.readFileSync(dir+'/key'),cert:fs.readFileSync(dir+'/cert')},(req,res)=>{
const a=http.request({socketPath:dir+'/web.sock',path:req.url,method:req.method,headers:{...req.headers,'tailscale-user-login':'test@example.com'}},s=>{res.writeHead(s.statusCode,s.headers);s.pipe(res)});req.pipe(a)});
await new Promise(ok=>proxy.listen(port,'127.0.0.1',ok));proxy.unref();
p.setDefaultTimeout(15000);
await p.goto(origin+'/crm/unirse/'+llave);await check('empezar');await p.goto(origin+'/crm/unirse/'+llave+'?nivel=experto');await check('alta');
const clave='tres tristes tigres 26';
await p.fill('[name=nombre]','Ana');await p.fill('[name=clave]',clave);await p.fill('[name=clave2]',clave);await p.keyboard.press('Enter');
await p.locator('svg').waitFor();await check('qr');
const secret=await p.locator('#seed').textContent();
const code=cp.execFileSync('python3',['-c',`import base64,sys,hmac,hashlib,time,struct
b=hmac.new(base64.b32decode(sys.stdin.read()),struct.pack('>Q',int(time.time()//30)),hashlib.sha1).digest()
i=b[-1]&15
print('%06d'%((int.from_bytes(b[i:i+4],'big')&0x7fffffff)%1000000))`],{input:secret}).toString().trim();
await p.fill('input[name=code]',code);
await p.click('button');await p.locator('.codes').waitFor();await check('codigos');await p.locator('.codes ~ a.btn').click();
await p.locator('.trail').waitFor();await check('estreno');await p.goto(origin+'/crm/ajustes/empresa');
await p.fill('input[name=name]','Empresa de prueba');
await p.fill('input[name=legal]','Autónomo de prueba');
await p.fill('input[name=tax]','12345678Z');
await p.fill('input[name=address]','Calle de prueba 1, Madrid');
await p.getByText('Guardar empresa').click();
await p.locator('main').getByText('Centro de mando').waitFor();
async function check(name){
 await p.evaluate(async()=>{for(const d of document.querySelectorAll('details'))d.open=true;await document.fonts.ready});
 for(const width of [320,360,375,390,430,600,768,844,900,1024,1100,1366]){
  await p.setViewportSize({width,height:width===844?390:812});
  const bad=await p.evaluate(async()=>{
   await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
   const errors=[];
   if(document.documentElement.scrollWidth>innerWidth)errors.push('viewport');
   for(const e of document.querySelectorAll('input,button,select,textarea,nav a,.btn,article,form,summary,h1,h2,.row,code,svg')){
    const r=e.getBoundingClientRect();
    if(!r.width||e.matches('.sr[aria-hidden=true][tabindex="-1"]'))continue;
    const parent=e.parentElement.closest('article,form,label,nav,main,section,header,body');
    const box=parent.getBoundingClientRect();
    const cs=getComputedStyle(parent);
    // Una tabla ancha se recorre de lado dentro de su marco, también con el teclado: ahí lo que asoma no es un desborde.
    const marco=e.closest('.tblwrap'),corre=marco&&marco.scrollWidth>marco.clientWidth;
    if((!corre&&(r.left<box.left+parseFloat(cs.paddingLeft)-1 || r.right>box.right-parseFloat(cs.paddingRight)+1)) ||
      (e.matches('input:not([type=checkbox],[type=file]),textarea,select')&&parseFloat(getComputedStyle(e).fontSize)<16) ||
      (e.matches('button,nav a,summary')&&r.height<43))
     errors.push([e.tagName,e.name||e.className,Math.round(r.width),Math.round(box.width)]);
   }
   return errors;
  });
  if(bad.length){console.log(name,width,JSON.stringify(bad.slice(0,4)));failures++}
  if(process.env.SHOTS && [320,390].includes(width) && ['ajustes','ajustes-mcp','equipo-ia','revisar','f-2','propuesta','chat','f-1','inicio','p-1-0','nuevo'].includes(name))
   await p.screenshot({path:process.env.SHOTS+'/'+name+width+'.png',fullPage:true});
 }
}
async function save(fields){
 const resp=await p.context().request.post(origin+'/crm/guardar',{form:fields,headers:{Origin:origin},maxRedirects:0});
 if(resp.status()!==303)throw Error(fields.op+' '+resp.status());
}
await save({op:'alta',name:'EmpresaDeEjemploConNombreMuyLargoSinEspacios',email:'ejemplo-de-contacto-muy-largo@example.com'});
await save({op:'producto',text:'Desarrollo y mantenimiento de página web corporativa',price:'1234',rate:21});
await save({op:'presupuesto',id:1,text:'Diseño y programación',qty:1,price:'1234',rate:21});
await save({op:'linea',id:1,index:0,text:'Soporte',qty:2,price:'230',rate:21});
await save({op:'tarea',id:1,text:'Llamar y preparar documentación',date:'2027-01-02'});
const [{name,value}]=(await p.context().cookies(origin+'/crm')).filter(c=>c.name.endsWith('PulsePyme'));
cp.execFileSync('python3',['-B','tests/correo/revision.py'],{input:JSON.stringify({dir,exe:process.env.BIN||process.cwd()+'/target/release/pulsepyme',origen:origin,quien:'test@example.com',cookie:name+'='+value,entorno:{CRM_GOOGLE_DIR:dir+'/google',CRM_BUZONES_DIR:dir+'/imap'},correos:[{
 de:'ana@example.org',asunto:'Consulta web',texto:'Soy Ana de Delta. Necesito presupuesto para una web.',categoria:'lead',resumen:'Solicitud de presupuesto para una página web.',
 propuesta:{nombre:'Ana',empresa:'Delta',prioridad:'alta',faltan:'Número de páginas y fecha de lanzamiento.',seguimiento:'Confirmar alcance de la web',asunto:'Tu proyecto web',
 respuesta:'Hola Ana, gracias por escribirnos. ¿Qué secciones necesitas para tu web y para cuándo te gustaría publicarla?'}}]})});
for(const path of ['', '?new=1','/chat','/chat?id=1','/ajustes','/ajustes/mcp','/ajustes/whatsapp','/ajustes/avisar','/agenda/calendario','/ajustes/correo','/ajustes/equipo','/contratos','/cobros','/proyectos','/ajustes/empresa','/ajustes/iphone','/ajustes/control','/ajustes/automatizaciones','/ajustes/objetivo','/agentes','/equipo-ia','/revisar','/f/2','/tablero','/informe','/catalogo','/buzon','/f/1','/p/1/0']){
 const r=await p.goto(origin+'/crm'+path);
 if(!r.ok()||p.url().includes('acceso'))throw Error(path+' '+r.status());
 await check(path===''?'inicio':path==='?new=1'?'nuevo':path.slice(1).replaceAll('/','-'));
}
await p.goto(origin+'/crm');
await p.setViewportSize({width:390,height:844});
await p.locator('.dock summary').click();
await p.locator('.dock .sheet a[href="/crm/ajustes"]').click();
await p.locator('.tiles a[href="/crm/ajustes/iphone"]').click();
await p.locator('#phone-status').filter({hasText:'pantalla de inicio'}).waitFor();
if(process.env.SHOTS)await p.screenshot({path:process.env.SHOTS+'/iphone.png'});
if(!process.env.WEBKIT){
 const scope=await p.evaluate(async()=>{
  const reg=await navigator.serviceWorker.register('/crm/app/sw.js',{scope:'/crm/'});
  await navigator.serviceWorker.ready;
  await reg.unregister();
  return reg.scope;
 });
 if(scope!==origin+'/crm/')throw Error('Ámbito de la app incorrecto');
}
await p.locator('.dock > a[href="/crm/proyectos"]').click();
await p.locator('.kheading').waitFor();
await p.setViewportSize({width:1366,height:812});
await p.goto(origin+'/crm/agentes');
await p.locator('main summary').first().click();
for(const mode of ['manual','daily','weekdays','interval','webhook']){
 await p.locator('select[name=mode]').first().selectOption(mode);
 for(const key of ['daily','interval','hookinfo']){
  if(await p.locator('.'+key).first().isVisible() !== (key===mode || key==='daily'&&mode==='weekdays' || key==='hookinfo'&&mode==='webhook'))throw Error(mode+' / '+key);
 }
 await check('modo-'+mode);
 if(process.env.SHOTS && mode==='daily'){
  await p.setViewportSize({width:390,height:812});
  await p.evaluate(()=>scrollTo(0,document.body.scrollHeight));
  await p.screenshot({path:process.env.SHOTS+'/hora.png'});
 }
}
await p.locator('aside .pop a[href="/crm/ajustes"]').click();
await p.locator('.tiles').first().waitFor();
if(await p.locator('aside nav [aria-current]').getAttribute('href')!=='/crm/ajustes')throw Error('Área activa');
await p.locator('aside .brand').click();
await p.locator('main').getByText('Centro de mando').waitFor();
const agent=require('net').createServer({allowHalfOpen:true},socket=>{
 let data='';
 socket.on('data',buf=>{data+=buf});
 socket.on('end',()=>{
  if(data.startsWith('{'))return socket.end(JSON.stringify({models:['gpt-6-luna']}));
  const answer=JSON.stringify({text:JSON.stringify({tipo:'propuesta',respuesta:'Propuesta para revisar.',accion:'tarea',id:1,texto:'Llamar al cliente',fecha:'2027-01-04'})});
  setTimeout(()=>socket.end(answer),350);
 });
});
await new Promise(resolve=>agent.listen(dir+'/provider.sock',resolve));
agent.unref();
for(const [path,form] of [['/ajustes/ia',{op:'clave',p:'openai',clave:'clave-ficticia-0001'}],['/ajustes/control',{limit:100,budget:'10',rate:'0,01'}]]){
 const done=await p.evaluate(async([url,form])=>(await fetch(url,{method:'POST',body:new URLSearchParams(form)})).ok,[origin+'/crm'+path,form]);
 if(!done)throw Error('No se guarda '+path);
}
await p.goto(origin+'/crm/chat?id=1');
await p.setViewportSize({width:390,height:844});
await p.fill('textarea[name=q]','Propón una tarea para llamar al cliente el 4 de enero de 2027');
const busy=await p.locator('form.ask textarea').evaluate(t=>{
 t.form.requestSubmit();
 return !!document.querySelector('.chat[aria-busy]');
});
if(!busy)throw Error('Falta indicador de espera');
await p.getByText('Programar tarea',{exact:true}).waitFor({timeout:95000});
await check('propuesta');
agent.close();
await p.setViewportSize({width:375,height:812});
await p.goto(origin+'/crm/f/1');
const form=p.locator('form:has(input[name=op][value=tarea])');
await form.locator('[name=text]').fill('Seguimiento móvil');
await form.locator('[type=date]').fill('2027-01-04');
await form.locator('[name=tipo]').selectOption('Reunión');
await form.locator('[name=hora]').fill('15:30');
await form.locator('[name=duracion]').fill('45');
await form.locator('[name=lugar]').fill('Sala 2');
await form.locator('[name=aviso]').selectOption('30');
await form.locator('button').click();
await p.locator('.row').filter({hasText:'Seguimiento móvil'}).locator('time[datetime="2027-01-04"]').waitFor();
const meetingRow=p.locator('.row').filter({hasText:'Seguimiento móvil'});
await meetingRow.getByText(/Reunión.*15:30.*45 min.*Sala 2/).waitFor();
const controls=meetingRow.locator('xpath=following-sibling::details[1]');
await controls.locator('summary').filter({hasText:'30 min antes'}).click();
await controls.locator('[name=hora]').fill('16:00');
await controls.getByText('Guardar cambios',{exact:true}).click();
await meetingRow.getByText(/Reunión.*16:00.*45 min.*Sala 2/).waitFor();
await controls.locator('summary').click();
await controls.getByRole('checkbox').check();
await controls.getByText('Cancelar actividad',{exact:true}).click();
await meetingRow.waitFor({state:'detached'});
await save({op:'estado',id:1,index:0,status:'Enviado'});
await save({op:'estado',id:1,index:0,status:'Aceptado'});
await save({op:'contrato',id:1,index:0,text:'Condiciones de ejemplo'});
await p.goto(origin+'/crm/p/1/0');
await p.locator('input[name=stage]').waitFor();
await check('contrato');
await p.goto(origin+'/crm/facturas/P-0001-001');
await p.getByText('Preparar factura',{exact:true}).waitFor();
await check('ficha-fiscal');
await p.goto(origin+'/crm/ajustes/objetivo');
const goal=p.locator('#objetivo');
await goal.locator('[name=value]').fill('5000');
await goal.getByText('Guardar objetivo').click();
await p.waitForURL('**/crm/ajustes/objetivo');
await p.goto(origin+'/crm');
await p.locator('#facturas summary').first().click();
await p.locator('#facturas input[name=value]').fill('F-DEMO');
await p.getByText('Registrar factura').click();
await p.getByText(/F-DEMO/).first().waitFor();
await p.goto(origin+'/crm');
if(process.env.SHOTS){
 for(const width of [390,1366]){
  await p.setViewportSize({width,height:900});
  await p.evaluate(()=>document.fonts.ready);
  await p.screenshot({path:process.env.SHOTS+'/mando'+width+'.png'});
 }
}
await check('facturacion');
for(const area of ['proyectos','contratos','cobros','documentos']){await p.goto(origin+'/crm/'+area);await check(area+'-datos')}
await p.goto(origin+'/crm/proyectos?open=new');
await check('proyecto-nuevo');
await p.fill('.kan input[name=title]','Lanzamiento de tienda online');
await p.fill('.kan input[name=tag]','Diseño web');
await p.selectOption('.kan [name=priority]','3');
await p.fill('.kan [name=start]','2026-12-01');
await p.fill('.kan [name=due]','2026-12-21');
await p.getByText('Crear proyecto',{exact:true}).click();
await p.locator('.kdetail').waitFor();
await p.fill('.kan input[name=task]','Definir identidad visual y navegación');
await p.getByText('Añadir tarea',{exact:true}).click();
await p.locator('.ktask').waitFor();
await check('proyecto-detalle');
await p.goto(origin+'/crm/proyectos');
await p.setViewportSize({width:1366,height:900});
const grip=p.locator('.kcard').filter({hasText:'Lanzamiento de tienda'}).locator('.kgrip');
const start=await grip.boundingBox(),end=await p.locator('[data-phase="1"]').boundingBox();
if(process.env.SHOTS)await p.screenshot({path:process.env.SHOTS+'/kanban.png'});
await p.mouse.move(start.x+8,start.y+8);await p.mouse.down();
await p.mouse.move(end.x+30,end.y+50,{steps:10});await p.mouse.up();
await p.locator('[data-phase="1"] .kcard').filter({hasText:'Lanzamiento de tienda'}).waitFor({timeout:5000});
await check('kanban-movido');
for(const view of ['calendar','gantt']){
 await p.goto(origin+'/crm/proyectos?view='+view+'&month=2026-12');await check(view)
}
await save({op:'presupuesto',id:1,text:'Consultoría',qty:1,price:'100',rate:21});
for(const status of ['Enviado','Aceptado'])await save({op:'estado',id:1,index:1,status});
await p.goto(origin+'/crm/facturas/P-0001-002');
await p.setViewportSize({width:375,height:812});
await p.fill('[name=tax]','12345678Z');
await p.fill('[name=address]','Calle de ejemplo 2, Madrid');
await p.fill('[name=withheld]','15');
const operation=await p.inputValue('[name=operation]');
await p.getByText('Guardar preparación').click();
await p.getByText('Confirmar registro').waitFor();
await check('preparacion-fiscal');
await p.fill('[name=reference]','F-PRUEBA-2');
await p.fill('[name=date]',operation);
await p.fill('[name=due]',operation);
await p.fill('[name=amount]','106');
await p.check('[name=confirm]');
await p.getByText('Confirmar registro').click();
await p.getByText(/Saldo 106,00/).waitFor();
await check('factura-registrada');
await p.locator('aside .exit button').click();await p.locator('input[name=correo]').waitFor();
await check('login');
await p.fill('[name=correo]','test@example.com');await p.fill('[name=clave]',clave);await p.keyboard.press('Enter');
await p.locator('input[name=code]').first().waitFor();await check('login-codigo');
console.log('Errores de diseño:',failures);
if(failures)process.exitCode=1;
}finally{await b.close();server.kill();await new Promise(ok=>server.exitCode===null?server.once('exit',ok):ok());fs.rmSync(dir,{recursive:true,force:true})}
})()
