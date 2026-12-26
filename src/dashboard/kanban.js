(()=>{
 const board=document.querySelector('.kboard');
 const client=document.querySelector('.kan select[name=client]');
 const owner=document.querySelector('.kan [data-owner]');
 if(client&&owner){
   const refresh=()=>owner.hidden=client.value!=='0';
   client.addEventListener('change',refresh);refresh();
 }
 if(!board)return;
 const notice=document.querySelector('#knotice');
 let drag,frame,timer;
 const say=text=>{clearTimeout(timer);notice.textContent=text;timer=setTimeout(()=>notice.textContent='',3600)};
 function update(){
   if(!drag)return;
   const {x,y}=drag;
   const speed=y<70?-13:y>innerHeight-70?13:0;
   if(speed)scrollBy(0,speed);
   const target=document.elementFromPoint(x,y)?.closest('.klane');
   if(target!==drag.target){
     drag.target?.classList.remove('kover');drag.target=target;
     target?.classList.add('kover');
     notice.textContent=target?'Mover a '+target.querySelector('h2').firstChild.nextSibling.textContent:'Suelta sobre una columna';
   }
   frame=requestAnimationFrame(update);
 }
 function end(commit){
   if(!drag)return;
   const {card,target,form}=drag;drag=null;cancelAnimationFrame(frame);
   card.classList.remove('kdragging');target?.classList.remove('kover');notice.textContent='';
   if(!commit||!target||target===card.parentElement)return;
   const select=form.elements.phase;
   if(![...select.options].some(o=>o.value===target.dataset.phase)){say('Completa las tareas antes de cerrar el proyecto.');return}
   select.value=target.dataset.phase;form.requestSubmit();
 }
 board.addEventListener('pointerdown',e=>{
   const card=e.target.closest('.kcard'), form=card?.querySelector('.kmove');
   if(!form||drag||e.button!==0||!e.isPrimary||(!e.target.closest('.kgrip')&&(e.pointerType!=='mouse'||e.target.closest('a,form'))))return;
   e.preventDefault();clearTimeout(timer);
   drag={card,form,id:e.pointerId,x:e.clientX,y:e.clientY};
   board.setPointerCapture(e.pointerId);card.classList.add('kdragging');update();
 });
 board.addEventListener('pointermove',e=>{if(drag?.id===e.pointerId){drag.x=e.clientX;drag.y=e.clientY}});
 board.addEventListener('pointerup',e=>{if(drag?.id===e.pointerId){drag.target?.classList.remove('kover');drag.target=document.elementFromPoint(e.clientX,e.clientY)?.closest('.klane');end(true)}});
 for(const type of ['lostpointercapture','pointercancel'])board.addEventListener(type,()=>end(false));
 addEventListener('keydown',e=>{if(e.key==='Escape')end(false)});
})();
