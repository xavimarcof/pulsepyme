// Monta el manual en PDF con los capítulos de esta carpeta y las capturas ya hechas.
//
//   CAP=/ruta/capturas OUT=/ruta/manual.pdf node manual/pdf.cjs
//
// El texto es el mismo que consulta el asistente (`src/manual.rs`). Formato de los capítulos:
// `# Capítulo`, `## Apartado`, un comentario con los datos para el asistente, párrafos, listas,
// `> nota`, tablas, `![pie](imagenes/captura.webp)`, varias en la misma línea para ponerlas seguidas, y `<!-- dibujo: recorrido -->`.
// Se para si falta una captura o si algo no se entiende.
const pw=require('playwright-core'),fs=require('fs'),path=require('path');
const cap=process.env.CAP,out=process.env.OUT;
if(!cap||!out){console.error('Faltan CAP (las capturas) y OUT (el PDF)');process.exit(2)}
const MESES=['enero','febrero','marzo','abril','mayo','junio','julio','agosto','septiembre','octubre','noviembre','diciembre'];
const hoy=new Date(),FECHA=process.env.FECHA||MESES[hoy.getMonth()]+' de '+hoy.getFullYear();
const src=f=>path.join(__dirname,'../src',f),data=(f,t)=>`data:${t};base64,`+fs.readFileSync(f).toString('base64');
const esc=s=>s.replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;');
const inl=s=>esc(s).replace(/\*\*(.+?)\*\*/g,'<b>$1</b>').replace(/`(.+?)`/g,'<code>$1</code>').replace(/«([^»]+)»/g,'<span class=ui>«$1»</span>');
const tam=f=>{const b=fs.readFileSync(f);return {w:b.readUInt32BE(16)/2,h:b.readUInt32BE(20)/2}};
const RECORRIDO=[['Lead','Alguien se interesa'],['Oportunidad','Hay venta posible'],['Presupuesto','Le haces una oferta'],['Contrato','La firmáis',1],['Proyecto','Hacéis el trabajo'],['Factura','La registras'],['Cobro','Anotas el pago']];
const DIBUJOS={recorrido:()=>'<figure class=flujo>'+RECORRIDO.map(([t,d,o],i)=>`<div class="paso${o?' opc':''}"><i>${i+1}</i><b>${t}</b><small>${d}${o?', si hace falta':''}</small></div>`).join('<span class=fl></span>')+'</figure>'};
function figura(pie,ids){
 const fs_=ids.map(id=>{const f=path.join(cap,id+'.png');if(!fs.existsSync(f))throw Error('Falta la captura '+id);return {id,f,...tam(f)}});
 if(fs_.length>1)return `<figure class=varias><div>${fs_.map(i=>`<img src="${data(i.f,'image/png')}">`).join('')}</div><figcaption>${inl(pie)}</figcaption></figure>`;
 // A su tamaño natural la letra de la pantalla se leería como la del texto. Las altas y con mucho detalle ocupan más.
 const {f,w,h}=fs_[0],ancho=Math.min(174,w*.18,(w>h?106:w>600?128:80)*w/h);
 return `<figure><img style="width:${ancho.toFixed(1)}mm" src="${data(f,'image/png')}"><figcaption>${inl(pie)}</figcaption></figure>`;
}
function bloques(texto,donde){
 const L=texto.split('\n');let h='',i=0;
 const lista=(tag,re)=>{const desde=tag==='ol'?` start=${parseInt(L[i])}`:'';let n=0,s='';while(i<L.length){if(re.test(L[i])){s+=(n++?'</li>':'')+'<li>'+inl(L[i].replace(re,''));i++}else if(/^\s{2,}\S/.test(L[i])&&n){s+='<br>'+inl(L[i].trim());i++}else break}return `<${tag}${desde}>${s}</li></${tag}>`};
 while(i<L.length){
  const l=L[i];
  if(!l.trim()){i++;continue}
  if(l.startsWith('<!--')&&!l.startsWith('<!-- dibujo')){i++;continue}
  let m;
  if(l.startsWith('![')){const v=[...l.matchAll(/!\[([^\]]*)\]\(imagenes\/([\w-]+)\.webp\)/g)];if(!v.length)throw Error('Imagen que no se entiende en '+donde+': '+l);h+=figura(v[0][1],v.map(x=>x[2]));i++}
  else if(m=l.match(/^<!-- dibujo: (\w+) -->$/)){if(!DIBUJOS[m[1]])throw Error(donde+': dibujo desconocido '+l);h+=DIBUJOS[m[1]]();i++}
  else if(/^\d+\. /.test(l))h+=lista('ol',/^\d+\. /);
  else if(/^- /.test(l))h+=lista('ul',/^- /);
  else if(l.startsWith('> ')){let s='';while(i<L.length&&L[i].startsWith('> '))s+=(s?' ':'')+L[i++].slice(2);h+=`<aside>${inl(s)}</aside>`}
  else if(l.startsWith('|')){const r=[];while(i<L.length&&L[i].startsWith('|'))r.push(L[i++].slice(1,-1).split('|').map(c=>inl(c.trim())));h+='<table><thead><tr>'+r[0].map(c=>`<th>${c}</th>`).join('')+'</tr></thead><tbody>'+r.slice(2).map(f=>'<tr>'+f.map(c=>`<td>${c}</td>`).join('')+'</tr>').join('')+'</tbody></table>'}
  else if(/^#|^\s/.test(l))throw Error(donde+': línea que no se entiende: '+l);
  else{let s='';while(i<L.length&&L[i].trim()&&!/^(\d+\. |- |> |\||!\[|<!--)/.test(L[i]))s+=(s?' ':'')+L[i++];h+=`<p>${inl(s)}</p>`}
 }
 return h;
}
const caps=fs.readdirSync(__dirname).filter(f=>/^\d\d-.+\.md$/.test(f)).sort().map((f,n)=>{
 const [cab,...ap]=fs.readFileSync(path.join(__dirname,f),'utf8').split('\n## ');
 return {n:n+1,titulo:cab.replace(/^# /,'').trim(),apartados:ap.map((a,k)=>{const j=a.indexOf('\n');return {id:`a${n+1}-${k+1}`,titulo:a.slice(0,j).trim(),html:bloques(a.slice(j+1),f)}})};
});
const CSS=`
@font-face{font-family:Inter;src:url(${data(src('ui/inter.woff2'),'font/woff2')}) format("woff2");font-weight:100 900}
@page{size:A4;margin:18mm 18mm 18mm;@bottom-right{content:counter(page);font:500 8.5pt Inter;color:#626D82}@bottom-left{content:"Manual del CRM";font:500 8.5pt Inter;color:#626D82}}
@page portada{margin:0;@bottom-right{content:none}@bottom-left{content:none}}
*{box-sizing:border-box}html{-webkit-print-color-adjust:exact}
body{margin:0;font:400 9.8pt/1.5 Inter,sans-serif;color:#1c2536}
.portada{page:portada;height:297mm;background:#0F3B32;color:#fff;padding:34mm 24mm 24mm;display:flex;flex-direction:column}
.portada svg{width:22mm;height:22mm;border-radius:4mm}
.portada h1{font-size:44pt;line-height:1.04;letter-spacing:-.035em;font-weight:700;margin:58mm 0 7mm;color:#fff}
.portada p{font-size:14pt;line-height:1.5;color:#c6cde0;max-width:125mm;margin:0}
.portada .pie{margin-top:auto;font-size:9.5pt;color:#97a2bf;border-top:.3mm solid #2b3963;padding-top:5mm;max-width:none}
.portada .raya{width:26mm;height:1.6mm;background:#FF8A4C;margin-top:10mm}
.indice{break-after:page}
h1{font-size:23pt;line-height:1.15;letter-spacing:-.028em;font-weight:700;color:#0F3B32;margin:0 0 7mm}
.indice h1{margin-bottom:6mm}
.indice .cs{columns:2;column-gap:11mm}
.indice .c{break-inside:avoid;margin:0 0 4.2mm}
.indice a{color:inherit;text-decoration:none;display:flex;gap:2mm;align-items:baseline;font-size:8.8pt;line-height:1.5;color:#3b475d}
.indice a.t{font-weight:680;font-size:9.6pt;color:#0F3B32}
.indice a span{flex:1}.indice a::after{content:attr(data-p);font-variant-numeric:tabular-nums;color:#626D82;font-weight:500}
.cap{break-before:page}
.cap>header{border-bottom:.5mm solid #FF8A4C;margin-bottom:7mm;padding-bottom:4mm}
.cap>header small{font-size:9.5pt;font-weight:600;color:#626D82}
.cap>header h1{margin:1mm 0 0}
h2{font-size:14pt;line-height:1.3;letter-spacing:-.018em;font-weight:680;color:#0F3B32;margin:7.5mm 0 2.2mm;break-after:avoid}
.cap>section:first-of-type h2{margin-top:0}
p{margin:0 0 2.5mm;orphans:3;widows:3}
b{font-weight:660;color:#0F3B32}.ui{font-weight:560;color:#0F3B32}
ol,ul{margin:0 0 3.4mm;padding-left:6.5mm}li{margin:0 0 1.1mm;padding-left:1mm;break-inside:avoid}
ol li::marker{font-weight:700;color:#c2410c}ul li::marker{color:#8490AA}
code{font:500 9pt ui-monospace,monospace;background:#F2F4F7;border-radius:1mm;padding:.2mm 1mm}
aside{background:#FFF8E6;border-left:1mm solid #FF8A4C;border-radius:0 2mm 2mm 0;padding:2.6mm 4mm;margin:3mm 0 4mm;break-inside:avoid}
figure{margin:3.5mm 0 4mm;break-inside:avoid;text-align:center}
figure img{display:inline-block;vertical-align:top;border:.3mm solid #CDD3DD;border-radius:2mm;max-width:100%}
figcaption{font-size:8.6pt;line-height:1.4;color:#626D82;margin-top:2mm}
figure:has(+ol){break-after:avoid}
.varias>div{display:flex;gap:5mm;justify-content:center;align-items:flex-start}.varias img{width:50mm}
.flujo{display:flex;align-items:stretch;gap:0;text-align:left;margin:5mm 0 6mm}
.paso{flex:1 1 0;border:.35mm solid #CDD3DD;border-radius:2mm;padding:2.4mm 1.7mm;background:#F7F8FA;min-width:0}
.paso i{display:block;font:700 8pt/1 Inter;color:#c2410c;margin-bottom:1.6mm}.paso b{display:block;font-size:7.7pt;line-height:1.25;letter-spacing:-.01em}.paso small{display:block;font-size:7pt;line-height:1.35;color:#4B5870;margin-top:.8mm}
.opc{border-style:dashed;background:#fff}
.fl{flex:0 0 3.4mm;align-self:center;height:0;border-top:.35mm solid #8490AA;position:relative}.fl::after{content:"";position:absolute;right:0;top:-1.15mm;width:1.7mm;height:1.7mm;border:solid #8490AA;border-width:.35mm .35mm 0 0;transform:rotate(45deg)}
table{width:100%;border-collapse:collapse;font-size:9pt;line-height:1.45;margin:3mm 0 5mm}th{text-align:left;font-weight:660;color:#0F3B32;border-bottom:.4mm solid #0F3B32;padding:2mm 2.5mm}td{border-bottom:.2mm solid #E4E7EC;padding:2.2mm 2.5mm;vertical-align:top}td:first-child{font-weight:640;color:#0F3B32;width:36mm}tr{break-inside:avoid}
`;
const pagina=id=>paginas[id]||'';
let paginas={};
const html=()=>`<!doctype html><html lang=es><meta charset=utf-8><title>Manual del CRM</title><style>${CSS}</style><body>
<div class=portada>${fs.readFileSync(src('iphone/brand.svg'),'utf8')}<div class=raya></div><h1>Manual<br>del CRM</h1><p>Para quien lo abre por primera vez: qué hay en cada pantalla, qué se hace en ella y qué pasa después.</p><p class=pie>${FECHA} · Los nombres, correos e importes de las capturas son de una empresa ficticia.</p></div>
<nav class=indice><h1>Contenido</h1><div class=cs>${caps.map(c=>`<div class=c><a class=t data-p="${pagina('c'+c.n)}" href="#c${c.n}"><span>${c.n}. ${esc(c.titulo)}</span></a>${c.apartados.map(a=>`<a data-p="${pagina(a.id)}" href="#${a.id}"><span>${esc(a.titulo)}</span></a>`).join('')}</div>`).join('')}</div></nav>
${caps.map(c=>`<article class=cap id=c${c.n}><header><small>Capítulo ${c.n}</small><h1>${esc(c.titulo)}</h1></header>${c.apartados.map(a=>`<section><h2 id=${a.id}>${esc(a.titulo)}</h2>${a.html}</section>`).join('')}</article>`).join('')}`;
(async()=>{
 const b=await pw.chromium.launch({executablePath:process.env.CHROMIUM||'/usr/bin/chromium',args:['--no-sandbox']});
 // Chromium no sabe poner en el índice la página de cada apartado: se imprime dos veces, y la segunda
 // lleva las páginas que se han leído de la primera.
 for(let vez=0;vez<2;vez++){
  const p=await b.newPage();await p.setContent(html(),{waitUntil:'load'});await p.evaluate(()=>document.fonts.ready);
  const pdf=(await p.pdf({preferCSSPageSize:true,printBackground:true,outline:true,tagged:true}));await p.close();
  const texto=pdf.toString('latin1'),hojas=[...texto.matchAll(/(\d+) 0 obj\n<<\/Type \/Page\n/g)].map(m=>m[1]),leidas={};
  for(const m of texto.matchAll(/\/([ac]\d+(?:-\d+)?) \[(\d+) 0 R \/XYZ/g))leidas[m[1]]=hojas.indexOf(m[2])+1;
  const faltan=caps.flatMap(c=>['c'+c.n,...c.apartados.map(a=>a.id)]).filter(id=>!leidas[id]);
  if(faltan.length)throw Error('Sin página en el índice: '+faltan.join(', '));
  if(vez&&JSON.stringify(Object.entries(leidas).sort())!==JSON.stringify(Object.entries(paginas).sort()))throw Error('El índice ha movido las páginas');
  paginas=leidas;fs.writeFileSync(out,pdf);console.log(hojas.length,'páginas');
 }
 await b.close();console.log(out,(fs.statSync(out).size/1e6).toFixed(1)+' MB');
})().catch(e=>{console.error(e.message);process.exit(1)});
