// Regenera src/ui/icons.inc a partir de lucide-static (licencia ISC, ver src/ui/lucide-LICENSE.txt).
//   LUCIDE=/ruta/node_modules/lucide-static node tests/iconos.cjs
const fs=require('fs'),path=require('path');
const src=process.env.LUCIDE||'node_modules/lucide-static';
const names=`layout-dashboard calendar-check users square-kanban file-text file-pen-line folder-kanban files receipt-euro wallet chart-column
sparkles bot inbox mail building-2 users-round workflow shield-check settings tag clipboard-check plug smartphone target bell
plus search chevron-right chevron-down chevron-left arrow-right arrow-left arrow-up-right external-link download x check circle-check circle-alert
triangle-alert info clock calendar grip-vertical ellipsis log-out sun moon sun-moon panel-left-close panel-left-open pencil trash-2 send paperclip
phone at-sign euro trending-up user menu house list-filter hourglass zap eye pause play refresh-cw link upload banknote badge-check lock key-round
list-todo message-square history handshake flag user-plus circle-dollar-sign file-check-2 archive gauge message-circle-question columns-3 chart-gantt
calendar-days mail-open scale package timer landmark siren list-checks user-round-check undo-2
file-spreadsheet database file-up file-down table-2 circle-x copy arrow-left-right
circle-user scroll-text shield-alert
star mails receipt truck reply reply-all forward link-2-off user-check printer maximize-2 minimize-2 rows-2 rows-3 panel-right image image-off
bold italic underline list list-ordered folder square-pen calendar-clock ban tags check-check file file-image file-archive sticky-note unlink
mail-plus ellipsis-vertical arrow-up funnel save quote shield mail-warning cloud-off circle-help mail-check text-align-start bookmark
messages-square square-check square folder-input sliders-horizontal user-round mail-search eye-off text-quote remove-formatting`.split(/\s+/);
let out='// Generado por tests/iconos.cjs · Iconos de Lucide (ISC). No editar a mano.\nmatch name {\n',missing=[];
for(const n of names){
 const f=path.join(src,'icons',n+'.svg');
 if(!fs.existsSync(f)){missing.push(n);continue}
 const body=fs.readFileSync(f,'utf8').replace(/<!--[\s\S]*?-->/,'').replace(/<svg[\s\S]*?>/,'').replace('</svg>','').replace(/\s*\n\s*/g,'').replace(/ \/>/g,'/>').replace(/"/g,"'").trim();
 out+=`"${n}" => "${body}",\n`;
}
out+='_ => "",\n}\n';
fs.writeFileSync('src/ui/icons.inc',out);
fs.copyFileSync(path.join(src,'LICENSE'),'src/ui/lucide-LICENSE.txt');
console.log(names.length-missing.length,'iconos',missing.length?'· faltan: '+missing.join(' '):'');
