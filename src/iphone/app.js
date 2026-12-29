(()=>{
 const $=id=>document.getElementById(id);
 const status=$('phone-status'),enable=$('phone-enable'),test=$('phone-test'),stop=$('phone-stop');
 const boxes=[...document.querySelectorAll('.phoneopts input')],whose=[...document.querySelectorAll('.phonewho input')];
 const standalone=navigator.standalone===true||matchMedia('(display-mode: standalone)').matches;
 // Un iPad se presenta como un Mac, pero tiene pantalla táctil.
 const ios=/iP(hone|ad|od)/.test(navigator.userAgent)||navigator.platform==='MacIntel'&&navigator.maxTouchPoints>1;
 const android=/Android/.test(navigator.userAgent);
 const info=t=>status.textContent=t;
 const OFF='Comprueba la conexión a tu CRM y vuelve a intentarlo.';
 const WHY={
   400:'Este navegador usa un servicio de avisos que el CRM no admite. Prueba con Chrome, Firefox o Safari.',
   401:'Vuelve a entrar en el CRM.',
   409:'Ya tienes 8 dispositivos con avisos. Desactívalos en alguno que no uses.',
   410:'La suscripción ha caducado. Desactiva los avisos y vuelve a activarlos.',
   502:'El aviso no ha podido salir. Inténtalo dentro de un rato.'
 };
 const request=async(op,sub)=>{
   const topics=[0,1,2,3].map(i=>boxes.some(b=>+b.value===i&&b.checked));
   const mine=whose.some(r=>r.value==='mio'&&r.checked);
   const response=await fetch('/crm/ajustes/iphone',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({op,sub:sub.toJSON(),topics,mine})});
   if(!response.ok)throw Error(WHY[response.status]||'No se pudo completar la operación. '+OFF);
   return response.json();
 };
 const blocked=()=>ios?'Los avisos de esta app están desactivados. Permítelos en los ajustes del dispositivo, en Notificaciones.':'Los avisos del CRM están bloqueados. Permítelos en los ajustes de este sitio, en tu navegador.';
 let reg,sub,active=false;
 function controls(busy){
   enable.textContent=active?'Guardar preferencias':'Activar avisos';
   enable.disabled=busy||!boxes.length;
   stop.disabled=busy||!sub;
   test.disabled=busy||!active;
 }
 async function start(){
   if(!standalone)document.querySelector('[data-para='+(ios?'ios':android?'android':'ordenador')+']').open=true;
   if(ios&&!standalone)return info('Primero añade el CRM a la pantalla de inicio y ábrelo desde su icono.');
   if(!('serviceWorker' in navigator&&'PushManager' in window&&'Notification' in window))return info(ios?'Este dispositivo no admite avisos web. Hace falta iOS 16.4 o posterior.':'Este navegador no admite avisos. Prueba con Chrome, Firefox o Safari, sin ventana privada.');
   if(!enable.dataset.key)return info('El servicio de avisos aún no está configurado.');
   await navigator.serviceWorker.register('/crm/app/sw.js',{scope:'/crm/'});
   reg=await navigator.serviceWorker.ready;
   sub=await reg.pushManager.getSubscription();
   if(sub){
     const result=await request('status',sub);
     active=result.active;
     if(active){
       boxes.forEach(b=>b.checked=result.topics[+b.value]===true);
       whose.forEach(r=>r.checked=(r.value==='mio')===result.mine);
     }
   }
   info(active?'Avisos activos en este dispositivo.':Notification.permission==='denied'?blocked():boxes.length?'Elige de qué se te avisa y pulsa Activar avisos.':'Los avisos están desactivados en este dispositivo.');
   controls(false);
 }
 async function action(op){
   controls(true);
   try{
     if(op==='save'){
       if(!boxes.some(b=>b.checked))return info('Elige al menos una categoría o desactiva los avisos.');
       if(await Notification.requestPermission()!=='granted')return info(blocked());
       const key=Uint8Array.from(atob(enable.dataset.key.replace(/-/g,'+').replace(/_/g,'/')),c=>c.charCodeAt(0));
       sub=sub||await reg.pushManager.subscribe({userVisibleOnly:true,applicationServerKey:key});
       await request(op,sub);active=true;info('Preferencias guardadas. Pulsa Probar aviso para comprobar la entrega.');
     }else if(op==='test'){
       await request(op,sub);info('El aviso ha salido. Tiene que aparecer en unos segundos en las notificaciones de este dispositivo.');
     }else{
       await request(op,sub);active=false;await sub.unsubscribe();sub=null;info('Avisos desactivados en este dispositivo.');
     }
   }catch(e){info(e.name==='Error'?e.message:'No se pudo configurar el aviso. Revisa los permisos y la conexión.')}
   finally{controls(false)}
 }
 enable.onclick=()=>action('save');stop.onclick=()=>action('remove');test.onclick=()=>action('test');
 start().catch(e=>info(e.name==='Error'?e.message:'No se pudo iniciar el servicio de avisos. '+OFF));
})();
