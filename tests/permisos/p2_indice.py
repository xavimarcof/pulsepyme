"""La proyección ha de coincidir con una lectura nueva aun tras rebasar el registro de cambios."""
from marco import Empresa,login
with Empresa() as c:
    owner,actor=c.como("ana"),c.como("carlos")
    target=c.ficha(2)
    email=target["email"]
    path="/contactos?q="+email.split("@")[0]
    assert email not in actor.get(path).text
    assert owner.post("/guardar",dict(op="asignar",id=2,name=login("carlos"))).status==303
    for i in range(135):
        assert owner.post("/guardar",dict(op="nota",id=1,text=f'Cambio {i}')).status==303
    assert email in actor.get(path).text
    assert owner.post("/guardar",dict(op="asignar",id=2,name=target["assigned"])).status==303
    assert owner.post("/guardar",dict(op="editar",id=2,name="Ensayo de índice",email="indice@prueba.example")).status==303
    assert 'indice@prueba.example' not in actor.get('/contactos?q=indice').text
    assert 'indice@prueba.example' in owner.get('/contactos?q=indice').text
    # Cambios rechazados no tienen efecto en la proyección.
    assert actor.post('/guardar',dict(op='editar',id=2,name='Fuera',email='otro@example.test')).status in (400,403,404)
    assert 'indice@prueba.example' in owner.get('/contactos?q=indice').text
    c.reiniciar()
    assert c.entrar('ana') and c.entrar('carlos')
    assert 'indice@prueba.example' in owner.get('/contactos?q=indice').text
    assert 'indice@prueba.example' not in actor.get('/contactos?q=indice').text
    print('OK 135 cambios, permisos, escritura rechazada y reinicio')
