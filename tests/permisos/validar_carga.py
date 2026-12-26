"""Reproduce escrituras de la prueba de carga para verificar los rechazos con perfiles parciales."""
import collections,re,tempfile,time,os
import rendimiento as r
r.POR_COMERCIAL=2
with tempfile.TemporaryDirectory() as d:
    ids,seeds=r.sembrar(d)
    c=r.Banco(os.environ["BIN"],d).start()
    try:
        r.entrar(c,seeds)
        r.variar(c)
        results=collections.Counter()
        for user in [r.OWNER]+r.REPS:
            i=ids.get(user,[1])[0]
            for data in [dict(op="nota",text="Nota durante la prueba de carga."),dict(op="tarea",text="Tarea de la prueba",date="2031-01-15"),dict(op="fase",stage="Oportunidad"),dict(op="fase",stage="Lead")]:
                response=c.post("/guardar",dict(id=i,**data),who=user)
                detail=re.findall(r'<h1[^>]*>(.*?)</h1>',response.text,re.S) if response.status==400 else []
                results[(response.status,detail[-1][:120] if detail else "")]+=1
        print(results)
        assert all(st in (303,403,404) or st==400 and msg in ("No tienes permiso para hacer este cambio","Ficha inexistente","Acceso denegado") for (st,msg) in results)
    finally:
        c.stop()
