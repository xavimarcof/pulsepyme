// Genera los archivos ficticios de prueba de la importación.
//   NODE_PATH=/ruta/node_modules node tests/importacion/generar.cjs [directorio]
// Con `N=50000 node generar.cjs dir` crea además clientes-N.csv y clientes-N.xlsx para medir rendimiento.
// Todos los datos son inventados: dominios .example, teléfonos de relleno y NIF calculados.
const XLSX=require('xlsx'),fs=require('fs'),path=require('path'),zlib=require('zlib');
const out=process.argv[2]||path.join(__dirname,'archivos');fs.mkdirSync(out,{recursive:true});
const dni=n=>String(n).padStart(8,'0')+'TRWAGMYFPDXBNJZSQVHLCKE'[n%23];
const cif=(letter,n)=>{const d=String(n).padStart(7,'0');let even=0,odd=0;for(let i=0;i<7;i++){const v=+d[i];if(i%2){even+=v}else{const t=v*2;odd+=Math.floor(t/10)+t%10}}const c=(10-(even+odd)%10)%10;return letter+d+('PQRSNW'.includes(letter)?'JABCDEFGHI'[c]:c)};
const nombres=['Marta','Jordi','Lucía','Íñigo','Begoña','Óscar','Núria','Peña','Zoë','José Ángel','María del Mar','Xavier','Aitana','Raúl','Inés','Guillermo','Carla','Hugo','Elena','Pau'];
const apellidos=['Soler Vidal','Puig i Roca','Navarro Peña','Etxeberria','Muñoz Cañete','Ibáñez','Güell','Castaño','O’Brien','Núñez de Balboa','Sáez','Ferrer','Quintana','Yáñez','Domènech','Zapata','Ruiz','Vega','Blasco','Roig'];
const sectores=['Clínica','Talleres','Asesoría','Estudio','Panadería','Óptica','Librería','Reformas','Viveros','Academia'];
const ciudades=[['Madrid','Madrid','28001'],['Barcelona','Barcelona','08001'],['Valencia','Valencia','46001'],['Álava','Vitoria-Gasteiz','01001'],['A Coruña','A Coruña','15001'],['Sevilla','Sevilla','41001']];
const cliente=i=>{const n=nombres[i%20],a=apellidos[(i*7)%20],s=sectores[i%10],[prov,ciu,cp]=ciudades[i%6];const emp=`${s} Ejemplo ${i+1} S.L.`;
 return {Nombre:n,Apellidos:a,Empresa:emp,'NIF/CIF':i%3?cif('B',1000000+i*37):dni(10000000+i*101),'Correo electrónico':`contacto${i+1}@empresa${i+1}.example`,'Teléfono':`6${String(10000000+i*13).slice(0,8)}`,'Dirección':`Calle de la Prueba ${i+1}, ${i%4+1}.º`, 'Código postal':cp,Ciudad:ciu,Provincia:prov,'País':'España','Página web':`https://empresa${i+1}.example`,'Persona de contacto':`${n} ${a}`,'Estado comercial':['Lead','Oportunidad','Cliente'][i%3],Origen:['Web','Recomendación','Feria'][i%3],Etiquetas:i%2?'Madrid, Prioritario':'',Observaciones:i%5?'':'Prefiere contacto por la tarde.','Fecha de alta':`${String(i%28+1).padStart(2,'0')}/${String(i%12+1).padStart(2,'0')}/2024`,'ID externo':`C-${String(i+1).padStart(5,'0')}`}};
const book=(sheets)=>{const wb=XLSX.utils.book_new();for(const [name,rows,opts] of sheets){const ws=Array.isArray(rows[0])?XLSX.utils.aoa_to_sheet(rows,opts):XLSX.utils.json_to_sheet(rows,opts);XLSX.utils.book_append_sheet(wb,ws,name)}return wb};
const save=(name,wb,type)=>XLSX.writeFile(wb,path.join(out,name),{bookType:type||path.extname(name).slice(1),compression:true});
const csv=(name,rows,sep=';',bom=true)=>{const keys=Object.keys(rows[0]);const q=v=>{v=String(v??'');return /["\n\r;,\t]/.test(v)?'"'+v.replace(/"/g,'""')+'"':v};fs.writeFileSync(path.join(out,name),(bom?'\ufeff':'')+[keys.map(q).join(sep),...rows.map(r=>keys.map(k=>q(r[k])).join(sep))].join('\r\n')+'\r\n')};
const text=(name,s)=>fs.writeFileSync(path.join(out,name),s);

// 1 · Clientes válidos (XLSX, XLS antiguo, CSV, TSV)
const validos=[...Array(20)].map((_,i)=>cliente(i));
save('01-clientes-validos.xlsx',book([['Clientes',validos]]));
save('02-clientes-validos.xls',book([['Clientes',validos]]),'biff8');
csv('03-clientes-validos-coma.csv',validos,',');
csv('04-clientes-validos-punto-y-coma.csv',validos,';');
csv('05-clientes-validos.tsv',validos,'\t');
// 2 · Duplicados dentro del archivo y contra lo ya importado con 01
const dup=[cliente(0),cliente(1),{...cliente(30)},{...cliente(30),Nombre:'Marta (repetida)','ID externo':''},{...cliente(31),'Correo electrónico':cliente(30)['Correo electrónico'],'NIF/CIF':'','ID externo':''},{...cliente(40),'Correo electrónico':'','NIF/CIF':'','ID externo':'',Nombre:validos[2].Nombre,Apellidos:validos[2].Apellidos,Empresa:validos[2].Empresa,'Teléfono':'699 000 111'},{...cliente(41),'Teléfono':validos[3]['Teléfono'],'ID externo':''},{...cliente(42),'ID externo':'C-00005',Ciudad:'Zaragoza',Origen:'Llamada'}];
csv('06-clientes-duplicados.csv',dup);
// 3 · Correos, teléfonos, NIF y fechas incorrectos
const malos=[cliente(50),{...cliente(51),'Correo electrónico':'maria.empresa51.example'},{...cliente(52),'Correo electrónico':'dos@correos.example; otro@correos.example'},{...cliente(53),'Teléfono':'llamar a la tienda'},{...cliente(54),'NIF/CIF':'12345678A'},{...cliente(55),'Fecha de alta':'31/02/2024'},{...cliente(56),Nombre:'',Apellidos:'',Empresa:'','Persona de contacto':''},{...cliente(57),'Estado comercial':'Fidelizado'},{...cliente(58),'Correo electrónico':'  CORRECTO@Empresa59.EXAMPLE  ','Teléfono':'+34 600 59 59 59'}];
csv('07-clientes-con-errores.csv',malos);
// 4 · Columnas desordenadas, columnas de más y filas de título encima de los encabezados
const des=validos.slice(0,8).map((c,i)=>({'Observaciones':c.Observaciones,'Móvil':c['Teléfono'],'Columna interna':`X${i}`,'Población':c.Ciudad,'E-mail':c['Correo electrónico'],'Razón social':`Desordenada ${i+1} S.L.`,'C.P.':c['Código postal'],'CIF':cif('B',2000000+i*11),'Contacto':`${c.Nombre} ${c.Apellidos}`,'Saldo contable':i*10.5}));
const filas=[['Listado de clientes · exportado del programa anterior'],[],Object.keys(des[0]),...des.map(Object.values)];
save('08-clientes-columnas-desordenadas.xlsx',book([['Hoja1',filas]]));
// 5 · Encabezados en catalán y en inglés, con mayúsculas, acentos y espacios de más
csv('09-clientes-encabezados-catalan.csv',validos.slice(0,6).map((c,i)=>({'  NOM ':c.Nombre,'Cognoms':c.Apellidos,'Raó social':`Empresa Catalana ${i+1} S.L.`,'NIF':cif('B',3000000+i*13),'Correu electrònic':`cat${i+1}@catalana${i+1}.example`,'Telèfon mòbil':c['Teléfono'],'Adreça':c['Dirección'],'Codi postal':'08001','Població':'Barcelona','Província':'Barcelona','Observacions':''})));
csv('10-clientes-encabezados-ingles.csv',validos.slice(0,6).map((c,i)=>({'First Name':c.Nombre,'LAST NAME':c.Apellidos,'Company':`English Company ${i+1} Ltd`,'VAT Number':cif('B',4000000+i*17),'E-Mail Address':`en${i+1}@english${i+1}.example`,'Phone':'+44 20 7946 0'+String(100+i),'Street Address':c['Dirección'],'Zip Code':'28001','City':'Madrid','State':'Madrid','Country':'United Kingdom','Website':'www.english'+(i+1)+'.example','Lead Source':'Referral','Tags':'vip','Notes':'Imported from old CRM','Created Date':'2024-0'+(i+1)+'-15'})),',');
// 6 · Productos con importes en formato español e internacional y porcentajes
const prod=[['Referencia','Nombre','Descripción','Categoría','Precio unitario','IVA %','Activo'],['00042','Página web corporativa','Diseño y desarrollo','Web','1.234,56 €','21 %','Sí'],['00043','Tienda online','','Web','1,234.56','21%','Sí'],['A-7','Mantenimiento mensual','Soporte','Soporte','1234,56','10','sí'],['A-8','Hora de consultoría','','Consultoría','1234.56','0,21','No'],['A-9','Dominio anual','','Web','12','4 %','Sí'],['A-10','Formación','Medio día','Formación','350,005','21','Sí'],['A-11','Precio mal escrito','','Web','doce euros','21','Sí'],['A-12','IVA imposible','','Web','10','121','Sí']];
text('11-productos-importes.csv','\ufeff'+prod.map(r=>r.map(v=>/[;"]/.test(v)?'"'+v+'"':v).join(';')).join('\r\n')+'\r\n');
// 7 · Facturas con fechas ambiguas (todas con día ≤ 12) y con fechas claras
const fac=(amb)=>[...Array(8)].map((_,i)=>({'Número de factura':`2024-${String(i+1).padStart(3,'0')}`,Serie:'A',Cliente:validos[i].Empresa,'NIF del cliente':validos[i]['NIF/CIF'],'Fecha de emisión':amb?`0${i+1}/0${(i%9)+2>9?9:(i%9)+2}/2024`:`${15+i}/03/2024`,'Fecha de vencimiento':amb?`0${i+1}/1${i%3}/2024`:'2024-04-30','Base imponible':'1.000,00','IVA':'210,00','Retención IRPF':i%2?'150,00':'',Total:i%2?'1.060,00':'1.210,00','Estado de cobro':['Cobrada','Pendiente'][i%2],'Importe cobrado':i%2?'200,00':'1.210,00',Observaciones:i%3?'':'Pago por transferencia'}));
csv('12-facturas-historicas.csv',fac(false));
csv('13-facturas-fechas-ambiguas.csv',fac(true));
// 8 · Libro con varias hojas (la de datos no es la primera) y una hoja oculta
{const wb=book([['Portada',[['Informe anual'],['Generado para pruebas']]],['Clientes',validos.slice(0,5)],['Productos',prod],['Oculta',[['secreto'],['no importar']]]]);wb.Workbook={Sheets:[{},{},{},{Hidden:1}]};save('14-libro-varias-hojas.xlsx',wb)}
// 9 · Archivos dañados o que no son lo que dicen ser
{const good=fs.readFileSync(path.join(out,'01-clientes-validos.xlsx'));fs.writeFileSync(path.join(out,'15-corrupto-truncado.xlsx'),good.subarray(0,Math.floor(good.length*0.6)));
 fs.writeFileSync(path.join(out,'16-imagen-renombrada.xlsx'),Buffer.concat([Buffer.from([0x89,0x50,0x4e,0x47,0x0d,0x0a,0x1a,0x0a]),Buffer.alloc(400,7)]));
 fs.writeFileSync(path.join(out,'17-vacio.csv'),'');
 fs.writeFileSync(path.join(out,'18-binario.csv'),Buffer.from([...Array(2000)].map((_,i)=>(i*37)%256)));}
// 10 · Fórmulas: en Excel (no deben evaluarse) y como texto en CSV (inyección)
{const ws=XLSX.utils.aoa_to_sheet([['Nombre','Empresa','Correo electrónico','Teléfono','Observaciones'],['Ana','Fórmulas Ejemplo S.L.','ana@formulas.example','600100100','nota normal'],['Luis','Suma Ejemplo S.L.','luis@formulas.example','600100101','']]);
 ws['E3']={t:'s',v:'resultado guardado',f:'CONCATENATE("resultado ","guardado")'};ws['B3']={t:'n',v:42,f:'SUM(40,2)'};ws['E2']={t:'s',v:'https://malicioso.example',f:'HYPERLINK("https://malicioso.example","pulsa")'};
 const wb=XLSX.utils.book_new();XLSX.utils.book_append_sheet(wb,ws,'Datos');save('19-formulas.xlsx',wb);
 text('20-inyeccion-formulas.csv','\ufeffNombre;Empresa;Correo electrónico;Observaciones\r\n=cmd|\' /C calc\'!A0;Inyección Uno S.L.;uno@inyeccion.example;normal\r\nBerta;=HYPERLINK("http://malicioso.example","x");berta@inyeccion.example;normal\r\nCarlos;Inyección Tres S.L.;carlos@inyeccion.example;"@SUM(1+1)*cmd|\' /C calc\'!A0"\r\nDiana;Inyección Cuatro S.L.;diana@inyeccion.example;-12,50 de saldo\r\nElsa;+Plus Ejemplo S.L.;elsa@inyeccion.example;+34 600 000 000\r\n');}
// 11 · Caracteres especiales, comillas, saltos de línea; en UTF-8 y en Windows-1252
{const rows=[{Nombre:'Íñigo',Apellidos:'Muñoz-Cañete',Empresa:'Peña & Güell, S.L.','Correo electrónico':'inigo@penaguell.example','Teléfono':'0034 600 200 200','Código postal':'01001',Ciudad:'Vitoria-Gasteiz',Observaciones:'Dijo: "llámame"; prefiere mañanas'},{Nombre:'François',Apellidos:'L’Hôpital',Empresa:'Crème Brûlée S.à r.l.','Correo electrónico':'francois@creme.example','Teléfono':'+33 1 23 45 67 89','Código postal':'75001',Ciudad:'París',Observaciones:'Línea uno\nLínea dos'},{Nombre:'Zoë',Apellidos:'Ångström',Empresa:'Smörgåsbord AB','Correo electrónico':'zoe@smorgasbord.example','Teléfono':'+46 8 123 456 78','Código postal':'00100',Ciudad:'Estocolmo',Observaciones:'Precio 1.000 € · 50 % dto.'}];
 csv('21-caracteres-especiales-utf8.csv',rows);
 const s=[Object.keys(rows[0]).join(';'),...rows.map(r=>Object.values(r).map(v=>/[";\n]/.test(v)?'"'+v.replace(/"/g,'""')+'"':v).join(';'))].join('\r\n')+'\r\n';
 const map={'€':0x80,'’':0x92,'…':0x85};fs.writeFileSync(path.join(out,'22-caracteres-especiales-windows1252.csv'),Buffer.from([...s].map(ch=>map[ch]??(ch.charCodeAt(0)<256?ch.charCodeAt(0):63))));
 fs.writeFileSync(path.join(out,'23-clientes-utf16.csv'),Buffer.concat([Buffer.from([0xff,0xfe]),Buffer.from(s.replace(/;/g,'\t'),'utf16le')]));}
// 12 · Campos, filas y columnas vacíos; fila de totales al final
text('24-campos-vacios.csv','\ufeffNombre;;Empresa;Correo electrónico;Teléfono;;Observaciones\r\nNoa;;Vacíos Uno S.L.;;;;\r\n;;;;;;\r\n;;Vacíos Dos S.L.;dos@vacios.example;;;\r\nPol;;;;600300300;;\r\n;;;;;;\r\n;;;;;;sin nombre ni empresa\r\nTotal;;3;;;;\r\n');
// 13 · Oportunidades y proyectos (dependen de los clientes de 01)
save('25-oportunidades.xlsx',book([['Oportunidades',[...Array(8)].map((_,i)=>({Cliente:i<6?validos[i].Empresa:`Cliente Nuevo ${i} S.L.`,'NIF del cliente':i<6?validos[i]['NIF/CIF']:'',Oportunidad:['Rediseño de la web','Tienda online','Mantenimiento anual','Campaña de captación'][i%4]+` ${i+1}`,'Importe estimado':[3500,2400.5,720,1800][i%4],Estado:['Abierta','Ganada','Perdida'][i%3],'Probabilidad %':[60,100,0][i%3],'Fecha prevista de cierre':`${10+i}/02/2027`,Observaciones:i%2?'':'Decide en enero','ID externo':`OP-${100+i}`}))]]));
save('26-proyectos-y-tareas.xlsx',book([['Proyectos',[
 {Proyecto:'Nueva web corporativa',Cliente:validos[0].Empresa,'Descripción':'Diseño y desarrollo',Estado:'En curso',Prioridad:'Alta','Fecha de inicio':'01/12/2026','Fecha de vencimiento':'31/01/2027',Etiqueta:'Web',Tarea:'Arquitectura y contenidos','Tarea completada':'Sí',Horas:'4,5','Coste por hora':'35,00',Presupuesto:'3.500,00','ID externo':'PR-7'},
 {Proyecto:'Nueva web corporativa',Cliente:validos[0].Empresa,Tarea:'Diseño de la portada','Tarea completada':'No',Horas:'1:30','ID externo':'PR-7'},
 {Proyecto:'Nueva web corporativa',Cliente:validos[0].Empresa,Tarea:'Maquetación','Tarea completada':'No',Horas:2,'ID externo':'PR-7'},
 {Proyecto:'Campaña de primavera',Cliente:validos[1].Empresa,'Descripción':'Anuncios y landing',Estado:'Pendiente',Prioridad:'Normal','Fecha de vencimiento':'2027-03-15',Tareas:'Briefing; Creatividades; Lanzamiento',Presupuesto:1200,'ID externo':'PR-8'},
 {Proyecto:'Orden interno del archivo',Cliente:'','Descripción':'Proyecto interno',Prioridad:'Baja','ID externo':'PR-9'},
 {Proyecto:'Proyecto con estado desconocido',Cliente:validos[2].Empresa,Estado:'En el limbo','ID externo':'PR-10'}]]]));
// 14 · Zip-bomba: hoja de 300 MB de ceros comprimida
if(process.env.BOMBA){const big=Buffer.alloc(8*1024*1024,0x20);const parts=[];
 // ZIP mínimo con una entrada deflate que declara un tamaño enorme
 const name=Buffer.from('xl/worksheets/sheet1.xml');const raw=Buffer.concat([Buffer.from('<worksheet><sheetData>'),...Array(45).fill(big),Buffer.from('</sheetData></worksheet>')]);
 const data=zlib.deflateRawSync(raw,{level:9});const crc=require('zlib').crc32?require('zlib').crc32(raw):0;
 const lh=Buffer.alloc(30);lh.writeUInt32LE(0x04034b50,0);lh.writeUInt16LE(20,4);lh.writeUInt16LE(8,8);lh.writeUInt32LE(crc>>>0,14);lh.writeUInt32LE(data.length,18);lh.writeUInt32LE(raw.length,22);lh.writeUInt16LE(name.length,26);
 const cd=Buffer.alloc(46);cd.writeUInt32LE(0x02014b50,0);cd.writeUInt16LE(20,4);cd.writeUInt16LE(20,6);cd.writeUInt16LE(8,10);cd.writeUInt32LE(crc>>>0,16);cd.writeUInt32LE(data.length,20);cd.writeUInt32LE(raw.length,24);cd.writeUInt16LE(name.length,28);
 const eo=Buffer.alloc(22);eo.writeUInt32LE(0x06054b50,0);eo.writeUInt16LE(1,8);eo.writeUInt16LE(1,10);eo.writeUInt32LE(46+name.length,12);eo.writeUInt32LE(30+name.length+data.length,16);
 fs.writeFileSync(path.join(out,'27-zip-bomba.xlsx'),Buffer.concat([lh,name,data,cd,name,eo]));}
// 15 · Volumen para medir rendimiento
if(process.env.N){for(const n of process.env.N.split(',').map(Number)){const rows=[...Array(n)].map((_,i)=>cliente(1000+i));csv(`clientes-${n}.csv`,rows);if(n<=50000)save(`clientes-${n}.xlsx`,book([['Clientes',rows]]))}}
console.log(fs.readdirSync(out).length,'archivos en',out);
