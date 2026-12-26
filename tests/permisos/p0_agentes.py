"""Los agentes trabajan con datos de toda la empresa: solo llega a ellos quien la ve entera."""
from marco import Empresa, personales
with Empresa() as c:
    actor, owner, carla = c.como("carlos"), c.como("ana"), c.como("carla")
    fields=[("p.agentes."+action,"5") for action in ("ver","ejecutar","informes")]
    assert personales(c,"ana","carlos",fields).status==303
    for path in ("/equipo-ia","/agentes"):
        assert owner.get(path).status==200
        assert actor.get(path).status==403
    assert actor.post("/agentes",dict(op="run", id=1)).status==403
    assert actor.get("/informe").status==200
    print("OK agentes e informes con alcance parcial")
    # La directora comercial ve toda la empresa. Los agentes reciben también el objetivo del mes.
    assert personales(c,"ana","carla",fields).status==303
    assert [carla.get(path).status for path in ("/equipo-ia","/agentes")]==[200,200]
    assert personales(c,"ana","carla",fields+[("p.mando.importes","0")]).status==303
    assert [carla.get(path).status for path in ("/equipo-ia","/agentes")]==[403,403]
    assert carla.post("/agentes",dict(op="run", id=1)).status==403
    print("OK agentes e informes sin los importes del centro de mando")
