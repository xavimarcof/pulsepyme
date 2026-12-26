"""Ambos casos generan la misma propuesta privada. No se envía correo."""
from marco import Empresa
with Empresa() as c:
    actor, owner=c.como("carlos"), c.como("ana")
    hidden="jordi@cliente2.example"
    free="libre@cliente.example"
    def send(op,mail,i=0):
        r=actor.post("/guardar",dict(op=op,id=i,name="Sonda",email=mail))
        assert r.status==303,(r.status,r.text[-180:])
        return int(r.location.split("/")[-1])
    def resolve(user,i,mail,old="",status="aprobar"):
        return user.post("/guardar",dict(op="revisar_email",id=i,email=mail,text=old,status=status)).status
    a,b=send("alta",hidden),send("alta",free)
    assert a!=b and c.ficha(2)["email"]==hidden
    for i,mail in [(a,hidden),(b,free)]:
        row=c.ficha(i)
        assert not row["email"] and row["pending_email"]==mail
        assert "Correo pendiente de revisión" in actor.get(f"/f/{i}").text
        assert resolve(actor,i,mail) in [400,403]
    assert "Correos por revisar (2)" in owner.get("/contactos").text
    assert resolve(owner,a,hidden)==400 and not c.ficha(a)["email"]
    assert resolve(owner,a,hidden,status="descartar")==303
    assert resolve(owner,b,free)==303 and c.ficha(b)["email"]==free
    assert resolve(owner,b,free)==400
    for addr in [hidden,"otro@cliente.example"]:
        assert send("editar",addr,b)==b
        assert c.ficha(b)["email"]==free and c.ficha(b)["pending_email"]==addr
    assert resolve(owner,b,hidden,free)==400
    assert resolve(owner,b,"otro@cliente.example",free)==303
    assert c.ficha(b)["email"]=="otro@cliente.example"
    assert c.ficha(2)["email"]==hidden
    print("OK alta, edición, aprobación, descarte, solicitud obsoleta y unicidad")
