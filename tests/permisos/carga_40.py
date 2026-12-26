"""Datos sintéticos, sin proveedores ni envíos. Agrupa 5 seguimientos por ficha."""
import tempfile,subprocess,os,json,shutil,pathlib,time,collections
import rendimiento as r
from pathlib import Path
r.POR_COMERCIAL=1
exe=r.EXE
mixed=os.getenv("MIXTA")=="1"
with tempfile.TemporaryDirectory() as seed,tempfile.TemporaryDirectory() as d:
    ids,seeds=r.sembrar(seed)
    c=r.Banco(exe,seed).start()
    try:
        snapshot=subprocess.check_output([exe,'snapshot'],env=c.env())
    finally:c.stop()
    first,sep,rest=snapshot.partition(b'\n')
    data=json.loads(first)
    examples={x['assigned']:x for x in data['contacts']}
    contacts=[]
    ids={user:[] for user in r.REPS}
    for i in range(1,10001):
        user=r.REPS[(i-1)%len(r.REPS)]
        row=examples[user]
        task=row['tasks'][0]
        tasks=[dict(task,uid='seg-'+format(i*5+j,'032x'),text=f'Seguimiento {j} de la ficha {i}',done=j==0,date=f'2026-12-{19+j:02}') for j in range(5)]
        contacts.append(dict(row,id=i,company=f'Empresa {i}',name=f'Cliente {i:05}',email=f'cliente{i}@clientes.example',phone=f'600{i:06}',tasks=tasks,quotes=[],history=['Ficha de prueba']))
        if mixed:
            contacts[-1]["history"]=[f"{day:02}/12/2026 10:00 UTC · Equipo · Nota comercial {i} del día {day}" for day in range(1,13)]
            if i%10==0:
                status=["Aceptado","Borrador","Enviado","Enviado","Borrador"][i//10%5]
                contacts[-1]["quotes"]=[dict(number=f"P-{i:04}-001",date="2026-12-10",item="Servicio mensual",qty=1,unit=10000,rate=21,tax=2100,total=12100,status=status)]
        ids[user].append(i)
    data['contacts']=contacts[::-1]
    for f in ('pulsepyme-agents','pulsepyme-totp','access.redb'):
        shutil.copy2(Path(seed)/f,Path(d)/f)
    del snapshot
    payload=json.dumps(data,ensure_ascii=False).encode()+sep+rest
    subprocess.run([exe,'restore'],cwd=d,env=dict(os.environ,CREDENTIALS_DIRECTORY=d,CRM_RUN=d),input=payload,check=True)
    del data,payload,contacts
    c=r.Banco(exe,d).start()
    try:
        r.entrar(c,seeds)
        r.variar(c)
        sample=subprocess.check_output([exe,'snapshot'],env=c.env())
        rows=json.loads(sample.split(b'\n',1)[0])['contacts']
        assert len(rows)==10000 and sum(len(x['tasks']) for x in rows)==50000
        if mixed:
            assert sum(len(row['quotes']) for row in rows)==1000
            assert sum(len(row['history']) for row in rows)>=120000
        del rows,sample
        result={'mixta':mixed,'fichas':10000,'actividades':50000,'tandas':[]}
        print('Confirmadas 10000 fichas y 50000 actividades',flush=True)
        for who,label in [(r.REPS[20],'comercial'),(r.OWNER,'direccion')]:
            result[label]=r.unitario(c,who,['','/contactos','/f/'+str(ids[r.REPS[20]][0]),'/agenda'],8)
            print(label,result[label],flush=True)
        # Verificar los códigos y medir las mismas solicitudes con y sin los rechazos previstos.
        original=c.req
        def observed(method,path,*args,**kwargs):
            t=time.perf_counter()
            response=original(method,path,*args,**kwargs)
            events.append((method,path.split("?")[0] or "/",response.status,(time.perf_counter()-t)*1000))
            if response.status==400:
                op=str(args[0]).split("&")[0] if args else ""
                rejected.append((path.split("?")[0],op,response.text.partition('<h1>')[2].partition('<')[0][:120]))
            return response
        c.req=observed
        for n,sec,delay in ([(40,40,1)] if mixed else [(30,20,1),(40,20,1),(40,40,1),(40,10,0)]):
            events=[]
            rejected=[]
            out=r.tanda(c,[r.OWNER]+r.REPS,ids,n,sec,delay,True)
            if rejected: print(collections.Counter(rejected).most_common(3),flush=True)
            out["codigos"]=dict(collections.Counter(x[2] for x in events))
            out["p95_ok"]=r.pct([x[3] for x in events if x[2] in (200,303)],.95)
            out["segundos"]=sec
            assert len(events)==out["peticiones"] and not out["errores"]
            print(out["codigos"],round(out["p95_ok"],1),flush=True)
            print(r.linea('Carga grande',out),flush=True)
            result['tandas'].append(out)
            result['memoria']=c.grupo('memory.events')
            Path(os.environ['SALIDA']).write_text(json.dumps(result,indent=2))
    finally:c.stop()
