import html,subprocess as sp,tempfile,os,json,time,pathlib,re,sys,types,urllib.parse
sys.path.insert(0,os.path.join(os.path.dirname(os.path.abspath(__file__)),'tests'))
import acceso
exe=os.environ.get('BIN') or os.path.abspath('target/release/pulsepyme')
REP='rep@example.org'
with tempfile.TemporaryDirectory() as d:
 pathlib.Path(d,"pulsepyme-totp").write_bytes(os.urandom(32))
 pathlib.Path(d,"pulsepyme-agents").write_bytes(os.urandom(32))
 llave,setup=acceso.enlace()
 env=dict(os.environ,CRM_PUSH_PUBLIC="test",CRM_SIGNING="1",CRM_MCP_ORIGIN="https://mcp.example.org",TZ="Europe/Madrid",CREDENTIALS_DIRECTORY=d,CRM_RUN=d,CRM_ORIGIN='https://test',CRM_SETUP=setup,CRM_GOOGLE_DIR=d+'/google',CRM_BUZONES_DIR=d+'/imap')
 p=sp.Popen([exe,'serve'],cwd=d,env=env)
 try:
  # Con la máquina cargada tarda más: se espera a que conteste, no un tiempo fijo.
  def ready():
   for _ in range(100):
    if sp.run(['curl','-s','-o','/dev/null','--unix-socket',d+'/web.sock','http://localhost/crm']).returncode==0: return
    time.sleep(.1)
  ready()
  import hmac,hashlib,struct,base64,re
  sessions={}
  def fetch(path,data=None,owner='demo',origin='https://test',cookie=None):
   cookie=sessions.get(owner,'') if cookie is None else cookie
   raw=sp.check_output(['curl','-sS','-i','--unix-socket',d+'/web.sock','-H','Tailscale-User-Login: '+owner,'-H','Origin: '+origin,'-H','Cookie: '+cookie,'-w','%{http_code}','http://localhost/crm'+('' if path=='/' else path)]+(['--data-binary','@-'] if data else []),input=data.encode() if data else None).decode()
   return raw.split('\r\n\r\n',1)
  def web(*args,**kwargs):return fetch(*args,**kwargs)[1]
  def otp(seed,offset=0):
   k=base64.b32decode(seed)
   stamp=struct.pack('>Q',int(time.time()//30)+offset)
   b=hmac.new(k,stamp,hashlib.sha1).digest()
   i=b[-1]&15
   return '%06d'%((int.from_bytes(b[i:i+4],'big')&0x7fffffff)%1000000)
  # El código para dar de alta el móvil. Los avisos también llevan un dibujo, su icono, y ese no cuenta.
  def qr(t):return '<svg' in t.replace('<svg class=i ','')
  def puerta(user):
   def pedir(ruta,datos):
    headers,body=fetch(ruta,urllib.parse.urlencode(datos) if datos else None,owner=user,cookie='')
    lineas=[l.split(': ',1) for l in headers.split('\r\n')[1:]]
    return types.SimpleNamespace(status=int(body[-3:]),text=body[:-3],headers=acceso.cabeceras(lineas))
   return pedir
  def dentro(user,r,codigo):
   for cookie in r.headers['set-cookie'].split('\n'):
    assert 'HttpOnly' in cookie and 'Secure' in cookie and 'SameSite=Strict' in cookie and 'Path=/crm;' in cookie
   sessions[user]=acceso.sesion(r)
   codes=re.findall('<code>([^<]+)</code>',r.text)
   assert len(codes)==8
   # El código ya se ha gastado: con la contraseña buena, tampoco abre otra sesión.
   assert web('/acceso',f'code={codigo}',owner=user,cookie='').endswith('401')
   otra=puerta(user)('/acceso',dict(action='entrar',correo=user,clave=acceso.CLAVE))
   assert otra.status==200 and 'set-cookie' not in otra.headers and not qr(otra.text)
   otra=puerta(user)('/acceso',dict(ticket=acceso.pase(otra.text),code=codigo))
   assert otra.status==401 and 'set-cookie' not in otra.headers
   assert web('/acceso',owner=user)=='303' and not qr(web('/acceso?otra=1',owner=user))
   return codes
  def enroll(user):
   usado=[]
   def primero(seed):usado.append(otp(seed));return usado[0]
   pedir,vistas=puerta(user),[]
   def ver(*a):vistas.append(pedir(*a));return vistas[-1]
   # Quien llega con el enlace estrena la instalación; los demás eligen su contraseña al entrar.
   r,seed=acceso.alta(ver,primero) if sessions else acceso.estrenar(ver,llave,user,primero)
   assert r.status==200 and seed and any(qr(v.text) for v in vistas) and not qr(r.text)
   return seed,dentro(user,r,usado[0])
  # Sin estrenar no hay nada que ver ni formulario que rellenar, y el enlace no sirve si no es ese.
  for path in ['/','/acceso','/contactos','/unirse/'+'a'*64]:
   r=web(path);assert r.endswith('403') and 'pulsepyme enlace' in r and '<form' not in r,path
  assert web('/guardar','op=alta&name=X').endswith('403')
  seed,codes=enroll('demo');dueno=sessions.pop('demo');sessions['']=''
  # El enlace ya no estrena nada: a quien lo usó le lleva a su CRM y a cualquier otra persona, a ninguna parte.
  assert web('/unirse/'+llave)=='303' and web('/unirse/'+llave,owner='otra')=='403'
  for path in ['/','/ajustes/mcp','/equipo-ia','/ajustes','/ajustes/correo','/ajustes/equipo','/agentes','/mando','/revisar','/chat','/chat?id=1','/f/1','/pdf/1/0','/contrato/1/0','/buzon','/informe','/tablero']:
   assert web(path)=='303'
  assert web('/guardar','op=alta&name=X')=='401'
  clave=urllib.parse.quote_plus(acceso.CLAVE)
  assert web('/acceso',f'action=crear&clave={clave}&clave2={clave}',origin='otro')=='403'
  # Sin contraseña no se llega a la aplicación, ni con una corta o escrita distinta la segunda vez.
  for mala in ['','code=123456','action=crear','action=crear&clave=corta&clave2=corta',f'action=crear&clave={clave}&clave2={clave}x']:
   r=web('/unirse/'+llave,mala or 'x=1',cookie=None);assert not r.endswith('303') and not qr(r),mala
  assert 'standalone' in web('/app/manifest.webmanifest') and 'notificationclick' in web('/app/sw.js')
  assert web('/app/anything')=='404'
  assert web('/ajustes/iphone')=='303'
  sessions['demo']=dueno
  # Sin nombre de empresa, cualquier opción lleva a ponerlo.
  assert web('/')=='303' and 'Nombre de la empresa' in web('/estreno/empresa')
  assert web('/cobros')=='303'
  assert web('/ajustes/empresa','name=Demo&legal=Demo&tax=&address=&site=&sender=hola%40empresa.example').endswith('400')
  assert web('/ajustes/empresa','name=Demo&legal=Demo&tax=&address=&site=&sender=')=='303'
  assert 'Demo' in web('/')
  team='/ajustes/equipo/usuarios'
  assert web('/',owner=REP)=='403'
  assert web(team,'op=crear&login=rep%40example.org&nombre=Rep&rol=comercial&modo=activar')=='303'
  assert web('/',owner=REP,cookie=sessions['demo'])=='303'
  _,rep_codes=enroll(REP)
  assert web('/proyectos',owner=REP).endswith('200')
  assert '100 al día' not in web('/ajustes/control')
  assert web('/ajustes/control','limit=999&budget=1&rate=1',owner=REP)=='403'
  assert web('/ajustes/control','limit=100&budget=1&rate=0.01')=='303'
  import datetime
  # El día de la empresa, que en UTC puede ser todavía el anterior.
  import zoneinfo
  today=datetime.datetime.now(zoneinfo.ZoneInfo('Europe/Madrid')).date().isoformat()
  def dicha(iso):
   # Como se dicen las fechas en pantalla: «24 dic», con el año si no es el actual.
   d=datetime.date.fromisoformat(iso);mes='ene feb mar abr may jun jul ago sep oct nov dic'.split()[d.month-1]
   return f'{d.day} {mes}'+('' if iso[:4]==today[:4] else f' {d.year}')
  assert 'Centro de mando' in web('/') and 'Resumen comercial' in web('/')
  assert 'Centro de mando' not in web('/',owner=REP)
  for path in ['/ajustes','/ajustes/correo','/ajustes/objetivo','/ajustes/equipo','/ajustes/automatizaciones']:
   assert web(path,owner=REP)=='403' and '<title>Ajustes · ' in web(path)
  assert '/crm/ajustes/correo/conectar' in web('/ajustes/correo')
  assert 'Equipo y permisos' in web('/') and 'Equipo y permisos' not in web('/',owner=REP) and 'Equipo y permisos' in web('/ajustes/equipo')
  assert 'Nuevo producto' not in web('/catalogo',owner=REP)
  assert web('/mando',owner=REP)=='403'
  assert web('/mando','op=goal&key=2026-01&value=1',owner=REP)=='403'
  assert web('/mando','op=goal&key=2026-01&value=1',origin='otro')=='403'
  assert web('/mando','op=pause&key=report')=='403'
  assert web('/mando',f'op=goal&key={today[:7]}&value=1000')=='303'
  assert web('/mando','op=add&value=test%40example.org&confirm=yes')=='403'
  assert web(team,'op=crear&login=test%40example.org&rol=comercial&modo=activar').endswith('400')
  assert web(team,'op=crear&login=test%40example.org&nombre=Test&rol=comercial&modo=activar',owner=REP)=='403'
  assert web(team,'op=crear&login=test%40example.org&nombre=Test&rol=comercial&modo=activar',origin='otro')=='403'
  headers,_=fetch(team,'op=crear&login=test%40example.org&nombre=Test&rol=comercial&modo=activar')
  assert headers.startswith('HTTP/1.1 303')
  tester=re.search(r'location: /crm/ajustes/equipo/usuarios/(\d+)',headers,re.I)[1]
  assert 'Crea tu contraseña' in web('/acceso',owner='test@example.org')
  assert web(team,'op=suspender&id='+tester)=='303'
  suspended=web('/acceso',owner='test@example.org')
  assert suspended.endswith('403') and 'Acceso suspendido' in suspended
  # El número de cada persona depende del orden en que se creó.
  def numero(login):return re.search(r'usuarios/(\d+).><span[^>]*>.</span><span><b>[^<]*</b><small>'+login+'<',web(team))[1]
  mio=numero('demo')
  assert web(team,'op=suspender&id='+mio).endswith('403') and 'Propietario' in web(team+'/'+mio)
  assert web('/',owner='otro')=='403'
  assert web('/guardar','op=alta&name=X',origin='otro')=='403'
  assert web('/guardar','op=alta&name=Ejemplo&email=a%40b.es')=='303'
  assert web('/guardar','op=alta&name=Otro&email=A%40b.es').endswith('400')
  assert web('/guardar','op=fase&id=1&stage=Cliente')=='303'
  # Lo que se da de alta como lo haría un asistente conectado, con su clave.
  vistas='metrics contacts tasks products draft create follow'
  llavero=re.search("value='(pul_[A-Za-z0-9_-]+)'",web('/ajustes/mcp','op=create&label=Pruebas'+''.join('&'+k+'=on' for k in vistas.split())))[1]
  def rpc(name,/,**args):
   msg=dict(jsonrpc='2.0',id=1,method='tools/call',params=dict(name=name,arguments=args))
   r=json.loads(sp.check_output(['curl','-sS','--unix-socket',d+'/mcp.sock','-H','Content-Type: application/json','-H','Authorization: Bearer '+llavero,'--data-binary','@-','http://localhost/mcp'],input=json.dumps(msg).encode()))['result']
   assert not r['isError'],r
   return json.loads(r['content'][0]['text'])
  def ficha(id):
   # La ficha entera, tal como está guardada: la copia de seguridad la lleva.
   head=sp.check_output([exe,'snapshot'],env=env).split(b'\n',1)[0]
   return next(c for c in json.loads(head)['contacts'] if c['id']==id)
  borrador=rpc('presupuesto',id=1,text='Web' ,qty=2,rate=21,price='10,05');assert (borrador['index'],borrador['numero'])==(0,'P-0001-001')
  rpc('tarea',id=1,date='2027-01-02',text='<script>')
  assert '24,32 €' in web('/p/1/0')
  assert 'Cliente'==ficha(1)['stage']
  assert '&lt;script&gt;' in web('/')
  first_task_id=rpc('agenda')[0]['id_seguimiento']
  assert web('/guardar','op=hecho&id=1&index=0')=='303'
  assert rpc('agenda')==[]
  p.terminate();p.wait();p=sp.Popen([exe,'serve'],cwd=d,env=env,stdout=sp.PIPE,stderr=sp.PIPE);ready()
  assert web('/f/1')=='303'
  # Con contraseña puesta, no se elige otra sin más ni se vincula otra aplicación sin código de recuperación.
  assert web('/acceso',f'action=crear&clave={clave}&clave2={clave}').endswith('401')
  old=codes[0]
  def perdido(user,codigo):
   pase=acceso.pase(puerta(user)('/acceso',dict(action='entrar',correo=user,clave=acceso.CLAVE)).text)
   return puerta(user)('/acceso',dict(action='replace',ticket=pase,code=codigo))
  def otro_movil(user,codigo):
   usado=[]
   r,nueva=acceso.vincular(puerta(user),perdido(user,codigo),lambda s:usado.append(otp(s)) or usado[0])
   return nueva,dentro(user,r,usado[0])
  assert web('/acceso','action=replace&code='+old).endswith('401')
  r=perdido('demo','no-es-uno');assert r.status==401 and not qr(r.text)
  nueva,codes=otro_movil('demo',old)
  assert nueva!=seed;seed=nueva
  r=perdido('demo',old);assert r.status==401 and not qr(r.text)
  assert 'Ejemplo' in web('/f/1')
  assert web('/guardar','op=producto&text=SEO&price=100&rate=10')=='303'
  assert rpc('catalogo')[0]['unit']==10000
  rpc('linea_catalogo',id=1,index=0,product=1,qty=2)
  rpc('condiciones',id=1,index=0,text='Validez de 15 días')
  end=(datetime.date.fromisoformat(today)+datetime.timedelta(days=15)).isoformat()
  assert web('/guardar','op=condiciones&id=1&index=0&text=Validez+de+15+d%C3%ADas&review_days=3&expires='+end)=='303'
  assert 'Válido hasta' in web('/p/1/0')
  assert '244,32 €' in web('/p/1/0')
  assert web('/guardar','op=producto&product=1&text=SEO&price=120&rate=10')=='303'
  assert '244,32 €' in web('/p/1/0')
  pdf=sp.check_output(['curl','-fsS','--unix-socket',d+'/web.sock','-H','Tailscale-User-Login: demo','-H','Cookie: '+sessions['demo'],'http://localhost/crm/pdf/1/0'])
  assert pdf.startswith(b'%PDF') and b'%%EOF' in pdf
  if os.getenv('EXAMPLE_PDF'):pathlib.Path(os.environ['EXAMPLE_PDF']).write_bytes(pdf)
  assert web('/guardar','op=estado&id=1&index=0&status=Enviado')=='303'
  invoice=f'op=invoice&key=P-0001-001&date={today}&value=F-01'
  assert web('/mando',invoice).endswith('400')
  assert len(rpc('agenda'))==1
  assert web('/guardar','op=quitar&id=1&index=0&row=1').endswith('400')
  assert web('/guardar','op=estado&id=1&index=0&status=Aceptado')=='303'
  assert rpc('agenda')==[]
  assert web('/mando',invoice)=='303'
  assert '24 % de 1.000,00 €' in web('/') and 'F-01' in web('/')
  assert web('/mando',invoice).endswith('400')
  assert web('/mando','op=undo&value=F-01&key=P-0001-001&confirm=yes')=='303'
  assert '0 % de 1.000,00 €' in web('/')
  assert web('/mando',invoice)=='303'
  payment='op=payment&key=P-0001-001&value=F-01&payment='
  assert 'Sin verificar' in web('/')
  assert web('/mando',payment+'Cobrada',origin='otro')=='403'
  assert web('/mando',payment+'Pendiente&due=2001-01-01').endswith('400')
  assert web('/mando',payment+'Cobrada')=='303'
  assert 'F-01 · 244,32 € · '+dicha(today)+' · Cobrada' in re.sub('<[^>]+>','',web('/'))
  marcada='Marcada como cobrada el '+dicha(today)
  assert all(marcada in re.sub('<[^>]+>','',web(p)) for p in('/','/cobros'))
  assert web('/mando',payment+'Pendiente&due='+today)=='303'
  assert not any('Marcada como cobrada' in web(p) for p in('/','/cobros'))
  assert 'P-0001-001' in web('/proyectos') and 'P-0001-001' in web('/contratos')
  move='key=P-0001-001&phase=1&rev=0&task=Preparar'
  assert web('/proyectos',move,origin='otro')=='403'
  assert web('/proyectos',move)=='303' and web('/proyectos',move).endswith('409')
  assert web('/proyectos','key=P-0001-001&rev=1&phase=3').endswith('409')
  assert web('/proyectos','key=P-0001-001&rev=1&toggle=0')=='303'
  assert web('/proyectos','key=P-0001-001&rev=2&phase=3')=='303'
  pay='key=P-0001-001&reference=F-01&rev=0&note=Test&op=pay&amount=20'
  assert web('/cobros',pay)=='303' and web('/cobros',pay).endswith('409')
  assert '224,32 €' in web('/cobros')
  assert '224,32 €' in web('/') and 'Preparar contrato' in web('/')
  assert web('/cobros',pay.replace('rev=0','rev=1')+'00').endswith('400')
  assert web('/mando',payment+'Cobrada').endswith('400')
  assert web('/cobros',pay.replace('rev=0','rev=1').replace('op=pay','op=correct'))=='303'
  draftpdf=sp.check_output(['curl','-s','--unix-socket',d+'/web.sock','-H','Tailscale-User-Login: demo','-H','Cookie: '+sessions['demo'],'http://localhost/crm/borrador/1/0'])
  assert draftpdf.startswith(b'%PDF')
  rpc('desde_catalogo',id=1,product=1,qty=1)
  assert '132,00 €' in web('/p/1/1')
  rpc('alta',name='Demo',email='demo@example.org')
  for text in ['<script>Consulta web</script>','Segunda consulta']:rpc('tarea',id=2,date=today,text=text)
  assert len(rpc('agenda'))==2 and len(rpc('buscar'))==2
  assert '&lt;script&gt;' in web('/f/2')
  assert 'Ejemplo' in web('/tablero')
  assert '244,32' in web('/informe')
  assert rpc('informe')['aceptado_centimos']==24432
  otro_movil(REP,rep_codes[0])
  assert web('/cobros',owner=REP)=='403'
  assert web('/cobros',pay,owner=REP)=='403'
  assert web('/borrador/1/0',owner=REP)=='403'
  assert web('/mando',payment+'Cobrada',owner=REP)=='403'
  assert 'Ejemplo' not in web('/',owner=REP)
  assert web('/f/1',owner=REP)=='404'
  assert web('/chat?id=1',owner=REP)=='404'
  assert web('/chat','id=1&q=test',owner=REP)=='404'
  assert web('/chat','id=1&q=test',origin='otro')=='403'
  assert web('/pdf/1/0',owner=REP)=='404'
  assert web('/guardar','op=fase&id=1&stage=Lead',owner=REP).endswith('400')
  assert web('/guardar','op=asignar&id=1&name=rep%40example.org')=='303'
  assert 'Ejemplo' in web('/f/1',owner=REP)
  assert web('/guardar','op=producto&text=AAA&price=100&rate=10',owner=REP).endswith('400')
  assert web('/guardar','op=contrato&id=1&index=0&text=Servicios+de+ejemplo')=='303'
  assert web('/guardar','op=fase&id=2&stage=Oportunidad')=='303'
  assert web('/guardar','op=hecho&id=2&index=0')=='303'
  assert len(rpc('agenda'))==1
  sig=ficha(1)['quotes'][0]['contract']['hash']
  sign='op=firmar&id=1&index=0&name=Ejemplo+Prueba&stage=acepto&status='
  assert web('/guardar',sign+'incorrecta').endswith('400')
  assert web('/guardar',sign+sig)=='303'
  assert web('/guardar',sign+sig).endswith('400')
  assert web('/guardar','op=contrato&id=1&index=0&text=cambio').endswith('400')
  base=['curl','-fsS','--unix-socket',d+'/web.sock','-H','Tailscale-User-Login: demo','-H','Origin: https://test','-H','Cookie: '+sessions['demo']]
  doc=sp.check_output(base+['http://localhost/crm/contrato/1/0'])
  assert doc.startswith(b'%PDF')
  if os.getenv('EXAMPLE_CONTRACT'):pathlib.Path(os.environ['EXAMPLE_CONTRACT']).write_bytes(doc)
  import email
  mail=email.message_from_bytes(sp.check_output(base+['http://localhost/crm/correo/1/0']))
  assert mail['To']=='a@b.es' and mail.get_payload(1).get_payload(decode=True).startswith(b'%PDF')
  sp.check_output(base+['-F','email=@-;filename=consulta.eml','http://localhost/crm/importar/1'],input=b'From: a@b.es\r\nSubject: Test\r\n\r\nConsulta de prueba')
  assert 'Consulta de prueba' in web('/f/1')
  assert web('/buzon',owner=REP)=='403'
  import socket
  import re,threading,urllib.parse
  def stub(name,reply):
   server=socket.socket(socket.AF_UNIX)
   server.bind(d+'/'+name+'.sock')
   server.listen()
   received=[]
   def run():
    with server,server.accept()[0] as conn:
     received.append(conn.makefile('rb').read())
     conn.sendall(reply)
   t=threading.Thread(target=run,daemon=True);t.start()
   return t,received
  # Los avisos del móvil son de cada persona, no de quien administra.
  assert 'phone-enable' in web('/ajustes/iphone',owner=REP)
  assert 'phone-enable' in web('/ajustes/iphone')
  def push(op,user='demo',origin='https://test',endpoint='https://web.push.apple.com/demo'):
   def enc(n):return base64.urlsafe_b64encode(bytes(n)).decode().rstrip('=')
   payload=json.dumps(dict(op=op,topics=[True,True,True],sub=dict(endpoint=endpoint,keys=dict(auth=enc(16),p256dh=enc(65)))))
   return sp.check_output(['curl','-sS','--unix-socket',d+'/web.sock','-H','Tailscale-User-Login: '+user,'-H','Origin: '+origin,'-H','Cookie: '+sessions[user],'-H','Content-Type: application/json','-w','%{http_code}','-d',payload,'http://localhost/crm/ajustes/iphone']).decode()
  assert push('save',user=REP,origin='otro')=='403' and push('save',origin='otro')=='403'
  assert push('save',endpoint='https://other.invalid/demo')=='400' and push('save',user=REP,endpoint='https://other.invalid/demo')=='400'
  repphone='https://fcm.googleapis.com/fcm/send/demo-de-la-comercial'
  assert push('save',user=REP,endpoint=repphone).endswith('200') and '"active":true' in push('status',user=REP,endpoint=repphone)
  assert '"active":false' in push('status',endpoint=repphone) and push('test',endpoint=repphone)=='400'
  assert push('remove',endpoint=repphone).endswith('200') and '"active":true' in push('status',user=REP,endpoint=repphone)
  assert push('remove',user=REP,endpoint=repphone).endswith('200') and '"active":false' in push('status',user=REP,endpoint=repphone)
  assert push('save').endswith('200') and '"active":true' in push('status')
  worker,received=stub('push',b'201')
  assert push('test').endswith('200')
  worker.join(2)
  assert json.loads(received[0])[1]=='test' and b'@' not in received[0]
  assert push('remove').endswith('200') and '"active":false' in push('status')
  assert web('/agentes',owner=REP)=='403'
  assert web('/agentes','op=save',owner=REP)=='403'
  assert web('/agentes','op=save',origin='otro')=='403'
  keybot='test-agent-'+os.urandom(8).hex()
  fields=dict(op='save',id=0,name='Mi agente',kind='compatible',url='https://ai.example.org/v1/chat/completions',secret=keybot,model='demo',job='informe',instructions='Resumen comercial',metrics='on',mode='webhook')
  def bot(**changes):return web('/agentes',urllib.parse.urlencode({**fields,**changes}))
  assert bot(job='presupuesto').endswith('400')
  assert bot()=='303'
  agents=web('/agentes')
  assert keybot not in agents and keybot.encode() not in pathlib.Path(d,'agents.enc').read_bytes()
  bid=re.search("id='bot-([0-9]+)'",agents)[1]
  assert bot(id=bid,revision=1,secret='',url='https://other.example.org/').endswith('400')
  def control(op,rev):return web('/agentes',f'id={bid}&revision={rev}&op={op}&confirm=yes')
  assert control('enable',1).endswith('400')
  one=control('rotate',1)
  token=re.search(r'<code>Bearer ([A-Za-z0-9_-]+)</code>',one)[1]
  assert token not in web('/agentes')
  assert control('enable',2)=='303'
  def hook(token,event):
   return sp.check_output(['curl','-s','--unix-socket',d+'/web.sock','-o','/dev/null','-w','%{http_code}','-H','Authorization: Bearer '+token,'-H','Idempotency-Key: '+event,'-d','evento ficticio','http://localhost/crm/hooks/'+bid]).decode()
  assert hook('f'*43,'a')=='401'
  worker,requests=stub('provider',json.dumps({'text':'Informe <script>'}).encode())
  assert hook(token,'uno')=='202'
  worker.join(2)
  assert len(requests)==1
  api,prompt=json.loads(requests[0])
  assert api['secret']==keybot and 'evento ficticio' in prompt and 'aceptado_centimos' in prompt
  assert 'a@b.es' not in prompt and 'Consulta de prueba' not in prompt and keybot not in prompt
  assert 'Informe &lt;script&gt;' in web('/agentes')
  assert hook(token,'uno')=='409' and hook(token,'dos')=='429'
  assert control('pause',3)=='303' and hook(token,'dos')=='401'
  assert bot(id=bid,revision=4,secret='',contacts='on',tasks='on',mode='interval',interval='15',job='tarea')=='303'
  assert control('enable',5)=='303' and 'Próxima ejecución' in web('/agentes')
  os.unlink(d+'/provider.sock')
  worker,requests=stub('provider',json.dumps({'text':json.dumps({'respuesta':'Tarea nueva','id':1,'texto':'Visitar','fecha':'2027-01-03'})}).encode())
  before=ficha(1)
  assert control('run',6)=='303'
  worker.join(2)
  assert 'a@b.es' in json.loads(requests[0])[1] and 'Consulta de prueba' not in json.loads(requests[0])[1]
  assert 'Programar tarea' in web('/agentes') and ficha(1)==before
  assert control('delete',6)=='303' and 'Mi agente' not in web('/agentes')
  assert web('/equipo-ia',owner=REP)=='403'
  # La clave de un proveedor se comprueba al guardarla y no se vuelve a enseñar.
  os.unlink(d+'/provider.sock')
  t,got=stub('provider',json.dumps({'models':['gpt-6-luna']}).encode())
  keyai='test-ai-'+os.urandom(8).hex()
  assert 'todavía no está conectado' in web('/chat')
  assert web('/ajustes/ia','p=openai&op=clave&clave='+keyai)=='303'
  t.join(2)
  assert json.loads(got[0])['probe']['secret']==keyai
  assert 'Contesta ahora' in web('/ajustes/ia') and keyai not in web('/ajustes/ia') and keyai.encode() not in pathlib.Path(d,'ia.enc').read_bytes()
  assert 'OpenAI' in web('/chat') and 'todavía no está conectado' not in web('/chat')
  # Con el gasto a cero no sale nada, y queda apuntado lo que no ha salido.
  assert web('/ajustes/control','limit=100&budget=0&rate=0.01')=='303'
  assert 'gasto máximo de IA' in web('/chat','id=1&q=Test') and '1 petición bloqueada hoy' in web('/ajustes/control')
  assert web('/ajustes/control','limit=100&budget=1&rate=0.01')=='303'
  # Lo que contesta el proveedor, y lo que le ha llegado.
  def answers(text):
   pathlib.Path(d,'provider.sock').unlink(missing_ok=True)
   return stub('provider',json.dumps({'text':text}).encode())
  def asked(got):
   api,prompt=json.loads(got[0]);assert api['secret']==keyai and api['model']=='gpt-6-luna'
   return prompt
  # Cada agente recibe lo que se le ha marcado y las fichas de su filtro. Nada más.
  staff=[]
  for title,hour,job,scope,modules in [('Cualificador','09:20','informe','leads','pipeline quotes'),('Comercial','09:30','presupuesto','leads','contacts pipeline quotes catalog'),('Seguimiento','09:40','tarea','follow','contacts pipeline tasks quotes'),('Cobros','09:50','informe','','receivables'),('Fidelización','10:20','tarea','clients','contacts pipeline tasks quotes catalog'),('Director comercial','10:30','informe','','metrics billing')]:
   bare={k:v for k,v in fields.items() if k!='metrics'}
   form=dict(bare,name=title,kind='central:empresa',url='',secret='',model='',job=job,scope=scope,mode='weekdays',hour=hour,**{m:'on' for m in modules.split()})
   assert web('/agentes',urllib.parse.urlencode(form))=='303'
   agent_id=re.search("id='bot-([0-9]+)'",web('/agentes'))[1]
   assert web('/agentes','op=enable&id='+agent_id+'&revision=1')=='303'
   assert 'Lunes a viernes · '+hour in web('/agentes')
   staff.append((agent_id,hour,title))
  for agent_id,hour,title in staff:
   assert title in web('/equipo-ia')
   sample='Resultado '+title
   reply=json.dumps(dict(id=0,respuesta=sample)) if title in ['Comercial','Seguimiento','Fidelización'] else sample
   t,got=answers(reply)
   assert web('/agentes','op=run&id='+agent_id+'&revision=2')=='303'
   t.join(3)
   data=json.loads(asked(got).split('Datos JSON:')[-1])
   if title=='Cobros':
    assert set(data)=={'fecha','cobros'} and data['cobros']['facturas'][0]['estado']=='Pendiente'
   if title=='Director comercial':assert set(data)=={'fecha','informe','facturacion'}
   if title=='Cualificador':assert 'contacto' not in data['fichas'][0]
   if title in ['Comercial','Cualificador','Seguimiento']:assert [c['id'] for c in data['fichas']]==[2]
   if title=='Fidelización':assert [c['id'] for c in data['fichas']]==[1]
   if title=='Comercial':assert 'correo' not in data['fichas'][0] and 'catalogo' in data
   if title in ['Seguimiento','Fidelización']:assert 'agenda' in data['fichas'][0] and 'correo' not in data['fichas'][0]
   for _ in range(20):
    if sample in web('/equipo-ia'):break
    time.sleep(.05)
   assert sample in web('/equipo-ia') and ficha(1)==before
  t,got=answers(json.dumps(dict(tipo='propuesta',respuesta='Ejemplo <script>',accion='tarea',id=1,fecha='2027-01-03',texto='Llamar a cliente')))
  before=ficha(1)
  assert web('/chat','id=1&q=Proponer')=='303'
  t.join(2)
  # El correo importado en la ficha no sale: aquí nadie ha autorizado que la IA lea el correo.
  sent=asked(got)
  assert '"actividad"' in sent and 'Consulta de prueba' not in sent and 'demo@example.org' not in sent
  assert 'Ejemplo &lt;script&gt;' in web('/chat?id=1') and 'Programar tarea' in web('/chat?id=1')
  assert 'Programar tarea' not in web('/chat?id=1',owner=REP)
  assert ficha(1)==before
  t,got=answers(json.dumps(dict(tipo='propuesta',respuesta='Correo',accion='correo',id=1,asunto='Asunto',texto='</textarea><script>')))
  assert web('/chat','id=1&q=Responder')=='303'
  t.join(2)
  assert 'Proponer' in asked(got)
  view=web('/chat?id=1')
  # Aún no hay ningún buzón: lo redactado se lee y se copia, y no hay botón que lo envíe.
  assert 'hace falta un buzón' in view and '&lt;/textarea&gt;&lt;script&gt;' in view and 'Revisar y enviar' not in view
  # Un archivo lo prepara el CRM: el modelo solo dice cuál, y la lista no le llega.
  t,got=answers(json.dumps(dict(tipo='exportar',datos='clientes',responsable='nadie',estado='Lead',query='tipo=facturas')))
  assert web('/chat','id=0&q=Un+Excel+con+los+leads+de+nadie')=='303'
  t.join(2)
  # No hay ninguno: se dice, y no se ofrece descargar un archivo vacío.
  view=web('/chat')
  assert '0 registros' in view and 'Sin responsable' in view and 'exportar/archivo' not in view
  t,got=answers(json.dumps(dict(tipo='exportar',datos='clientes',responsable='nadie',query='tipo=facturas')))
  assert web('/chat','id=0&q=Pues+todos+los+de+nadie')=='303'
  t.join(2)
  view=web('/chat')
  link=html.unescape(re.search("href='/crm(/datos/exportar/archivo[^']+)'",view)[1])
  assert link=='/datos/exportar/archivo?tipo=clientes&quien=nadie&formato=xlsx' and '1 registro<' in view
  t,got=answers(json.dumps(dict(tipo='exportar',datos='clientes',responsable='Fulano')))
  assert web('/chat','id=0&q=Los+de+Fulano')=='303'
  t.join(2)
  assert 'Volver a este archivo' in web('/chat') and "exportar?tipo=clientes&amp;quien=nadie'" in web('/chat')
  assert 'nadie' in asked(got) and 'a nombre de «Fulano»' in web('/chat') and 'exportar/archivo' not in web('/chat')
  assert "name=estado" in web('/datos/exportar?tipo=clientes')
  assert web('/chat','id=0&clear=yes')=='303'
  assert web('/chat','id=1&clear=yes')=='303'
  assert 'hace falta un buzón' not in web('/chat?id=1')
  # Sin nadie al otro lado se dice, y el proveedor queda en pausa hasta que se le quita.
  assert 'no responde' in web('/chat','id=1&q=Test') and 'No responde' in web('/ajustes/ia')
  assert web('/ajustes/ia','p=openai&op=reanudar')=='303' and 'Contesta ahora' in web('/ajustes/ia')
  assert ficha(1)==before
  # Lo que llega lo lee la IA, y su propuesta espera a que alguien la confirme.
  sys.path.insert(0,os.path.join(os.path.dirname(os.path.abspath(__file__)),'tests/correo'))
  from revision import Revision,Ia,Sesion
  aqui=Sesion(d,exe,'https://test','demo',sessions['demo'],env)
  ia=Ia(aqui,lambda pide:correo.dice(pide))
  correo=Revision(aqui,'hola@empresa.example',ia=ia)
  correo.llega('a@b.es','Texto',asunto='Prueba',resumen='Resumen')
  suggestion=dict(nombre='Ana Prado',empresa='Delta',telefono='123456789',prioridad='alta',faltan='Plazo',seguimiento='Llamar a Ana',asunto='Propuesta',respuesta='Hola Ana </textarea><script>')
  for cat in ['lead','spam','administracion','revisar','cliente','lead']:
   sender='new0@example.org' if cat=='lead' else f'otro-{cat}@example.org'
   correo.llega(sender,'Presupuesto de Ana Prado de Delta',categoria=cat,resumen='Ejemplo <script>',intencion='interesado' if cat=='lead' else 'otro',propuesta=suggestion)
  assert 'Ejemplo &lt;script&gt;' in web('/revisar') and 'Ejemplo <script>' not in web('/revisar')
  assert len(rpc('buscar',q='otro-'))==0
  one,=rpc('buscar',q='new0@example.org')
  assert one['fase']=='Lead'
  page=web('/buzon')
  assert "title='Categoría sugerida: sin confirmar'>Spam</i>" in page and 'otro-spam@example.org' in page and 'Ejemplo <script>' not in page
  cid=one['id']
  hoja=f'/f/{cid}'
  assert 'Prioridad Alta' in web('/revisar') and 'Prioridad Alta' not in web('/revisar',owner=REP)
  assert 'Hola Ana &lt;/textarea&gt;&lt;script&gt;' in web(hoja) and '123456789' not in web(hoja)
  first,second=[p['number'] for p in ficha(cid)['proposals']]
  action=f'id={cid}&index={first}&op='
  assert web('/guardar',action+'descartar_ia',owner=REP).endswith('400')
  assert web('/guardar',action+'descartar_ia',origin='otro')=='403'
  assert web('/guardar',action+'datos_ia&name=Ana&company=Delta&phone=111')=='303'
  assert ficha(cid)['company']=='Delta' and ficha(cid)['phone']==''
  assert web('/guardar',action+'datos_ia&name=XYZ').endswith('400')
  assert web('/guardar',action+'tarea_ia&date=2027-01-05&text=Visita')=='303'
  assert web('/guardar',action+'tarea_ia&date=2027-01-05&text=Visita').endswith('400')
  assert len(ficha(cid)['tasks'])==1
  assert web('/guardar',f'id={cid}&index={second}&op=descartar_ia')=='303'
  escrito=web(f'/buzon/redactar?ct={cid}&propuesta={first}')
  # Se contesta en su conversación, con lo que propone la IA como texto y nunca como HTML.
  assert "value='Re: Consulta'" in escrito and 'Hola Ana &amp;lt;/textarea&amp;gt;&amp;lt;script&amp;gt;' in escrito and 'Hola Ana </textarea>' not in escrito
  assert web('/guardar',action+'descartar_ia')=='303' and not ficha(cid)['proposals']
  ia.cierra();correo.cierra()
  path='/ajustes/mcp'
  assert 'Integraciones MCP' in web('/ajustes')
  assert web(path,owner=REP)=='403'
  create='op=create&label=Claude&metrics=on'
  assert web(path,create,owner=REP)=='403' and web(path,create,origin='otro')=='403'
  def remote(token,method='tools/list',params=None,origin='',url='/mcp',notification=False):
   req=dict(method=method,jsonrpc='2.0',params=params or {})
   if not notification:req['id']=1
   args=['curl','-sS','--unix-socket',d+'/mcp.sock','-H','Content-Type: application/json','-w','%{http_code}','--data-binary',json.dumps(req),'http://localhost'+url]
   if origin:args+=['-H','Origin: '+origin]
   if token:args+=['-H','Authorization: Bearer '+token]
   raw=sp.check_output(args).decode()
   assert not token or token not in raw
   return raw[:-3],int(raw[-3:])
  def issue(form):
   head,html=fetch(path,form)
   assert 'no-store' in head
   token=re.search("value='(pul_[A-Za-z0-9_-]+)'",html)[1]
   panel=web(path)
   assert token not in panel and token.encode() not in pathlib.Path(d,'access.redb').read_bytes()
   panel=panel.split('<h2>'+(re.search('label=([^&]+)',form) or [0,'Claude'])[1]+'</h2>',1)[1]
   return token,re.search("name=id value='([A-Za-z0-9_-]+)'",panel)[1]
  assert remote('')[1]==401
  key,ref=issue(create)
  assert remote(key,origin='https://invalid.example')[1]==403
  assert remote(key,url='/crm')[1]==404
  assert remote(key,'notifications/initialized',notification=True)==('',202)
  assert json.loads(remote(key,'initialize',dict(protocolVersion='2025-06-18'))[0])['result']['protocolVersion']=='2025-06-18'
  assert [t['name'] for t in json.loads(remote(key)[0])['result']['tools']]==['informe']
  def raw_use(k,name,**args):
   raw,status=remote(k,'tools/call',dict(name=name,arguments=args))
   assert status==200
   return json.loads(raw)
  def use(k,name,**args):
   response=raw_use(k,name,**args)
   result=response.get('result',{})
   if result.get('isError') and result['content'][0]['text'].startswith('Operación pendiente.'):
    assert name in ('ejecutar_agente','mover_proyecto','cancelar_seguimiento')
    assert raw_use(k,name,**args)==response
    tickets=re.findall(r"name=id value='([^']+)'><p>Si la autorizas",web(path))
    assert len(tickets)==1,tickets
    assert web(path,'op=deny_once&id='+tickets[0])=='303'
    assert raw_use(k,name,**args)==response
    replacement=re.findall(r"name=id value='([^']+)'><p>Si la autorizas",web(path))
    assert len(replacement)==1 and tickets!=replacement
    assert web(path,'op=allow_once&id='+replacement[0])=='303'
    response=raw_use(k,name,**args)
    assert replacement[0] not in web(path)
   return response
  assert not use(key,'informe')['result']['isError']
  for name in ['ficha','alta','nota','enviar','contrato']:
   assert 'error' in use(key,name,id=1)
  assert 'error' in use(key,'listar_agentes')
  assert 'error' in use(key,'listar_proyectos')
  assert web(path,'op=save&project_edit=on&id='+ref).endswith('400')
  assert web(path,'op=save&projects=on&id='+ref)=='303'
  project=json.loads(use(key,'listar_proyectos')['result']['content'][0]['text'])['proyectos'][0]
  assert 'error' in use(key,'mover_proyecto',id=project['id'],revision=project['revision'],columna=2)
  assert web(path,'op=save&projects=on&project_edit=on&id='+ref)=='303'
  assert not use(key,'mover_proyecto',id=project['id'],revision=project['revision'],columna=2)['result']['isError']
  assert use(key,'mover_proyecto',id=project['id'],revision=project['revision'],columna=2)['result']['isError']
  assert not use(key,'agregar_tarea_proyecto',id=project['id'],revision=project['revision']+1,texto='Una revisión')['result']['isError']
  assert web(path,'op=save&run_agents=on&id='+ref).endswith('400')
  assert web(path,'op=save&agents=on&id='+ref)=='303'
  def answer(name,**args):
   result=use(key,name,**args)['result']
   assert not result['isError'],result
   return json.loads(result['content'][0]['text'])
  extra={'listar_seguimientos','listar_vencimientos','listar_cobros'}
  scopes='metrics contacts projects project_edit tasks products quotes finance agents results create run_agents follow draft history payments'.split()
  assert web(path,'op=save&id='+ref+''.join('&'+k+'=on' for k in scopes))=='303'
  catalog=json.loads(remote(key)[0])['result']['tools']
  assert len({t['name'] for t in catalog})==25 and sum(t['annotations']['readOnlyHint'] for t in catalog)==14
  assert any(q['caducidad']==end and q['revision_dias']==3 for q in answer('presupuestos'))
  from urllib.parse import urlencode
  assert web('/guardar',urlencode(dict(op='tarea',id=1,date=today,tipo='Reunión',hora='14:00',duracion='50',aviso='30',lugar='Sala <A>',text='Probar reunión')))== '303'
  meeting=next(row for row in answer('agenda') if row['texto']=='Probar reunión')
  assert meeting['duracion_minutos']==50 and meeting['aviso_programado'][11:16]=='13:30'
  assert 'Sala &lt;A&gt;' in web('/f/1') and 'Reprogramar o cancelar' in web('/f/1')
  uid=meeting['id_seguimiento']
  idx=len(ficha(1)['tasks'])-1
  activity_base=dict(id=1,index=idx,reference=uid)
  assert web('/guardar',urlencode(dict(**activity_base,op='reprogramar',date=today,tipo='Llamada',hora='16:00',aviso='ninguno')))== '303'
  def activity():return next(r for r in answer('listar_seguimientos')['registros'] if r['id_seguimiento']==uid)
  assert activity()['tipo']=='Llamada' and activity()['hora']=='16:00' and activity()['aviso_programado'] is None
  assert web('/guardar',urlencode(dict(**activity_base,op='cancelar_actividad',status='confirmar')))== '303'
  assert activity()['cancelado'] and not activity()['completado'] and all(row['id_seguimiento']!=uid for row in answer('agenda'))
  move_tool,stop_tool='reprogramar_seguimiento','cancelar_seguimiento'
  for action in (move_tool,stop_tool):assert 'error' in use(key,action)
  assert web(path,'op=save&id='+ref+'&reschedule=on&cancel_task=on'+''.join('&'+k+'=on' for k in scopes))=='303'
  expanded=json.loads(remote(key)[0])['result']['tools']
  assert len({t['name'] for t in expanded})==27
  assert all(t['annotations']['destructiveHint'] and not t['annotations']['readOnlyHint'] for t in expanded if t['name'] in (move_tool,stop_tool))
  rpc('tarea',id=1,date=today,text='Cambiar por MCP')
  new_item=next(t for t in answer('agenda') if t['texto']=='Cambiar por MCP')
  ident=dict(id_contacto=1,id_seguimiento=new_item['id_seguimiento'],revision=new_item['revision'])
  new_time=dict(**ident,fecha=today,hora='11:30',tipo='Llamada',duracion='30',ubicacion='',aviso='ninguno')
  assert web(path,'op=save&history=on&reschedule=on&id='+ref)=='303'
  assert 'error' in use(key,stop_tool,**ident,confirmar=True)
  for wrong in [dict(id_contacto=2),dict(id_seguimiento=uid),dict(revision=100),dict(hora='26:00'),dict(index=1)]:
   assert use(key,move_tool,**{**new_time,**wrong})['result']['isError']
  assert answer(move_tool,**new_time)['id_seguimiento']==ident['id_seguimiento']
  assert use(key,move_tool,**new_time)['result']['isError']
  def moved_task():return next(t for t in answer('listar_seguimientos')['registros'] if t['id_seguimiento']==ident['id_seguimiento'])
  assert moved_task()['revision']==1 and moved_task()['hora']=='11:30' and moved_task()['aviso_programado'] is None
  assert web(path,'op=save&history=on&cancel_task=on&id='+ref)=='303'
  assert 'error' in use(key,move_tool,**new_time)
  assert use(key,stop_tool,**ident,confirmar=True)['result']['isError']
  ident['revision']=1
  for bad in [{},{'confirmar':False},{'confirmar':'true'}]:assert use(key,stop_tool,**ident,**bad)['result']['isError']
  assert answer(stop_tool,**ident,confirmar=True)['resultado']=='Guardado'
  assert moved_task()['cancelado'] and not moved_task()['completado'] and moved_task()['revision']==2
  assert use(key,stop_tool,**ident,confirmar=True)['result']['isError']
  assert web(path,'op=save&finance=on&tasks=on&id='+ref)=='303'
  for name in extra:assert 'error' in use(key,name)
  assert web(path,'op=save&history=on&payments=on&tasks=on&id='+ref)=='303'
  tools=json.loads(remote(key)[0])['result']['tools']
  assert {t['name'] for t in tools}==extra|{'agenda'}
  assert all(t['annotations']['readOnlyHint'] for t in tools)
  assert 'error' in use(key,'tarea')
  items=answer('listar_seguimientos')['registros']
  ids={t['id_seguimiento']:t for t in items}
  assert len(ids)==len(items) and ids[first_task_id]['completado']
  assert sum(t['id_contacto']==1 for t in items)>=2
  for t in answer('agenda'):
   assert not ids[t['id_seguimiento']]['completado'] and ids[t['id_seguimiento']]['id_contacto']==t['id']
  assert answer('listar_seguimientos',limite=1,inicio=1)['registros']==items[1:2]
  assert use(key,'listar_seguimientos',desde='mal')['result']['isError']
  bill=answer('listar_vencimientos',desde=today,hasta=today)['registros'][0]
  assert bill['referencia']=='F-01' and bill['saldo_centimos']==24432 and bill['cobrado_centimos']==0
  moves=answer('listar_cobros')['registros']
  assert [m['importe_centimos'] for m in moves]==[2000,-2000]
  assert len({m['id_cobro'] for m in moves})==2
  assert all(m['id_factura']==bill['id_factura'] and 'note' not in m and 'by' not in m for m in moves)
  assert web(path,'op=save&agents=on&id='+ref)=='303'
  data=answer('listar_agentes')['agentes']
  assert len(data)==7 and all(isinstance(a['id'],str) for a in data)
  assert 'Resultado ' not in str(data) and 'secret' not in str(data)
  aid=staff[0][0]
  assert 'error' in use(key,'ejecutar_agente',id=aid)
  assert 'error' in use(key,'resultado_agente',id=aid)
  state=answer('estado_agente',id=aid)
  assert state['historial'][0]['estado']=='Completado' and 'Resultado ' not in str(state)
  assert web(path,'op=save&agents=on&results=on&run_agents=on&id='+ref)=='303'
  assert answer('resultado_agente',id=aid)['resultado']=='Resultado '+staff[0][2]
  assert use(key,'ejecutar_agente',id=aid)['result']['isError']
  assert use(key,'ejecutar_agente',id='recepcionista')['result']['isError']
  assert 'clasificaciones_ultimas_24h' in answer('resultado_agente',id='recepcionista')['resultado']
  assert bot(kind='central:openai',url='',model='',secret='',name='MCP Demo',mode='daily',hour='09:25')=='303'
  testid=re.search("id='bot-([0-9]+)'",web('/agentes'))[1]
  assert use(key,'ejecutar_agente',id=testid)['result']['isError']
  assert web('/agentes','op=enable&id='+testid+'&revision=1')=='303'
  worker,got=answers('Informe privado de ejemplo')
  assert answer('ejecutar_agente',id=testid)['id']==testid
  worker.join(3)
  for _ in range(25):
   if answer('resultado_agente',id=testid)['resultado']=='Informe privado de ejemplo':break
   time.sleep(.05)
  else:raise AssertionError('MCP no ejecutó la tarea')
  assert use(key,'ejecutar_agente',id=testid)['result']['isError']
  assert 'Informe privado de ejemplo' not in web(path)
  assert web(path,'op=save&contacts=on&id='+ref)=='303'
  assert 'error' in use(key,'informe')
  card=json.loads(use(key,'ficha',id=1)['result']['content'][0]['text'])
  assert card['email']=='a@b.es' and not {'history','quotes','tasks','proposals'}.intersection(card)
  new,ref=issue('op=rotate&confirm=on&id='+ref)
  assert remote(key)[1]==401 and remote(new)[1]==200
  assert web(path,'op=save&follow=on&id='+ref)=='303'
  assert not use(new,'nota',id=1,text='Nota de prueba MCP')['result']['isError']
  assert 'error' in use(new,'enviar',id=1)
  assert web(path,'op=revoke&confirm=on&id='+ref)=='303'
  assert remote(new)[1]==401 and 'Revocada' in web(path)
  assert key not in web(path) and new not in web(path)
  assert 'P-0001-001' in web('/documentos?stage=signed')
  assert 'P-0001-001' in web('/documentos?q=F-01&stage=balance')
  assert 'P-0001-001' not in web('/documentos?q=F-01',owner=REP)
  assert 'F-01' not in web('/documentos',owner=REP)
  assert web('/guardar','op=estado&id=1&index=1&status=Enviado')=='303'
  assert web('/guardar','op=estado&id=1&index=1&status=Aceptado')=='303'
  assert web('/guardar','op=contrato&id=1&index=1&text=VersionA')=='303'
  def invite():
   h=ficha(1)['quotes'][1]['contract']['hash']
   action='op=issue&hash='+h
   assert web('/invitar/1/1',action,owner=REP)=='403'
   assert web('/invitar/1/1',action,origin='otro')=='403'
   response=web('/invitar/1/1',action)
   code=re.search('<code>([^<]+)</code>',response)[1]
   assert code not in web('/p/1/1') and code not in json.dumps(ficha(1))
   return code,h
  def public(data,origin='https://mcp.example.org'):
   return sp.check_output(['curl','-sS','--unix-socket',d+'/mcp.sock','-H','Origin: '+origin,'-w','%{http_code}','--data-binary','@-','http://localhost/firma'],input=data.encode()).decode()
  code,h=invite()
  assert public('op=view&code='+code,'https://otro').endswith('403')
  assert web('/invitar/1/1','op=revoke&hash='+h)=='303'
  assert public('op=view&code='+code).endswith('410')
  code,h=invite()
  assert web('/guardar','op=contrato&id=1&index=1&text=VersionB%3Cscript%3E')=='303'
  assert 'VersionA' in web('/p/1/1') and public('op=view&code='+code).endswith('410')
  assert web('/guardar','op=contrato&id=1&index=1&text=Reemplazo&status='+h).endswith('400')
  code,h=invite()
  preview=public('op=view&code='+code)
  assert 'VersionB&lt;script&gt;' in preview and 'VersionA' not in preview and code not in preview
  confirm='op=sign&name=Prueba+Demo&code='+re.search("name=code value='([^']+)'",preview)[1]
  assert public(confirm).endswith('400')
  assert 'Aceptación registrada' in public(confirm+'&consent=yes')
  # Un segundo toque enseña el mismo justificante; el código ya no abre nada.
  assert 'Aceptación registrada' in public(confirm+'&consent=yes') and public('op=view&code='+code).endswith('410')
  assert 'Aceptación remota' in web('/contratos')
  assert 'Revisar facturación · 132,00 €' in web('/') and 'Recoger firma' not in web('/')
  board='/proyectos'
  assert web(board,'op=create&title=Mal&due=2026-03-01&start=2026-04-01').endswith('400')
  head,_=fetch(board,'op=create&title=Interno&priority=3&tag=demo&due=2026-12-24')
  k=re.search('open=(K-[a-f0-9]+)',head)[1]
  assert k in web(board+'?filter=urgent') and k not in web(board,owner=REP)
  assert k in web(board+'?view=calendar&month=2026-12') and k in web(board+'?view=gantt&month=2026-12')
  def edit(rev,op,who='demo'):return web(board,f'key={k}&rev={rev}&op='+op,owner=who)
  assert edit(1,'move&phase=1',REP)=='403'
  assert edit(1,'task&task=Entrega')=='303'
  assert edit(2,'task&task=Parte&parent=0')=='303'
  assert edit(3,'task&toggle=0').endswith('409')
  assert edit(3,'task&toggle=1')=='303' and edit(4,'task&toggle=0')=='303'
  assert edit(5,'move&phase=3')=='303' and edit(6,'task&toggle=1')=='303'
  assert edit(7,'move&phase=3').endswith('409')
  assert edit(7,'cost&rate=30&budget=200')=='303'
  assert edit(8,'time&minutes=90')=='303'
  assert '155,00 €' in web(board+'?open='+k)
  assert edit(9,'link&text=enlace&url=javascript:alert(1)').endswith('400')
  assert edit(9,'comment&text=%3Cscript%3E')=='303'
  assert '&lt;script&gt;' in web(board+'?open='+k)
  cols='op=columns&labels=Ideas%0AProceso%0ARevision%0AFinal'
  assert web(board,cols,owner=REP)=='403'
  assert web(board,cols+'%0ACliente')=='303'
  assert edit(10,'move&phase=4')=='303'
  assert web(board,cols).endswith('400')
  assert edit(11,'archive')=='303' and k in web(board+'?view=archive') and k not in web(board)
  assert edit(12,'restore')=='303'
  def attach(content):
   return sp.check_output(base[:1]+['-sS']+base[2:]+['-w','%{http_code}','-F','file=@-;filename=Contrato.pdf','http://localhost/crm/proyectos/'+k+'/adjuntar/13'],input=content)
  assert attach(b'no es un PDF').endswith(b'400')
  assert attach(doc).endswith(b'303')
  fileurl=re.search("href='(/crm/proyectos/[^']+/archivo/[^']+)'",web(board+'?open='+k))[1]
  assert sp.check_output(base+['http://localhost'+fileurl])==doc
  assert web(fileurl[4:],owner=REP)=='403'
  assert attach(doc).endswith(b'409')
  fiscal='/facturas/P-0001-002'
  assert web(fiscal,owner=REP)=='403' and web('/facturas.csv',owner=REP)=='403'
  assert 'Completa tu nombre fiscal' in web(fiscal)
  assert web('/ajustes/empresa','name=Demo&legal=Demo&tax=12345678Z&address=Calle+Demo&site=&sender=')=='303'
  def revision():return re.search("name=rev value='([a-f0-9]+)'",web(fiscal))[1]
  draft=f'op=draft&rev={revision()}&name=Cliente&tax=12345678Z&address=Calle+Uno&operation={today}&withheld=18'
  assert web(fiscal,draft,origin='otro')=='403'
  assert web(fiscal,draft)=='303' and web(fiscal,draft).endswith('400')
  assert '114,00 €' in web(fiscal)
  assert 'MenuAplicacionFacturacion' in web(fiscal)
  draftpdf=sp.check_output(['curl','-fsS','--unix-socket',d+'/web.sock','-H','Tailscale-User-Login: demo','-H','Cookie: '+sessions['demo'],'http://localhost/crm/borrador/1/1'])
  assert draftpdf.startswith(b'%PDF') and b'%%EOF' in draftpdf
  reg=f'op=register&rev={revision()}&reference=F-02&date={today}&due={today}&amount=114&confirm=yes'
  assert web(fiscal,reg.replace('114&','115&')).endswith('400')
  assert web(fiscal,reg.replace('F-02','f-01')).endswith('400')
  assert web(fiscal,reg)=='303' and web(fiscal,reg).endswith('400')
  assert web('/mando','op=undo&value=F-02&key=P-0001-002&confirm=yes').endswith('400')
  def credit():return f'op=credit&rev={revision()}&reference=R-01&reason=Abono&amount=114&date={today}&confirm=yes'
  stale=credit()
  pay='key=P-0001-002&reference=F-02&rev=0&amount=30&note=Prueba&op=pay'
  assert web('/cobros',pay)=='303' and 'Saldo 84,00 €' in web(fiscal)
  assert web(fiscal,stale).endswith('400') and 'value=credit' not in web(fiscal)
  assert web('/cobros',pay.replace('rev=0','rev=1').replace('op=pay','op=correct'))=='303'
  assert web(fiscal,credit())=='303' and 'Saldo 0,00 €' in web(fiscal)
  assert web('/cobros',pay.replace('rev=0','rev=2')).endswith('409')
  assert '"R-01"' in web('/facturas.csv') and ';-132,00;-18,00;-114,00;' in web('/facturas.csv')
  backup=sp.check_output([exe,'snapshot'],env=env)
  head,*trail=backup.split(b'\n')
  head=json.loads(head)
  # Detrás del registro van las líneas del correo (cuentas, mensajes, salida y ajustes).
  letters=sum(head['mail'].values())
  assert head['version']==1 and letters>0 and head['audit']==len(trail)-letters>3 and len(head['org']['users'])==3
  def restored(data):
   with tempfile.TemporaryDirectory() as fresh:
    done=sp.run([exe,'restore'],input=data,cwd=fresh,stdout=sp.PIPE,stderr=sp.PIPE)
    assert done.returncode==0 or not os.listdir(fresh)
    return done.returncode==0
  assert restored(backup)
  assert not restored(backup.replace(b'"actor":"demo"',b'"actor":"otro"',1))
  assert not restored(backup.rsplit(b'\n',1)[0]) and not restored(backup+b'\n{}')
  assert not restored(backup.replace(b'"version":1',b'"version":2',1))
  def upload_invoice(kind,content,verified='yes'):
   return sp.check_output(base[:1]+['-sS']+base[2:]+['-w','%{http_code}','-F','rev='+revision(),'-F','file=@-;filename=Ejemplo.pdf','-F','verified='+verified,'http://localhost/crm'+fiscal+'/pdf/'+kind],input=content)
  assert upload_invoice('factura',b'no pdf').endswith(b'400')
  assert upload_invoice('factura',draftpdf,'no').endswith(b'400')
  assert upload_invoice('factura',draftpdf).endswith(b'303')
  assert upload_invoice('factura',pdf).endswith(b'409')
  assert upload_invoice('abono',draftpdf).endswith(b'409')
  assert upload_invoice('abono',pdf).endswith(b'303')
  for kind,content in [('factura',draftpdf),('abono',pdf)]:
   url=fiscal+'/pdf/'+kind
   assert web(url,owner=REP)=='403'
   assert sp.check_output(base+['http://localhost/crm'+url])==content
  rep_id=numero(REP)
  assert REP in web(team+'/'+rep_id) and 'Comercial' in web(team+'/'+rep_id)
  assert web(team,'op=suspender&id='+rep_id)=='303'
  assert web('/',owner=REP).endswith('403')
  snap=sp.check_output([exe,'snapshot'],env=env)
  claves=[keybot.encode(),keyai.encode()]
  assert not any(k in snap for k in claves)
  head=json.loads(snap.split(b'\n',1)[0])
  # La cabecera, los dos PDF, el registro y el correo.
  assert len(snap.splitlines())==3+head['audit']+sum(head['mail'].values())
  assert restored(snap) and not restored(snap[:-16])
  assert web('/salir','logout=1')=='303'
  assert web('/f/1')=='303'
  for _ in range(6):result=web('/acceso','action=entrar&correo=demo&clave=no+es+esta')
  assert result.endswith('429')
  assert web('/acceso',f'action=entrar&correo=demo&clave={clave}').endswith('429')
  p.terminate()
  stdout,stderr=p.communicate(timeout=5)
  assert not any(k in stdout+stderr for k in claves)
  print('OK')
 finally:p.terminate();p.wait()
