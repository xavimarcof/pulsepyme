"""Prueba aislada con registros ficticios y alcances desiguales por operación."""
import re
from marco import Empresa,personales,login
with Empresa() as c:
    actor=c.como("carlos")
    owner=c.como("ana")
    a,b="/facturas/P-0001-001","/facturas/P-0002-001"
    def change(view,action):
        fields=[("p.contactos.ver","5"),("p.leads.ver","5"),("p.facturacion.ver",view),("p.facturacion.importes",view)]
        fields.extend(("p.facturacion."+key,action) for key in ["exportar","descargar","editar"])
        assert personales(c,"ana","carlos",fields).status==303
    def upload(who):
        rev=re.search("name=rev value='([^']*)'",owner.get(b).text)[1]
        data=b""
        for name,val in [("rev",rev),("verified","yes"),("file","%PDF-1.4\n%%EOF")]:
            suffix='; filename="prueba.pdf"' if name=="file" else ""
            data+=f'--testxyz\r\nContent-Disposition: form-data; name="{name}"{suffix}\r\n\r\n{val}\r\n'.encode()
        return c.req("POST",b+"/pdf/factura",data+b"--testxyz--\r\n","multipart/form-data; boundary=testxyz",who=login(who)).status
    change("1","1")
    assert actor.get("/f/2").status==200
    print("fichas fiscales",actor.get(a).status,actor.get(b).status)
    assert actor.get(a).status==200 and actor.get(b).status==404
    for level in ("1","5"):
        change(level,"1")
        csv=actor.get("/facturas.csv")
        assert csv.status==200 and "F-2026-014" in csv.text and "F-2026-015" not in csv.text, csv.status
        assert upload("carlos")==404
    assert upload("ana")==303
    assert actor.get(b+"/pdf/factura").status==404
    change("5","5")
    assert actor.get(b+"/pdf/factura").status==200
    assert "F-2026-015" in actor.get("/facturas.csv").text
    print("OK vista, CSV y PDF con alcances parciales y completos")
