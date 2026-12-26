"""Comprueba la paginación con registros ficticios y perfiles distintos."""
from marco import Empresa
import re
with Empresa() as c:
    actor,peer=c.como("carlos"),c.como("laura")
    ids=[]
    for i in range(65):
        r=actor.post('/guardar',dict(op='alta',name=f'FichaTest{i:03}'))
        assert r.status==303
        key=int(r.location.split('/')[-1])
        ids.append(key)
        assert actor.post('/guardar',dict(op='tarea',id=key,date='2031-02-02',text=f'TareaTest{i:03}')).status==303
    for route,g,marker in [('tablero',0,'FichaTest'),('agenda',3,'TareaTest')]:
        url=f'/{route}?g={g}&p='
        pages=[]
        for n in [1,2]:
            r=actor.get(url+str(n))
            assert r.status==200
            assert ('Siguiente' if n==1 else 'Anterior') in r.text
            pages.append(re.findall(marker+r'(\d{3})',r.text))
            assert marker not in peer.get(url+str(n)).text
        assert sorted(pages[0]+pages[1])==[f'{i:03}' for i in range(65)],pages
        assert re.findall(marker+r'(\d{3})',actor.get(url+'9999999').text)==pages[1]
    assert actor.post('/guardar',dict(op='hecho',id=ids[0],index=0)).status==303
    assert 'TareaTest000' not in actor.get('/agenda?g=3&p=2').text
    print('OK 65 fichas y tareas en dos páginas, sin duplicados ni exposición a otro equipo')
    from datetime import date
    boss=c.como("ana")
    today=date.today().isoformat()
    def total():
        page=boss.get("").text
        match=re.search(r'<b>(\d+)</b> seguimientos para hoy',page)
        return int(match.group(1)) if match else 0
    before=total()
    for i,key in enumerate(ids):
        assert actor.post('/guardar',dict(op='tarea',id=key,date=today,text=f'UrgenteTest{i:03}')).status==303
    assert total()==before+65,(total(),before)
    panel=boss.get("").text
    assert 0<panel.count("<span>UrgenteTest")<=30
    assert 'seguimientos más en Agenda' in panel
    assert 'UrgenteTest' not in peer.get("").text
    assert actor.post('/guardar',dict(op='hecho',id=ids[-1],index=1)).status==303
    assert total()==before+64
    print("OK inicio, agenda, totales del día, permisos y cambio de estado")
