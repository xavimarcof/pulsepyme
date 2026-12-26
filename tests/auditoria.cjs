// Comprobaciones de diseño compartidas por las revisiones visuales. Se ejecutan dentro de la página:
// desbordes, objetivos táctiles, tamaño de letra, contraste WCAG AA y solapes entre controles.
// Con «maqueta» mira además lo que se ve mal aunque quepa: palabras e importes partidos, lo que tapa
// otra cosa o se corta, columnas sin cabecera y acciones que desaparecen al cambiar de ancho.
const AUDIT=async(maqueta=false)=>{
 // Tras cambiar el ancho, las reglas de tamaño no se aplican hasta que se pinta.
 await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));
 const errors=[],vw=innerWidth;
 const visible=e=>{const s=getComputedStyle(e);if(s.visibility==='hidden'||s.display==='none')return false;const r=e.getBoundingClientRect();return r.width>0&&r.height>0&&!e.closest('[hidden]')&&!e.closest('details:not([open]) > :not(summary)')};
 if(document.documentElement.scrollWidth>vw+1)errors.push('desborde horizontal '+document.documentElement.scrollWidth+'>'+vw);
 const scroller=e=>{for(let p=e.parentElement;p;p=p.parentElement){const s=getComputedStyle(p);if(/auto|scroll/.test(s.overflowX)&&p.scrollWidth>p.clientWidth)return true}return false};
 for(const e of document.querySelectorAll('input,button,select,textarea,a,summary,h1,h2,h3,p,small,table,article,form,label,code,svg,img')){
  // Lo que ni se ve, ni se lee, ni recibe el foco (el botón que da a «Intro» su significado) no se toca.
  if(e.matches('.sr[aria-hidden=true][tabindex="-1"]'))continue;
  if(!visible(e)||scroller(e))continue;
  const r=e.getBoundingClientRect();
  if(r.right>vw+1||r.left<-1)errors.push('fuera de pantalla '+e.tagName+'.'+(e.className.baseVal??e.className)+' '+Math.round(r.left)+'–'+Math.round(r.right));
  const cs=getComputedStyle(e);
  if(e.matches('input:not([type=checkbox],[type=radio],[type=file],[type=hidden]),textarea,select')&&parseFloat(cs.fontSize)<16&&vw<900)errors.push('campo <16px '+(e.name||e.id));
  const touch=vw<900&&e.matches('button,summary,select,input:not([type=hidden],[type=checkbox],[type=radio]),.btn,.dock a,[data-touch]');
  if(touch&&(r.height<43.5||r.width<43.5))errors.push('objetivo táctil '+e.tagName+'.'+e.className+' '+Math.round(r.width)+'×'+Math.round(r.height)+' '+(e.textContent||e.name||'').trim().slice(0,24));
  // Con letra 0 solo vale lo que se queda en su icono, como la marca con el menú plegado.
  if(e.matches('p,small,label,a,button,h1,h2,h3,summary,code')&&e.textContent.trim()&&parseFloat(cs.fontSize)<11&&!(parseFloat(cs.fontSize)===0&&e.querySelector('svg,img')))errors.push('texto <11px '+e.tagName+' '+e.textContent.trim().slice(0,24));
 }
 // Contraste WCAG AA sobre el fondo opaco más cercano
 const lum=c=>{const v=c.map(x=>{x/=255;return x<=.03928?x/12.92:((x+.055)/1.055)**2.4});return .2126*v[0]+.7152*v[1]+.0722*v[2]};
 const parse=s=>{const m=/rgba?\(([^)]+)\)/.exec(s);if(!m)return null;const p=m[1].split(/[ ,/]+/).map(Number);return [p[0],p[1],p[2],p.length>3?p[3]:1]};
 const over=(f,b)=>[0,1,2].map(i=>f[i]*f[3]+b[i]*(1-f[3]));
 const backdrop=e=>{const stack=[];for(let p=e;p;p=p.parentElement){const s=getComputedStyle(p);if(s.backgroundImage!=='none')return null;const c=parse(s.backgroundColor);if(c&&c[3]>0){stack.push(c);if(c[3]===1)break}}let base=[255,255,255];const root=parse(getComputedStyle(document.documentElement).backgroundColor);if(root&&root[3]===1&&!stack.some(c=>c[3]===1))base=root.slice(0,3);for(const c of stack.reverse())base=over(c,base);return base};
 const seen=new Set();
 const walker=document.createTreeWalker(document.body,NodeFilter.SHOW_TEXT);
 for(let n;n=walker.nextNode();){
  const e=n.parentElement;if(!n.textContent.trim()||seen.has(e)||!visible(e)||e.closest('svg,script,style,[aria-hidden=true]'))continue;seen.add(e);
  const cs=getComputedStyle(e);if(parseFloat(cs.opacity)<1)continue;
  const fg=parse(cs.color),bg=backdrop(e);if(!fg||!bg)continue;
  const a=lum(over(fg,bg)),b=lum(bg),ratio=(Math.max(a,b)+.05)/(Math.min(a,b)+.05);
  const size=parseFloat(cs.fontSize),big=size>=24||size>=18.66&&parseInt(cs.fontWeight)>=700;
  const disabled=e.closest(':disabled,[aria-disabled=true]');
  if(!disabled&&ratio<(big?3:4.5)-.02)errors.push('contraste '+ratio.toFixed(2)+' '+e.tagName+'.'+e.className+' «'+n.textContent.trim().slice(0,22)+'»');
 }
 // Solapes entre controles hermanos
 const ctl=[...document.querySelectorAll('main button,main input:not([type=hidden]),main select,main textarea,main a.btn')].filter(visible).filter(e=>!scroller(e));
 for(let i=0;i<ctl.length;i++)for(let j=i+1;j<ctl.length&&j<i+6;j++){
  const a=ctl[i].getBoundingClientRect(),b=ctl[j].getBoundingClientRect();
  if(ctl[i].contains(ctl[j])||ctl[j].contains(ctl[i]))continue;
  const w=Math.min(a.right,b.right)-Math.max(a.left,b.left),h=Math.min(a.bottom,b.bottom)-Math.max(a.top,b.top);
  if(w>2&&h>2)errors.push('solape '+(ctl[i].name||ctl[i].textContent.trim().slice(0,16))+' / '+(ctl[j].name||ctl[j].textContent.trim().slice(0,16)));
 }
 if(!maqueta)return errors;
 // ── Maquetación: lo que se ve mal aunque quepa ──
 const quien=e=>e.tagName.toLowerCase()+(typeof e.className==='string'&&e.className?'.'+e.className.trim().split(/\s+/).join('.'):'')+' «'+(e.innerText||e.value||e.getAttribute('aria-label')||'').trim().replace(/\s+/g,' ').slice(0,28)+'»';
 const lineas=(n,a,b)=>{const g=document.createRange();g.setStart(n,a);g.setEnd(n,b);const l=[];let ancho=0;for(const q of g.getClientRects()){if(!q.width)continue;ancho+=q.width;if(!l.some(y=>Math.abs(y-q.top)<q.height/2))l.push(q.top)}return {n:l.length,ancho}};
 const textos=[];
 const camino=document.createTreeWalker(document.body,NodeFilter.SHOW_TEXT);
 for(let n;n=camino.nextNode();)if(n.textContent.trim()&&n.parentElement.checkVisibility()&&!n.parentElement.closest('script,style,option,textarea,.sr,.skip'))textos.push(n);
 for(const n of textos){
  const e=n.parentElement,t=n.textContent;
  // Una palabra normal no se parte: solo las que no caben de ninguna manera (más de 220 px).
  for(const m of t.matchAll(/[^\s\-\/–—·]{2,}/g)){
   const l=lineas(n,m.index,m.index+m[0].length);
   if(l.n>1&&l.ancho<=Math.min(220,vw*.55))errors.push('palabra partida «'+m[0].slice(0,34)+'» en '+quien(e.closest('td,th,button,a,li,p,h1,h2,h3,label,small,b')||e));
  }
  // En lo que escribe una persona (condiciones, mensajes) los espacios son suyos.
  if(!e.closest('.terms,.bubble'))for(const m of t.matchAll(/[−-]?\d[\d.]*(?:,\d+)?[\s\u00a0\u202f]?€/g))if(lineas(n,m.index,m.index+m[0].length).n>1)errors.push('importe en dos líneas «'+m[0]+'» en '+quien(e));
 }
 // Lo que se corta sin que se pueda desplazar, y los desplegables que no enseñan lo elegido
 const pincel=document.createElement('canvas').getContext('2d');
 for(const e of document.querySelectorAll('body *')){
  if(e.closest('svg,.sr,.skip')||!visible(e)||!e.checkVisibility())continue;
  const cs=getComputedStyle(e);
  if(/hidden|clip/.test(cs.overflowX)&&!e.matches('input')&&cs.textOverflow!=='ellipsis'&&e.scrollWidth>e.clientWidth+1&&e.clientWidth>0)errors.push(`cortado sin poder desplazarlo ${quien(e)} ${e.scrollWidth}>${e.clientWidth}`);
  if(e.tagName==='SELECT'){
   pincel.font=cs.font;const w=pincel.measureText(e.selectedOptions[0]?.text||'').width,libre=e.clientWidth-parseFloat(cs.paddingLeft)-parseFloat(cs.paddingRight);
   // Lo que ha escrito una persona (un nombre larguísimo) puede no caber en ningún sitio.
   if(w>libre+3&&libre<Math.min(200,vw*.5))errors.push(`desplegable cortado ${e.name||e.id} «${e.selectedOptions[0].text.slice(0,30)}» ${Math.round(w)}>${Math.round(libre)}`);
  }
  // Un botón de varias líneas lleva aire arriba y abajo
  if(e.matches('button,.btn,.reviewlink,.chip,main summary')){
   const r=e.getBoundingClientRect();
   for(const n of textos)if(e.contains(n)){const g=document.createRange();g.selectNodeContents(n);const q=g.getBoundingClientRect();if(q.width&&(q.top-r.top<2||r.bottom-q.bottom<2)){errors.push('texto pegado al borde '+quien(e));break}}
  }
  // Una tabla se desplaza de lado solo si se anuncia y se llega con el teclado, o si alguien escribió algo larguísimo
  if(e.matches('.tblwrap')&&e.scrollWidth>e.clientWidth+1&&!e.hasAttribute('tabindex')&&![...e.querySelectorAll('td')].some(c=>c.offsetWidth>=parseFloat(getComputedStyle(c).maxWidth)-1))errors.push(`tabla que no cabe ${e.scrollWidth}>${e.clientWidth}`);
  // Nada pisa el margen interior de su tarjeta
  if(e.matches('article :is(button,.btn,select,input,textarea)')&&!e.closest('.tblwrap,.over,.kboard')){
   const t=e.closest('article'),r=e.getBoundingClientRect(),c=t.getBoundingClientRect(),aire=parseFloat(getComputedStyle(t).paddingRight);
   if(r.right>c.right-aire/2+1)errors.push('se sale de su tarjeta '+quien(e));
  }
  // En táctil, un enlace suelto se toca con el dedo; dentro de una frase, no hace falta
  if(vw<900&&e.matches('main a')){
   const r=e.getBoundingClientRect(),frase=cs.display==='inline'&&[...e.parentElement.childNodes].some(n=>n.nodeType===3&&n.textContent.trim().length>2);
   if(!frase&&r.height<43.5)errors.push(`enlace pequeño para el dedo ${quien(e)} ${Math.round(r.width)}×${Math.round(r.height)}`);
  }
 }
 // Los textos de ejemplo se leen (4,5) y se ve dónde acaba un campo y quién ha entrado (3)
 const razon=(f,b)=>{const c=lum(over(f,b)),d=lum(b);return (Math.max(c,d)+.05)/(Math.min(c,d)+.05)};
 for(const e of document.querySelectorAll('input:not([type=hidden],[type=file],[type=color],[type=range]),select,textarea,.me .avatar')){
  if(!visible(e)||!e.checkVisibility()||e.disabled)continue;
  const cs=getComputedStyle(e),fuera=backdrop(e.parentElement),dentro=backdrop(e);if(!fuera)continue;
  const borde=razon(parse(e.matches('.avatar')?cs.backgroundColor:cs.borderTopColor),fuera);
  if(!e.checked&&borde<2.98)errors.push(`borde poco visible ${borde.toFixed(2)} ${e.name||quien(e)}`);
  const ph=e.placeholder&&dentro&&razon(parse(getComputedStyle(e,'::placeholder').color),dentro);
  if(ph&&ph<4.48)errors.push(`texto de ejemplo ${ph.toFixed(2)} ${e.name} «${e.placeholder.slice(0,22)}»`);
 }
 // Cada columna que se ve lleva su cabecera encima
 for(const t of document.querySelectorAll('table')){
  const h=t.querySelector('thead tr:last-child');if(!h||!visible(t)||!h.checkVisibility())continue;
  const cab=[...h.children].filter(c=>c.checkVisibility()).map(c=>c.getBoundingClientRect());
  for(const f of t.querySelectorAll('tbody tr')){
   const sin=[...f.children].filter(c=>c.checkVisibility()&&c.getBoundingClientRect().width>0).filter(c=>{const r=c.getBoundingClientRect();return !cab.some(q=>q.left<r.right-1&&q.right>r.left+1)});
   if(sin.length){errors.push('columna sin cabecera '+quien(sin[0]));break}
   const n=[...f.children].filter(c=>c.checkVisibility()).reduce((s,c)=>s+c.colSpan,0),m=[...h.children].filter(c=>c.checkVisibility()).reduce((s,c)=>s+c.colSpan,0);
   if(n!==m){errors.push(`columna sin cabecera: ${m} cabeceras y ${n} celdas en ${quien(f)}`);break}
  }
 }
 // Ninguna acción se esconde por el ancho: o se ve, o hay otra igual a la vista (o en un desplegable)
 const destino=e=>{if(e.tagName==='A')return e.getAttribute('href');const f=e.form;if(!f)return null;return [f.getAttribute('action')||location.pathname,...[...f.elements].filter(i=>i.type==='hidden'&&i.name!=='volver').map(i=>i.name+'='+i.value),e.name+'='+e.value].join(' ')};
 const oculto=e=>{for(let p=e;p&&p!==document.body;p=p.parentElement){if(p.hidden)return false;if(p.tagName==='DETAILS'&&!p.open&&!e.closest('summary'))return false}return !e.checkVisibility()};
 const acciones=[...document.querySelectorAll('a[href],button:not([type=button])')];
 const alcanza=new Set(acciones.filter(e=>!oculto(e)&&!e.closest('[hidden]')).map(destino));
 for(const e of acciones)if(e.closest('main')&&oculto(e)&&!alcanza.has(destino(e)))errors.push('acción que desaparece '+e.tagName.toLowerCase()+' «'+e.textContent.trim().slice(0,28)+'» '+destino(e));
 // Nada fijo tapa un control cuando se lleva a la vista, y las opciones del menú no se pisan
 const x0=scrollX,y0=scrollY,caja=document.querySelector('.side nav'),n0=caja?.scrollTop;
 for(const e of document.querySelectorAll('main :is(a,button,input,select,textarea,summary),.side a,.side button')){
  if(e.type==='hidden'||!e.checkVisibility()||!visible(e))continue;
  e.scrollIntoView({block:'nearest',inline:'nearest',behavior:'instant'});
  const r=e.getClientRects()[0];if(!r||r.width<2)continue;
  const x=r.left+r.width/2,y=r.top+r.height/2;
  if(x<0||y<0||x>=vw||y>=innerHeight){errors.push('no se llega '+quien(e));continue}
  const c=document.elementFromPoint(x,y);
  if(c&&c!==e&&!e.contains(c)&&!c.contains(e)&&!c.closest('label')?.contains(e))errors.push(`tapado ${quien(e)} por ${quien(c)}`);
 }
 if(caja&&caja.checkVisibility()){
  const v=[...caja.children].filter(e=>e.checkVisibility());
  for(let i=1;i<v.length;i++){const a=v[i-1].getBoundingClientRect(),b=v[i].getBoundingClientRect();if(a.bottom>b.top+1||a.top>b.top){errors.push('el menú se pisa '+quien(v[i-1])+' / '+quien(v[i]));break}}
  caja.scrollTop=n0;
 }
 scrollTo({left:x0,top:y0,behavior:'instant'});
 return [...new Set(errors)];
};
module.exports={AUDIT};
