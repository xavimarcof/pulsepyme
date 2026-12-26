// «App y avisos» en un navegador de verdad, con datos ficticios: un iPhone, un móvil Android y un ordenador.
//
//   BIN=target/release/pulsepyme OUT=/ruta/capturas node tests/avisos.cjs
//
// El servicio de avisos del fabricante y el operario que los manda son de mentira: no sale nada a la red.
// Se mira lo que hace la pantalla: qué instrucciones abre, qué pide al CRM y qué le dice a la persona.
const {chromium}=require('playwright-core'),fs=require('fs'),os=require('os'),http=require('http'),https=require('https'),net=require('net'),cp=require('child_process'),crypto=require('crypto'),path=require('path');
const BIN=path.resolve(process.env.BIN||'target/release/pulsepyme'),OUT=process.env.OUT||'',PORT=Number(process.env.PORT||18790);
const OWNER='direccion@example.com',REP='lucia@example.com',ORIGIN='https://127.0.0.1:'+PORT;
const dir=fs.mkdtempSync(path.join(os.tmpdir(),'pul-avisos-'));
const sessions={},sent=[];
let answer='201',failures=0;
const ok=(what,good,detail)=>{if(good)return console.log('  OK',what);failures++;console.log('  FALLO',what,JSON.stringify(detail)||'')};
function call(user,method,url,form,extra={}){
 return new Promise((done,bad)=>{
  const body=form==null?null:new URLSearchParams(form).toString();
  const req=http.request({socketPath:dir+'/web.sock',path:url,method,headers:{'tailscale-user-login':user,origin:ORIGIN,cookie:sessions[user]||'',...(body?{'content-type':'application/x-www-form-urlencoded','content-length':Buffer.byteLength(body)}:{}),...extra}},res=>{
   let data='';res.on('data',c=>data+=c);res.on('end',()=>done({status:res.statusCode,headers:res.headers,body:data}));
  });
  req.on('error',bad);if(body)req.write(body);req.end();
 });
}
function otp(secret){
 const alphabet='ABCDEFGHIJKLMNOPQRSTUVWXYZ234567';let bits='';
 for(const ch of secret.replace(/=+$/,''))bits+=alphabet.indexOf(ch).toString(2).padStart(5,'0');
 const key=Buffer.from(bits.match(/.{8}/g).map(b=>parseInt(b,2))),counter=Buffer.alloc(8);
 counter.writeBigUInt64BE(BigInt(Math.floor(Date.now()/30000)));
 const mac=crypto.createHmac('sha1',key).update(counter).digest(),i=mac[19]&15;
 return String((mac.readUInt32BE(i)&0x7fffffff)%1000000).padStart(6,'0');
}
const LLAVE=crypto.randomBytes(32).toString('hex'),SETUP=crypto.createHash('sha256').update(LLAVE).digest('hex')+':'+(Math.floor(Date.now()/1000)+86400);
const CLAVE='tres tristes tigres 26';
async function enroll(user){
 // La primera persona estrena la instalación con el enlace; las demás eligen su contraseña al entrar.
 const nueva=!Object.keys(sessions).length,ruta=nueva?'/crm/unirse/'+LLAVE:'/crm/acceso';
 const start=await call(user,'POST',ruta,{...(nueva?{nivel:'experto',nombre:'Dirección',correo:user,ir:'seguir'}:{action:'crear'}),clave:CLAVE,clave2:CLAVE});
 const seed=/id=seed>([A-Z2-7]+)</.exec(start.body)[1],ticket=/name=ticket value="([^"]+)"/.exec(start.body)[1];
 const done=await call(user,'POST',ruta,{ticket,code:otp(seed)});
 sessions[user]=/^([^;]+)/.exec(done.headers['set-cookie'].find(c=>c.startsWith('__Secure-PulsePyme=')))[1];
}
// Lo que haría el navegador con el servicio de su fabricante.
const FAKE=({endpoint,installed,permission})=>{
 const enc=n=>btoa(String.fromCharCode(...new Uint8Array(n).fill(7))).replace(/\+/g,'-').replace(/\//g,'_').replace(/=+$/,'');
 const make=()=>({toJSON:()=>({endpoint,expirationTime:null,keys:{auth:enc(16),p256dh:enc(65)}}),unsubscribe:async()=>{localStorage.removeItem('suscrito');return true}});
 PushManager.prototype.getSubscription=async()=>localStorage.getItem('suscrito')?make():null;
 PushManager.prototype.subscribe=async o=>{if(!o.userVisibleOnly||!o.applicationServerKey.length)throw Error('petición mal hecha');localStorage.setItem('suscrito','1');return make()};
 Object.defineProperty(Notification,'permission',{get:()=>permission});
 Notification.requestPermission=async()=>permission==='default'?'granted':permission;
 if(installed!==undefined)Object.defineProperty(navigator,'standalone',{value:installed});
};
const IPHONE='Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1';
const ANDROID='Mozilla/5.0 (Linux; Android 15; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36';
const APPLE='https://web.push.apple.com/dispositivo-de-prueba-iphone',GOOGLE='https://fcm.googleapis.com/fcm/send/dispositivo-de-prueba:android',MOZILLA='https://updates.push.services.mozilla.com/wpush/v2/dispositivo-de-prueba-ordenador';
(async()=>{
 for(const f of ['pulsepyme-totp','pulsepyme-agents'])fs.writeFileSync(dir+'/'+f,crypto.randomBytes(32));
 const push=net.createServer({allowHalfOpen:true},s=>{let raw='';s.on('data',d=>raw+=d);s.on('end',()=>{sent.push(JSON.parse(raw));s.end(answer)})});
 await new Promise(done=>push.listen(dir+'/push.sock',done));
 const key=crypto.randomBytes(65).toString('base64url');
 const server=cp.spawn(BIN,['serve'],{cwd:dir,stdio:['ignore','ignore','inherit'],env:{...process.env,CRM_PUSH_PUBLIC:key,TZ:'Europe/Madrid',CREDENTIALS_DIRECTORY:dir,CRM_RUN:dir,CRM_ORIGIN:ORIGIN,CRM_SETUP:SETUP}});
 let browser;
 try{
  for(let i=0;i<100&&!fs.existsSync(dir+'/web.sock');i++)await new Promise(r=>setTimeout(r,100));
  await enroll(OWNER);
  await call(OWNER,'POST','/crm/ajustes/empresa',{name:'Estudio Demo',legal:'Estudio Demo S.L.',tax:'12345678Z',address:'Calle de la Prueba 1, 28001 Madrid',site:'',sender:''});
  await call(OWNER,'POST','/crm/ajustes/equipo/usuarios',{op:'crear',login:REP,nombre:'Lucía',rol:'comercial',modo:'activar'});
  await enroll(REP);
  cp.execFileSync('openssl',['req','-x509','-newkey','rsa:2048','-nodes','-keyout',dir+'/key','-out',dir+'/cert','-subj','/CN=localhost','-days','1'],{stdio:'ignore'});
  const tls={key:fs.readFileSync(dir+'/key'),cert:fs.readFileSync(dir+'/cert')};
  const proxy=(port,user)=>new Promise(done=>{const s=https.createServer(tls,(req,res)=>{const a=http.request({socketPath:dir+'/web.sock',path:req.url,method:req.method,headers:{...req.headers,...(req.headers.origin?{origin:ORIGIN}:{}),'tailscale-user-login':user}},u=>{res.writeHead(u.statusCode,u.headers);u.pipe(res)});a.on('error',()=>res.destroy());req.pipe(a)});s.listen(port,'127.0.0.1',done);s.unref()});
  await proxy(PORT,OWNER);await proxy(PORT+1,REP);
  browser=await chromium.launch({executablePath:process.env.CHROMIUM||'/usr/bin/chromium',args:['--ignore-certificate-errors','--no-sandbox']});
  const opened=[];
  const open=async(user,fake,options)=>{
   const base='https://127.0.0.1:'+(user===REP?PORT+1:PORT),ctx=await browser.newContext({ignoreHTTPSErrors:true,locale:'es-ES',reducedMotion:'reduce',viewport:{width:1366,height:768},...options});
   const [name,...v]=sessions[user].split('=');
   await ctx.addCookies([{name,value:v.join('='),url:base+'/crm',secure:true,httpOnly:true,sameSite:'Strict'}]);
   await ctx.addInitScript(FAKE,{permission:'default',...fake});
   const p=await ctx.newPage();p.setDefaultTimeout(6000);
   const problems=[];p.on('pageerror',e=>problems.push(String(e)));p.on('console',m=>{if(m.type()==='error'&&!/status of (400|410|502)/.test(m.text()))problems.push(m.text())});
   await p.goto(base+'/crm/ajustes/iphone');
   opened.push({ctx,problems});
   return p;
  };
  const says=async(p,what,text)=>{
   try{await p.locator('#phone-status').filter({hasText:text}).waitFor();ok(what,true)}
   catch{ok(what,false,await p.locator('#phone-status').textContent())}
  };
  const guides=p=>p.locator('details[data-para]').evaluateAll(l=>l.filter(d=>d.open).map(d=>d.dataset.para));
  const shot=(p,name,fullPage=true)=>OUT?p.screenshot({path:OUT+'/avisos-'+name+'.png',fullPage}):null;
  if(OUT)fs.mkdirSync(OUT,{recursive:true});
  const phone={isMobile:true,hasTouch:true,viewport:{width:390,height:844}};

  console.log('Un iPhone');
  let p=await open(REP,{endpoint:APPLE},{...phone,userAgent:IPHONE});
  await says(p,'sin instalar, pide añadir la app a la pantalla de inicio','Primero añade el CRM a la pantalla de inicio');
  ok('abre solo sus instrucciones',String(await guides(p))==='ios',await guides(p));
  ok('y no deja activar nada',await p.locator('#phone-enable').isDisabled());
  await shot(p,'iphone');
  p=await open(REP,{endpoint:APPLE,installed:true},{...phone,userAgent:IPHONE});
  await says(p,'desde la app instalada se puede elegir','Elige de qué se te avisa');
  ok('y ya no enseña cómo se instala',!(await guides(p)).length,await guides(p));
  await p.click('#phone-enable');
  await says(p,'se activa','Preferencias guardadas');
  p=await open(REP,{endpoint:APPLE,installed:true,permission:'denied'},{...phone,userAgent:IPHONE});
  await says(p,'con los avisos quitados en el teléfono, dice dónde se permiten','Permítelos en los ajustes del dispositivo');

  console.log('Un móvil Android');
  p=await open(REP,{endpoint:GOOGLE},{...phone,userAgent:ANDROID});
  await says(p,'sin instalar nada ya se puede elegir','Elige de qué se te avisa');
  ok('abre solo sus instrucciones',String(await guides(p))==='android',await guides(p));
  ok('una comercial no elige entre lo suyo y todo',!await p.locator('input[name=alcance]').count());
  await p.locator('input[name=tema][value="0"]').uncheck();
  await p.click('#phone-enable');
  await says(p,'se activa','Preferencias guardadas');
  await p.reload();
  await says(p,'al volver sigue activado','Avisos activos en este dispositivo.');
  const picked=()=>p.locator('input[name=tema]').evaluateAll(l=>l.filter(b=>b.checked).map(b=>b.value).join());
  ok('con lo que eligió',!(await picked()).split(',').includes('0')&&(await picked()).includes('2'),await picked());
  ok('y el botón pasa a guardar',await p.locator('#phone-enable').textContent()==='Guardar preferencias');
  await shot(p,'android');
  sent.length=0;
  await p.click('#phone-test');
  await says(p,'el aviso de prueba sale','El aviso ha salido');
  ok('hacia ese móvil y sin nada más que la clase',sent.length===1&&sent[0][0].endpoint===GOOGLE&&sent[0][1]==='test'&&sent[0].length===2,sent);
  answer='500';await p.click('#phone-test');
  await says(p,'si no sale, lo dice','El aviso no ha podido salir');
  answer='410';await p.click('#phone-test');
  await says(p,'si el servicio ya no lo reconoce, explica qué hacer','La suscripción ha caducado');
  answer='201';
  for(const box of await p.locator('input[name=tema]').all())await box.uncheck();
  await p.click('#phone-enable');
  await says(p,'sin ninguna casilla no se guarda','Elige al menos una categoría');
  await p.click('#phone-stop');
  await says(p,'se desactiva','Avisos desactivados en este dispositivo.');
  await p.reload();
  await says(p,'y al volver sigue desactivado','Elige de qué se te avisa');

  await p.goto(p.url().replace('/ajustes/iphone',''));
  await p.locator('.dock summary').click();
  await p.locator('.dock .sheet a[href="/crm/ajustes/iphone"]').scrollIntoViewIfNeeded();
  await shot(p,'menu-movil',false);
  await p.locator('.dock .sheet a[href="/crm/ajustes/iphone"]').click();
  await says(p,'se llega desde «Más»','Elige de qué se te avisa');

  console.log('Un ordenador');
  p=await open(OWNER,{endpoint:MOZILLA},{});
  await says(p,'se puede elegir sin instalar nada','Elige de qué se te avisa');
  ok('abre solo sus instrucciones',String(await guides(p))==='ordenador',await guides(p));
  await p.locator('input[name=alcance][value=mio]').check();
  await p.click('#phone-enable');
  await says(p,'quien ve toda la empresa pide solo lo suyo','Preferencias guardadas');
  await p.reload();
  await says(p,'queda activado','Avisos activos en este dispositivo.');
  ok('y con «solo de lo mío» marcado',await p.locator('input[name=alcance][value=mio]').isChecked());
  await shot(p,'ordenador');
  await p.locator('input[name=alcance][value=todo]').check();await p.click('#phone-enable');
  await says(p,'vuelve a pedirlo todo','Preferencias guardadas');
  await p.reload();await says(p,'y queda guardado','Avisos activos');
  ok('con «todo lo que veo» marcado',await p.locator('input[name=alcance][value=todo]').isChecked());
  await p.goto(p.url().replace('/ajustes/iphone',''));
  await p.locator('aside details summary').last().click();
  await shot(p,'menu-ordenador',false);
  await p.locator('aside .pop a[href="/crm/ajustes/iphone"]').click();
  await says(p,'se llega pulsando el nombre','Avisos activos');
  p=await open(OWNER,{endpoint:'https://wns2-db5p.notify.windows.com/w/?token=prueba'},{});
  await says(p,'con un navegador de otro servicio se puede intentar','Elige de qué se te avisa');
  await p.click('#phone-enable');
  await says(p,'pero se le dice que no vale y con cuáles sí','Prueba con Chrome, Firefox o Safari');
  const problems=opened.flatMap(o=>o.problems);
  ok('Sin errores en la consola del navegador',!problems.length,problems);
  console.log(failures?`${failures} fallos`:'Todo correcto');
  if(failures)process.exitCode=1;
 }finally{
  if(browser)await browser.close();
  push.close();server.kill();await new Promise(done=>server.exitCode===null?server.once('exit',done):done());
  fs.rmSync(dir,{recursive:true,force:true});
 }
})().catch(e=>{console.error(e);process.exit(1)});
