"""Reutilizar el índice no puede congelar los permisos, ni las búsquedas ni el valor del correo."""
from marco import Empresa,login,personales
with Empresa() as c:
    owner, actor=c.como("ana"), c.como("carlos")
    target=c.ficha(2)
    email=target["email"]
    assert email
    path="/contactos?q="+email.split("@")[0]
    for i in range(3):
        assert email in owner.get(path).text
        assert email not in actor.get(path).text
    for person in (login("carlos"),target["assigned"]):
        assert owner.post("/guardar",dict(op="asignar",id=2,name=person)).status==303
        assert (email in actor.get(path).text)==(person==login("carlos"))
    for scope in ("5","1"):
        assert personales(c,"ana","carlos",[("p.contactos.ver",scope)]).status==303
        assert (email in actor.get(path).text)==(scope=="5")
    assert owner.post("/guardar",dict(op="editar",id=2,name=target["name"],email="destino@ejemplo.test")).status==303
    assert email not in owner.get(path).text
    assert "destino@ejemplo.test" in owner.get("/contactos?q=destino").text
    assert "destino@ejemplo.test" not in actor.get("/contactos?q=destino").text
    print("OK índice, cambio de usuario, responsable, permisos, correo y búsqueda")
