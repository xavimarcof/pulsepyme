#!/usr/bin/env python3
"""Batería funcional de «Equipo y permisos» (caja negra, datos ficticios).

    BIN=/ruta/al/binario python3 tests/permisos.py              # todos los bloques
    BIN=/ruta/al/binario python3 tests/permisos.py roles mcp    # solo esos bloques
    python3 tests/permisos.py --lista                           # bloques disponibles
    python3 tests/permisos.py --detalle roles                   # una línea por comprobación

Cada bloque levanta su propia copia aislada de la empresa ficticia de
`tests/permisos/demo.py` y habla con el servidor como lo haría una persona (HTTP sobre
el socket de la aplicación), un conector remoto (MCP) o la copia de seguridad.
Lo que cada perfil debe poder hacer se calcula a partir de `src/perms.rs`.

La salida indica, por bloque, «OK n comprobaciones» o los fallos. Las comprobaciones
que hoy no se cumplen por un defecto del PRODUCTO no se rebajan: se anotan como
«FALLO ESPERADO [Hn]» con la etiqueta de `HALLAZGOS`. El código de salida es distinto
de cero si hay algún fallo que no esté etiquetado como hallazgo conocido.
"""
import importlib, os, pathlib, sys, time, traceback

AQUI = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(AQUI / "permisos"))
import marco  # noqa: E402

# Defectos del producto encontrados por esta batería. Cada comprobación afectada sigue
# exigiendo el comportamiento correcto y se marca con su etiqueta.
HALLAZGOS = {}

# (clave, título, módulo bajo tests/permisos/)
BLOQUES = [
    ("roles", "1. Roles predefinidos: pantallas, menú y operaciones por perfil", "bloque_roles"),
    ("medida", "2. Roles a medida: crear, editar, duplicar, archivar y restaurar", "bloque_medida"),
    ("individuales", "3. Permisos individuales, dependencias y permisos efectivos", "bloque_individuales"),
    ("alcances", "4. Alcances: propios, equipo, departamento y empresa", "bloque_alcances"),
    ("campos", "5. Campos sensibles: importes, datos fiscales y notas", "bloque_campos"),
    ("usuarios", "6. Usuarios: alta directa, invitación, asistente, filtros y masivas", "bloque_usuarios"),
    ("bajas", "7. Suspender, reactivar, archivar y reasignar", "bloque_bajas"),
    ("seguridad", "8. Sesiones y seguridad: doble factor, propietario y administrador", "bloque_seguridad"),
    ("accesos", "9. Accesos no autorizados: URL directas, identificadores y CSRF", "bloque_accesos"),
    ("vista", "10. Vista previa «Ver como»", "bloque_vista"),
    ("asistente", "11. Asistente de IA: consultas y cambios con confirmación", "bloque_asistente"),
    ("mcp", "12. Conector remoto (MCP)", "bloque_mcp"),
    ("copias", "13. Facturación de principio a fin, importación y copia de seguridad", "bloque_copias"),
    ("registro", "14. Registro de actividad", "bloque_registro"),
    ("equipos", "15. Equipos y departamentos: jerarquías sin ciclos ni escalada", "bloque_equipos"),
    ("importar", "16. Importar: alcance y campos ocultos", "bloque_importar"),
    ("historial", "17. Historial de importaciones y otros sitios que enseñaban de más", "bloque_historial"),
    ("ia", "18. IA: orden de los proveedores, relevos y pausas", "bloque_ia"),
    ("importes", "19. Importes: hasta dónde llega «Consultar importes»", "bloque_importes"),
    ("dia", "24. El día es el de la empresa, también a medianoche", "bloque_dia"),
    ("ajenos", "20. Solo lo suyo: ninguna operación llega a los registros de los demás", "bloque_ajenos"),
    ("correo", "21. Solo lo suyo, en los buzones compartidos", "bloque_correo_ajeno"),
    ("enlaces", "22. Lo que se ofrece se puede abrir", "bloque_enlaces"),
    ("errores", "23. Errores: páginas propias, formularios que vuelven y quien solo mira", "bloque_errores"),
    ("buscar", "25. Buscadores: tildes, orden, teléfonos y NIF, y lo que no se ve no se encuentra", "bloque_buscar"),
    ("avisos", "26. Avisos en el móvil: cada persona los suyos, y solo de lo que ve", "bloque_avisos"),
    ("entrada", "27. La entrada: contraseña y código, dentro y fuera de la red privada, dominios y empresas de fuera", "bloque_entrada"),
    ("borrar", "28. Borrar a un contacto del todo, lo archivado al buscar y apuntar desde la agenda", "bloque_borrar"),
    ("calendario", "29. La agenda en el calendario de cada persona: una dirección secreta y de solo lectura", "bloque_calendario"),
    ("formulario", "30. El formulario de la web: lo que llega de fuera entra en su sitio y no enseña nada", "bloque_formulario"),
    ("avisar", "31. Los avisos a otros programas: de cada cosa una vez, firmados y sin perderse", "bloque_avisar"),
    ("google", "32. La agenda en Google Calendar: en los dos sentidos, sin repetir y sin perder nada", "bloque_google"),
    ("whatsapp", "33. WhatsApp de la empresa: cada mensaje una vez, en su ficha y solo para quien la lleva", "bloque_whatsapp"),
    ("robusto", "34. Dos toques, dos pestañas, conexiones que se cortan: nada se pierde ni se repite", "bloque_robusto"),
    ("afinado", "35. Lo que ya había, afinado: firmas, textos largos, preguntas de clientes, agentes y formulario", "bloque_afinado"),
    ("repaso", "36. Repaso de lo de cada día: pestañas viejas, Excel, proyectos entre instalaciones y WhatsApp", "bloque_repaso"),
]


def main(argv):
    detalle = "--detalle" in argv
    pedidos = [a for a in argv if not a.startswith("--")]
    if "--lista" in argv:
        for clave, titulo, _ in BLOQUES:
            print(f"{clave:15} {titulo}")
        return 0
    desconocidos = [p for p in pedidos if p not in [b[0] for b in BLOQUES]]
    if desconocidos:
        print("Bloque desconocido:", ", ".join(desconocidos), "· usa --lista")
        return 2
    print(f"Batería de «Equipo y permisos» · binario {marco.BIN}")
    inicio = time.time()
    hechos = []
    try:
        for clave, titulo, modulo in BLOQUES:
            if pedidos and clave not in pedidos:
                continue
            b = marco.Bloque(clave, titulo, HALLAZGOS, detalle)
            print(f"\n── {titulo}", flush=True)
            t0 = time.time()
            try:
                importlib.import_module(modulo).ejecutar(b)
            except Exception:
                b.n += 1
                b.fallos.append(("El bloque termina sin errores de ejecución", traceback.format_exc()[-1500:]))
            hechos.append(b)
            for nombre, det in b.fallos:
                print(f"   FALLO · {nombre}\n           {det}")
            for h, nombre, det in b.conocidos:
                print(f"   FALLO ESPERADO [{h}] · {nombre}\n           {det}")
            for h, nombre, _ in b.corregidos:
                print(f"   AVISO · el hallazgo {h} ya no se reproduce en «{nombre}»: retira la etiqueta")
            for nombre, motivo in b.omitidas:
                print(f"   NO EJECUTADA · {nombre} · {motivo}")
            for nota in b.notas:
                print(f"   nota · {nota}")
            buenas = b.n - len(b.fallos) - len(b.conocidos)
            if not b.fallos and not b.conocidos:
                print(f"   OK {b.n} comprobaciones ({time.time() - t0:.1f} s)")
            else:
                print(f"   {buenas} de {b.n} comprobaciones correctas · {len(b.fallos)} fallos · {len(b.conocidos)} fallos esperados por hallazgos del producto ({time.time() - t0:.1f} s)")
    finally:
        marco.limpiar()
    total = sum(b.n for b in hechos)
    fallos = sum(len(b.fallos) for b in hechos)
    conocidos = sum(len(b.conocidos) for b in hechos)
    omitidas = sum(len(b.omitidas) for b in hechos)
    print("\n══ Resumen")
    for b in hechos:
        estado = "OK" if not b.fallos and not b.conocidos else ("FALLA" if b.fallos else "con hallazgos")
        print(f"   {b.titulo}: {b.n} comprobaciones · {estado}" + (f" · {len(b.fallos)} fallos" if b.fallos else "") + (f" · {len(b.conocidos)} esperados" if b.conocidos else ""))
    print(f"   TOTAL: {total} comprobaciones · {total - fallos - conocidos} correctas · {fallos} fallos · {conocidos} fallos esperados (hallazgos del producto) · {omitidas} no ejecutadas · {time.time() - inicio:.0f} s")
    vistos = sorted({h for b in hechos for h, _, _ in b.conocidos}, key=lambda h: int(h[1:]))
    if vistos:
        print("\n══ Hallazgos del producto que siguen abiertos")
        for h in vistos:
            print(f"   [{h}] {HALLAZGOS[h]}")
    return 1 if fallos else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
