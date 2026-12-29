// No fetch handler. Private CRM data is never put into Cache Storage.
self.addEventListener('install',event=>event.waitUntil(self.skipWaiting()));
self.addEventListener('activate',event=>event.waitUntil(self.clients.claim()));
self.addEventListener('push',event=>{
 const type=event.data?.text();
 const messages={
   test:['Los avisos están activos en este dispositivo.','/crm/ajustes/iphone'],
   contact:['Hay novedades en tus contactos.','/crm#resumen'],
   task:['Tienes una actividad pendiente.','/crm/agenda'],
   mail:['Hay novedades en tu correo del CRM.','/crm/buzon'],
   chat:['Hay mensajes de WhatsApp sin leer.','/crm/whatsapp?ver=sin-leer']
 };
 const [body,path]=Object.hasOwn(messages,type)?messages[type]:['Hay novedades en tu espacio de trabajo.','/crm'];
 event.waitUntil(self.registration.showNotification('PulsePyme',{body,icon:'/crm/app/icon192.png',data:path}));
});
self.addEventListener('notificationclick',event=>{
 event.notification.close();
 const target=new URL(event.notification.data||'/crm',self.location.origin);
 if(target.origin!==self.location.origin||!target.pathname.startsWith('/crm'))return;
 event.waitUntil(self.clients.openWindow(target.href));
});
