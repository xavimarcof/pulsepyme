const pw=require('playwright-core'),fs=require('fs'),http=require('http'),https=require('https'),cp=require('child_process'),path=require('path');
const dir=process.env.DIR,out=process.env.OUT||'';
if(!dir||!fs.existsSync(dir+'/demo.json')){console.error('Falta DIR (directorio de la instancia servida por arnes.py --servir)');process.exit(2)}
const motor=process.env.MOTOR||'chromium';
(async()=>{
 if(out)fs.mkdirSync(out,{recursive:true});
 const demo=JSON.parse(fs.readFileSync(dir+'/demo.json','utf8')),U=demo.usuarios;
 if(!fs.existsSync(dir+'/key'))cp.execFileSync('openssl',['req','-x509','-newkey','rsa:2048','-nodes','-keyout',dir+'/key','-out',dir+'/cert','-subj','/CN=localhost','-days','1'],{stdio:'ignore'});
 const tls={key:fs.readFileSync(dir+'/key'),cert:fs.readFileSync(dir+'/cert')};
 const ORIGIN='https://prueba.example';
 const ports={};let next=Number(process.env.PORT||(motor==='webkit'?18990:18940));
 const proxy=user=>new Promise(ok=>{const port=next++;const s=https.createServer(tls,(req,res)=>{const a=http.request({socketPath:dir+'/web.sock',path:req.url,method:req.method,headers:{...req.headers,...(req.headers.origin?{origin:ORIGIN}:{}),'tailscale-user-login':user}},u=>{res.writeHead(u.statusCode,u.headers);u.pipe(res)});a.on('error',()=>res.destroy());req.pipe(a)});s.listen(port,'127.0.0.1',()=>ok(port))});
 const browser=await pw[motor].launch(motor==='webkit'?{executablePath:process.env.WEBKIT}:{executablePath:process.env.CHROMIUM||'/usr/bin/chromium',args:['--ignore-certificate-errors','--no-sandbox']});
 const assert=require('node:assert/strict');
 const login=U.ana.login,base='https://127.0.0.1:'+await proxy(login);
 for(const [width,height] of [[393,852],[320,568],[844,390],[430,932],[768,1024],[1440,900]]){
 const mobile=width<900;
 const ctx=await browser.newContext({ignoreHTTPSErrors:true,viewport:{width,height},hasTouch:mobile,isMobile:mobile,locale:'es-ES',colorScheme:width===320?'dark':'light'});
 const [cn,...v]=demo.sesiones[login].split('=');
 await ctx.addCookies([{name:cn,value:v.join('='),url:base+'/crm',secure:true,httpOnly:true,sameSite:'Strict'}]);
 const p=await ctx.newPage(); p.setDefaultTimeout(4000);
 const errors=[];p.on('pageerror',e=>errors.push(String(e)));
 if(motor==='webkit'){const res=await ctx.request.get(base+'/crm/buzon?m=25',{headers:{cookie:demo.sesiones[login]}});assert.equal(res.status(),200); await p.route(base+'/crm/buzon?m=25',route=>route.fulfill({response:res})); await p.goto(base+'/crm/buzon?m=25');}else await p.goto(base+'/crm/buzon?m=25');
 const menu=p.locator('.mmoremenu'), btn=menu.locator('summary'), pop=menu.locator('.mpop');
 const hit=async l=>mobile?l.tap():l.click();
 if(width===430)await p.locator('#lectura').evaluate(e=>e.scrollTop=180);
 await hit(btn);await p.waitForTimeout(140);
 const r=await pop.boundingBox();console.log(motor,width,r);
 if(process.env.BEFORE){break}
 assert(r.y>=0&&r.x>=0&&r.y+r.height<=height+1&&r.x+r.width<=width+1);
 if(mobile){
   const close=menu.locator('[data-close-actions]');
   await pop.evaluate(e=>e.scrollTop=e.scrollHeight);
   await p.waitForTimeout(90);
   assert(await pop.evaluate(e=>e.scrollTop+e.clientHeight>=e.scrollHeight-2));
   assert(await close.evaluate(e=>{const r=e.getBoundingClientRect();return e.contains(document.elementFromPoint(r.x+10,r.y+15))}));
   const last=await pop.locator('button').last().boundingBox();assert(last.y+last.height<=r.y+r.height+2);
   await hit(close);await p.waitForTimeout(300);if(errors.length)console.log(errors);assert(!await pop.isVisible());
   await hit(btn);await p.waitForTimeout(90);
   assert.equal(await pop.evaluate(e=>e.scrollTop),0);
   if(width===393)await p.screenshot({path:dir+'/'+motor+'.png'});
 }
 await p.keyboard.press('Escape');assert(!await pop.isVisible());assert(await btn.isVisible());assert.deepEqual(errors,[]);
 await ctx.close();
 }
 await browser.close();process.exit(0);
})().catch(e=>{console.error(e);process.exit(1)});
