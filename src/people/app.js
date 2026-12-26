(()=>{
const $=(s,r=document)=>[...r.querySelectorAll(s)];
// Copiar un enlace de invitación
$('[data-copy-from]').forEach(b=>b.addEventListener('click',()=>{
  const i=b.closest('.note,article,div').querySelector('[data-copy]');
  if(!i)return;i.select();
  (navigator.clipboard?navigator.clipboard.writeText(i.value):Promise.reject()).catch(()=>document.execCommand('copy'));
  b.textContent='Copiado';
}));
$('[data-copy]').forEach(i=>i.addEventListener('focus',()=>i.select()));
// Seleccionar a todas las personas de la lista
$('[data-all]').forEach(a=>a.addEventListener('change',()=>{
  $('input[name=ids]:not(:disabled)',a.closest('form')).forEach(c=>c.checked=a.checked);
}));
// Matriz: activar o quitar un grupo entero
const row=(tr,on)=>{
  $('input[type=checkbox]:not(:disabled)',tr).forEach(c=>c.checked=on);
};
$('button[data-group]').forEach(b=>{
  b.type='button';
  b.addEventListener('click',()=>{
    const box=b.closest('.mxg');if(!box)return;
    $('table.mx tbody tr',box).forEach(tr=>row(tr,b.dataset.group==='1'));
  });
});
// Sin «Ver» no hay nada más; marcar una acción activa «Ver»
$('table.mx:not(.mxo) tbody tr').forEach(tr=>{
  const ver=tr.querySelector('input[data-ver]');if(!ver)return;
  const others=$('input[type=checkbox]:not([data-ver])',tr);
  ver.addEventListener('change',()=>{if(!ver.checked)others.forEach(c=>c.checked=false);});
  others.forEach(c=>c.addEventListener('change',()=>{if(c.checked)ver.checked=true;}));
});
// «Actúa sobre» y «Ve importes de» no llegan más lejos que «Ve», que «Como el rol» llega hasta
// data-top. Al abrir no se cambia nada
$('table.mx tbody tr').forEach(tr=>{
  const [ve,...rest]=$('.mxs select',tr);if(!ve)return;
  const fit=cut=>rest.forEach(s=>{
    const top=+ve.value||+ve.dataset.top||9;
    if(cut&&+s.value>top)s.value=top;
    [...s.options].forEach(o=>o.disabled=+o.value>top&&!o.selected);
  });
  ve.addEventListener('change',()=>fit(true));fit(false);
});
// Ajustes personales: denegar «Ver» deniega el resto de la fila
$('table.mxo tbody tr').forEach(tr=>{
  const ver=tr.querySelector('select[name$=".ver"]');if(!ver)return;
  ver.addEventListener('change',()=>{if(ver.value==='no')$('.mxl select',tr).forEach(s=>s.value='no');});
});
// La barra de acciones masivas solo enseña los campos que hacen falta
$('.bulkbar').forEach(bar=>{
  const act=bar.querySelector('select[name=accion]');
  const show=()=>{
    const r=bar.querySelector('select[name=rol]'),e=bar.querySelector('select[name=equipo]');
    if(r)r.closest('label').hidden=act.value!=='rol';
    if(e)e.closest('label').hidden=act.value!=='equipo';
  };
  if(act){act.addEventListener('change',show);show();}
});
})();
