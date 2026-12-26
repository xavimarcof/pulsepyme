"""Bloque 1 · Roles predefinidos.

Para cada persona de la empresa ficticia (una por rol, más el rol a medida y una con
el rol «Personalizado» vacío) se comprueba que abre las pantallas que su rol concede
y solo esas, que el menú no enseña módulos sin acceso y que las operaciones de
escritura representativas se aceptan o se rechazan. Lo esperado se calcula con las
plantillas y la tabla de rutas de `src/perms.rs`.
"""
from marco import *

# (título, ruta, permisos adicionales que exige la página además de la regla de la ruta)
PANTALLAS = [
    ("Inicio", "", None),
    ("Mi cuenta", "/cuenta", None),
    ("Agenda", "/agenda", None),
    ("Por revisar", "/revisar", None),
    ("Contactos", "/contactos", None),
    ("Tablero comercial", "/tablero", None),
    ("Presupuestos", "/documentos", None),
    ("Contratos", "/contratos", None),
    ("Catálogo y tarifas", "/catalogo", None),
    ("Proyectos", "/proyectos", None),
    ("Facturación y cobros", "/cobros", None),
    ("Histórico de facturas", "/historico", None),
    ("Ficha fiscal de una factura", "/facturas/P-0002-001", None),
    ("Exportación de facturas (CSV)", "/facturas.csv", None),
    ("Borrador de factura en PDF", "/borrador/2/0", None),
    ("Informe comercial", "/informe", None),
    ("Asistente", "/chat", None),
    ("Equipo de IA", "/equipo-ia", None),
    ("Agentes", "/agentes", None),
    ("Buzón", "/buzon", None),
    ("Datos", "/datos", None),
    ("Importar datos", "/datos/importar", None),
    ("Exportar datos", "/datos/exportar", None),
    ("Descarga de clientes (CSV)", "/datos/exportar/archivo?tipo=clientes&formato=csv", ("any", [("contactos", "exportar"), ("leads", "exportar")])),
    ("Centro de mando", "/mando", None),
    ("Ajustes", "/ajustes", None),
    ("Ajustes · Empresa", "/ajustes/empresa", None),
    ("Ajustes · Objetivo mensual", "/ajustes/objetivo", ("all", [("mando", "configurar")])),
    ("Ajustes · Automatizaciones", "/ajustes/automatizaciones", None),
    ("Ajustes · Control de agentes", "/ajustes/control", None),
    ("Ajustes · Correo", "/ajustes/correo", None),
    ("Ajustes · Conectores (MCP)", "/ajustes/mcp", None),
    ("Equipo · Usuarios", "/ajustes/equipo", None),
    ("Equipo · Ficha de un usuario", "/ajustes/equipo/usuarios/{ana}", ("all", [("usuarios", "ver")])),
    ("Equipo · Asistente de alta", "/ajustes/equipo/usuarios/nuevo", ("all", [("usuarios", "crear")])),
    ("Equipo · Roles", "/ajustes/equipo/roles", ("all", [("roles", "ver")])),
    ("Equipo · Matriz de un rol", "/ajustes/equipo/roles/comercial", ("all", [("roles", "ver")])),
    ("Equipo · Departamentos y equipos", "/ajustes/equipo/grupos", ("all", [("equipos", "ver")])),
    ("Equipo · Seguridad", "/ajustes/equipo/seguridad", ("all", [("seguridad", "ver")])),
    ("Equipo · Registro de actividad", "/ajustes/equipo/registro", ("all", [("auditoria", "ver")])),
]
# Entradas del menú lateral (src/ui.rs): solo deben aparecer las que la persona puede abrir.
MENU = [
    "/crm", "/crm/agenda", "/crm/revisar", "/crm/contactos", "/crm/tablero", "/crm/documentos", "/crm/contratos", "/crm/catalogo",
    "/crm/proyectos", "/crm/cobros", "/crm/informe", "/crm/chat", "/crm/equipo-ia", "/crm/agentes", "/crm/buzon",
    "/crm/ajustes/empresa", "/crm/ajustes/equipo", "/crm/ajustes/automatizaciones", "/crm/ajustes/control", "/crm/datos", "/crm/ajustes",
]


def celdas_de(k, rol):
    """Celdas efectivas del rol de una persona de la plantilla."""
    if rol.startswith("@"):
        # «Comercial sin importes» (demo.py): Comercial sin importes ni exportación y con
        # los presupuestos en solo lectura.
        base = {(m, a): v for (m, a), v in k.plantillas["comercial"].items() if a not in ("importes", "exportar") and not (m == "presupuestos" and a != "ver")}
        return k.normalizar(base)
    return k.rol(rol)


def ejecutar(b):
    k = Catalogo()
    with Empresa() as c:
        ana = c.como("ana")
        # Una persona con el rol «Personalizado» sin celdas: no debe poder abrir ningún módulo.
        r = ana.post(US, dict(op="crear", login=f"pedro.vacio@{D}", nombre="Pedro", apellidos="Vacío", cargo="Sin permisos", rol="personalizado", modo="activar"))
        b.estado("La propietaria da de alta a una persona con el rol «Personalizado» vacío", r, 303)
        c.alta_2fa(f"pedro.vacio@{D}")
        personas = [(f[0], f"{f[1]} {f[2]}", f[4], login(f[0])) for f in EQUIPO] + [("pedro", "Pedro Vacío", "personalizado", f"pedro.vacio@{D}")]
        propias = {"carlos": 1, "laura": 2, "oscar": 10}  # ficha en fase Cliente u Oportunidad de cada comercial
        for clave, nombre, rol, quien in personas:
            celdas = celdas_de(k, rol)
            perfil = ("rol a medida «Comercial sin importes»" if rol.startswith("@") else "rol «" + k.nombres[rol] + "»")
            quien_es = f"{nombre} ({perfil})"
            cli = c.como(quien)
            puede = lambda m, a: celdas.get((m, a), 0) > 0
            todo = lambda m, a: celdas.get((m, a), 0) == 5

            # ── pantallas ──
            abiertas = denegadas = 0
            for titulo, ruta, fino in PANTALLAS:
                ruta = ruta.replace("{ana}", str(c.ids["ana"]))
                regla = k.exige(False, ruta.split("?")[0])
                debe = k.cumple(regla, celdas) and (fino is None or k.cumple(fino, celdas))
                r = cli.get(ruta)
                if debe:
                    abiertas += 1
                    b.ok(f"{quien_es} abre «{titulo}»", r.status in (200, 303), f"GET {ruta or '/crm'} → {r.status} (su rol lo concede: debería abrirse)")
                else:
                    denegadas += 1
                    b.ok(f"{quien_es} NO abre «{titulo}»", r.status in (403, 404), f"GET {ruta or '/crm'} → {r.status} (su rol no lo concede: debería denegarse)")
            # Una ficha, su presupuesto y su PDF: además del permiso, tiene que alcanzarle el registro.
            mia = propias.get(clave, 8)
            ajena = 8 if clave in propias else None
            ve_ficha = puede("contactos", "ver")
            for titulo, ruta, debe in [
                ("la ficha de un cliente a su alcance", f"/f/{mia}", ve_ficha),
                ("un presupuesto a su alcance", f"/p/{mia}/0", ve_ficha and puede("presupuestos", "ver")),
                ("el PDF de un presupuesto a su alcance", f"/pdf/{mia}/0", ve_ficha and puede("presupuestos", "descargar") and puede("presupuestos", "importes")),
            ]:
                r = cli.get(ruta)
                if debe:
                    b.ok(f"{quien_es} abre {titulo}", r.status == 200, f"GET {ruta} → {r.status}")
                else:
                    b.ok(f"{quien_es} NO abre {titulo}", r.status in (403, 404), f"GET {ruta} → {r.status}")
            if ajena:
                for ruta in (f"/f/{ajena}", f"/p/{ajena}/0", f"/pdf/{ajena}/0"):
                    r = cli.get(ruta)
                    b.ok(f"{quien_es} NO abre {ruta} (registro de otra persona, alcance «solo los suyos»)", r.status in (403, 404), f"GET {ruta} → {r.status}")

            # ── menú ──
            inicio = cli.get("")
            esperado = {h for h in MENU if k.cumple(k.exige(False, h[4:]), celdas)}
            visto = menu(inicio.text) & set(MENU)
            b.ok(f"{quien_es}: el menú enseña exactamente los módulos de su rol", visto == esperado, f"sobran {sorted(visto - esperado)}; faltan {sorted(esperado - visto)}")

            # ── operaciones de escritura representativas ──
            alcanza = lambda m, a: puede(m, a) and (todo(m, a) or clave in propias)
            modulo_ficha = "contactos"  # las fichas elegidas están en fase Cliente u Oportunidad
            antes = c.estado()
            ops = [
                ("dar de alta un lead", "/guardar", dict(op="alta", name=f"Lead de {clave}", company="Prueba de permisos", email=f"lead.{clave}@pruebas.example", phone=""),
                 puede("leads", "crear"), (303,)),
                ("anotar en una ficha a su alcance", "/guardar", dict(op="nota", id=mia, text=f"Nota de prueba de {clave}"),
                 ve_ficha and alcanza(modulo_ficha, "editar"), (303,)),
                ("programar un seguimiento", "/guardar", dict(op="tarea", id=mia, text=f"Seguimiento de prueba de {clave}", date=dia(3)),
                 ve_ficha and alcanza("seguimientos", "crear"), (303,)),
                ("preparar un presupuesto", "/guardar", dict(op="presupuesto", id=mia, index=0, text=f"Presupuesto de prueba de {clave}", qty=1, price="100", rate=21),
                 ve_ficha and alcanza("presupuestos", "crear"), (303,)),
                ("crear un proyecto", "/proyectos", dict(op="create", key="", rev=0, back="card", title=f"Proyecto de prueba de {clave}", tag="Prueba", priority=1, phase=0, start=dia(0), due=dia(5), brief="Prueba de permisos.", client=0, assigned=""),
                 puede("proyectos", "crear"), (303,)),
                # El cobro lleva una revisión que no existe: quien tiene permiso recibe «conflicto» y no se apunta nada.
                ("registrar un cobro", "/cobros", dict(key="P-0001-001", reference="F-2026-014", rev=99, amount="1,00", note="Prueba", op="pay"),
                 puede("cobros", "crear"), (409,)),
                # El borrador lleva una revisión caducada: quien tiene permiso llega a la validación y no se guarda nada.
                ("preparar el borrador de una factura", "/facturas/P-0008-001", dict(rev="caducada", op="draft", name="Reformas Campos S.L.", tax="12345678Z", address="Calle Mayor 1, 28001 Madrid", operation=dia(0), withheld="0"),
                 puede("facturacion", "crear"), lambda r: r.status == 400 and "La ficha ha cambiado" in r.text),
                ("fijar el objetivo mensual", "/mando", dict(op="goal", key=dia(0)[:7], value="6000"),
                 puede("mando", "configurar"), (303,)),
                ("editar los datos de un usuario", US, dict(op="editar", id=c.ids["nora"], nombre="Nora", apellidos="Díaz", cargo="Asesora externa"),
                 puede("usuarios", "editar"), (303,)),
            ]
            for titulo, ruta, datos, debe, exito in ops:
                previo = c.estado()
                r = cli.post(ruta, datos)
                if debe:
                    b.ok(f"{quien_es} puede {titulo}", exito(r) if callable(exito) else r.status in exito, f"POST {ruta} {datos.get('op', '')} → {r.status} {resumen(r)} (su rol lo concede)")
                else:
                    despues = c.estado()
                    intacto = all(previo[x] == despues[x] for x in ("contacts", "dashboard", "org"))
                    b.ok(f"{quien_es} NO puede {titulo}", r.status in (400, 403, 404) and intacto and not (callable(exito) and exito(r)), f"POST {ruta} {datos.get('op', '')} → {r.status}; datos intactos: {intacto} (su rol no lo concede)")
            # Lo que sí debía cambiar, cambió de verdad.
            if puede("leads", "crear"):
                b.ok(f"{quien_es}: el lead creado existe y, si su alcance no es toda la empresa, queda a su nombre",
                     any(x["name"] == f"Lead de {clave}" and (todo("leads", "ver") or x["assigned"] == quien) for x in c.estado()["contacts"]), "no aparece en los datos")
            del antes
