#!/usr/bin/env python3
"""Pruebas de la importación y exportación de Excel y CSV.

Cada prueba levanta su propia instancia aislada con datos ficticios, así que no
toca ninguna base de datos real ni envía nada fuera del servidor.

    python3 tests/importacion.py            todas las pruebas
    python3 tests/importacion.py duplicados solo las que contienen ese nombre
"""
import os, subprocess, sys, threading, time, traceback

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "importacion"))
from crm import *

A = ARCHIVOS
PRUEBAS = []


def prueba(f):
    PRUEBAS.append(f)
    return f


def igual(a, b, que=""):
    assert a == b, f"{que}: esperaba {b!r} y hay {a!r}"


def contiene(texto, trozo, que=""):
    assert trozo in texto, f"{que}: falta «{trozo}» en: {texto[:260]!r}"


def exportar(c, tipo, formato="csv", who=OWNER, **kw):
    q = "&".join(f"{k}={urllib.parse.quote(str(v))}" for k, v in kw.items())
    r = c.get(f"/datos/exportar/archivo?tipo={tipo}&formato={formato}" + ("&" + q if q else ""), who=who)
    assert r.status == 200, f"exportar {tipo}: {r.status}"
    return r


def filas(c, tipo, **kw):
    return leer_csv(exportar(c, tipo, **kw).raw)[1]


def importar(c, kind, file, **kw):
    """Importación directa de las filas válidas. Devuelve la página de resultado."""
    a = Asistente(c)
    a.hasta_revisar(kind, file, **kw)
    r = a.confirmar()
    assert "/datos/lote/" in r.path, "no se completó la importación: " + text(r.text)[:500]
    return r


def hoja(*lineas):
    """Un CSV escrito aquí."""
    return "".join(x + "\r\n" for x in lineas).encode()


def opciones(a, *campos, dup="actualizar", weak="revisar", **kw):
    """Aplica en la revisión el criterio de duplicados, los campos que se actualizan y las casillas."""
    return a.revisar([("op", "opciones"), ("dup", dup), ("weak", weak)] + [("u", x) for x in campos] + list(kw.items()))


def tarjetas(r):
    """Cada fila de la revisión: {fila: (estado, texto)}."""
    trozos = re.finditer(r"<div class='rv s(\w)' id=f(\d+)>(.*?)(?=<div class='rv s|</article>)", r.text, re.S)
    return {int(m[2]): (m[1], text(m[3])) for m in trozos}


def estados(r):
    """El estado de cada fila, en orden: «NUD»."""
    return "".join(x[0] for _, x in sorted(tarjetas(r).items()))


def informe(c, lote):
    """El informe de un lote: {fila: (resultado, detalle)}."""
    filas_ = leer_csv(c.get(lote + "/informe.csv").raw)[1]
    return {int(f["Fila"]): (f["Resultado"], f["Detalle"]) for f in filas_}


def temporales(c):
    d = os.path.join(c.dir, "import-tmp")
    return sorted(os.listdir(d)) if os.path.isdir(d) else []


# ── Formatos y lectura ───────────────────────────────────────────────────────


@prueba
def formatos_admitidos(c):
    """XLSX, XLS, CSV con coma, CSV con punto y coma y TSV dan el mismo resultado."""
    vistos = []
    for name, etiqueta in [
        ("01-clientes-validos.xlsx", "Excel (XLSX)"),
        ("02-clientes-validos.xls", "Excel 97-2003 (XLS)"),
        ("03-clientes-validos-coma.csv", "separado por coma"),
        ("04-clientes-validos-punto-y-coma.csv", "separado por punto y coma"),
        ("05-clientes-validos.tsv", "separado por tabulador"),
    ]:
        a = Asistente(c)
        a.subir("clientes", A / name)
        contiene(text(c.get(a.base + "/archivo").text), etiqueta, name)
        a.archivo()
        r = a.columnas()
        igual(summary(r.text)["Nuevos"], 20, name)
        igual(summary(r.text)["Con errores"], 0, name)
        vistos.append(sorted(a.mapa().values()))
        a.cancelar()
    assert all(v == vistos[0] for v in vistos), "la asociación de columnas difiere entre formatos"


@prueba
def importacion_completa_de_clientes(c):
    """Los datos llegan íntegros: acentos, ceros a la izquierda, fechas y campos nuevos."""
    antes = len(filas(c, "clientes"))
    r = importar(c, "clientes", A / "01-clientes-validos.xlsx")
    contiene(text(r.text), "20 registros creados")
    todos = filas(c, "clientes")
    igual(len(todos), antes + 20, "contactos tras importar")
    jordi = next(f for f in todos if f["ID externo"] == "C-00002")
    igual(jordi["Nombre"], "Jordi Castaño")
    igual(jordi["Empresa"], "Talleres Ejemplo 2 S.L.")
    igual(jordi["NIF/CIF"], "B10000370")
    igual(jordi["Código postal"], "08001", "cero a la izquierda")
    igual(jordi["Fecha de alta"], "2024-02-02")
    igual(jordi["Estado comercial"], "Oportunidad")
    igual(jordi["Etiquetas"], "Madrid, Prioritario")
    igual(jordi["Dirección"], "Calle de la Prueba 2, 2.º")
    igual(jordi["Página web"], "https://empresa2.example")
    # La ficha del contacto muestra los datos importados.
    ficha = text(c.get("/f/" + jordi["ID PulsePyme"]).text)
    contiene(ficha, "Jordi Castaño")
    contiene(ficha, "B10000370")


@prueba
def codificaciones(c):
    """UTF-8, Windows-1252 y UTF-16 conservan eñes, acentos y símbolos."""
    for name in ("21-caracteres-especiales-utf8.csv", "22-caracteres-especiales-windows1252.csv", "23-clientes-utf16.csv"):
        a = Asistente(c)
        r = a.hasta_revisar("clientes", A / name)
        t = text(r.text)
        for trozo in ("Íñigo Muñoz-Cañete", "Peña & Güell, S.L.", "François L’Hôpital", "Crème Brûlée"):
            contiene(t, trozo, name)
        a.cancelar()


@prueba
def utf16_sin_marca_inicial(c):
    """Algunos programas guardan en UTF-16 sin decirlo: se reconoce solo. Un binario, no."""
    entero = (A / "23-clientes-utf16.csv").read_bytes().decode("utf-16")
    for codec in ("utf-16-le", "utf-16-be"):
        a = Asistente(c)
        r = a.hasta_revisar("clientes", None, name="sin-marca.csv", raw=(entero + "\r\n").encode(codec))
        for trozo in ("Íñigo Muñoz-Cañete", "Peña & Güell, S.L.", "Crème Brûlée"):
            contiene(text(r.text), trozo, codec)
        a.cancelar()
    for malo in (b"MZ\x90\x00\x03\x00\x00\x00\x04\x00\x00\x00\xff\xff\x00\x00" * 40, "Nombre;Email\r\nA\0na;a@b.example\r\n".encode("utf-16-le"), b"Nombre;Email\r\nAna\x00;a@b.example\r\n"):
        r = Asistente(c).subir("clientes", None, name="binario.csv", raw=malo)
        contiene(text(c.follow(r.location).text if r.location else r.text), "no es una hoja de cálculo", malo[:12])


@prueba
def encabezados_en_varios_idiomas_y_desordenados(c):
    """Columnas desordenadas y encabezados en catalán e inglés se reconocen solos."""
    for name, esperados in [
        ("08-clientes-columnas-desordenadas.xlsx", {"empresa", "email", "telefono", "nif", "ciudad", "cp", "persona"}),
        ("09-clientes-encabezados-catalan.csv", {"nombre", "empresa", "email", "telefono", "nif", "cp", "ciudad"}),
        ("10-clientes-encabezados-ingles.csv", {"nombre", "empresa", "email", "telefono", "nif", "cp", "ciudad", "web"}),
    ]:
        a = Asistente(c)
        a.subir("clientes", A / name)
        a.archivo()
        mapa = set(a.mapa().values())
        assert esperados <= mapa, f"{name}: no se reconocen {esperados - mapa}"
        r = a.columnas()
        igual(summary(r.text)["Con errores"], 0, name)
        a.cancelar()


@prueba
def libro_con_varias_hojas(c):
    """Se propone la hoja que contiene los datos y se puede elegir otra."""
    a = Asistente(c)
    a.subir("clientes", A / "14-libro-varias-hojas.xlsx")
    t = text(c.get(a.base + "/archivo").text)
    contiene(t, "Hemos elegido «Clientes»")
    contiene(t, "hoja «Clientes» de 4")
    r = a.archivo(hoja="Productos", op="ver")
    contiene(text(r.text), "hoja «Productos» de 4")
    a.cancelar()
    b = Asistente(c)
    b.subir("productos", A / "14-libro-varias-hojas.xlsx")
    contiene(text(c.get(b.base + "/archivo").text), "Hemos elegido «Productos»")
    b.cancelar()


@prueba
def archivos_corruptos_o_falsos(c):
    """Los archivos dañados, vacíos o que no son hojas de cálculo se rechazan con un mensaje claro."""
    for name, mensaje in [
        ("15-corrupto-truncado.xlsx", "está dañado o incompleto"),
        ("16-imagen-renombrada.xlsx", "no es una hoja de cálculo"),
        ("17-vacio.csv", "está vacío"),
        ("18-binario.csv", "no es una hoja de cálculo"),
    ]:
        r = c.upload("clientes", A / name)
        igual(r.status, 400, name)
        assert not r.id, name
        contiene(text(r.text), mensaje, name)
        assert "panicked" not in r.text and "Error(" not in r.text
    igual(temporales(c), [], "no quedan temporales de archivos rechazados")
    assert "Importaciones a medias" not in text(c.get("/datos").text)


@prueba
def formulas_y_macros_no_se_ejecutan(c):
    """De un Excel con fórmulas se toma el último valor guardado, sin evaluarlas."""
    a = Asistente(c)
    a.subir("clientes", A / "19-formulas.xlsx")
    contiene(text(c.get(a.base + "/archivo").text), "No se ejecutan")
    a.archivo()
    r = a.columnas()
    igual(summary(r.text)["Con errores"], 0)
    a.cancelar()


@prueba
def inyeccion_de_formulas(c):
    """Los textos que empiezan como una fórmula no entran; al exportar se neutralizan."""
    a = Asistente(c)
    r = a.hasta_revisar("clientes", A / "20-inyeccion-formulas.csv")
    igual(summary(r.text)["Con errores"], 3)
    contiene(text(r.text), "empieza como una fórmula")
    r = a.confirmar()
    contiene(text(r.text), "2 registros creados")
    crudo = exportar(c, "clientes").raw.decode("utf-8-sig")
    contiene(crudo, "\"'+Plus Ejemplo S.L.\"", "texto neutralizado en el CSV")
    assert "=cmd" not in crudo and "=HYPERLINK" not in crudo and "@SUM" not in crudo
    libro = Libro(exportar(c, "clientes", "xlsx").raw)
    igual(libro.formulas(), 0, "fórmulas en el XLSX exportado")
    assert any("+Plus Ejemplo S.L." in " ".join(f) for f in libro.filas(list(libro.sheets)[0]))


@prueba
def campos_vacios_y_filas_de_totales(c):
    """Las filas vacías se saltan, las de totales no se importan y falta de nombre es un error."""
    a = Asistente(c)
    r = a.hasta_revisar("clientes", A / "24-campos-vacios.csv")
    s = summary(r.text)
    igual((s["Nuevos"], s["Con errores"], s["Excluidas"]), (3, 1, 1))
    t = text(r.text)
    contiene(t, "Falta el nombre o la empresa")
    contiene(t, "Es una fila de totales y no se importa")
    a.cancelar()


# ── Validación y corrección ──────────────────────────────────────────────────


@prueba
def errores_y_correccion(c):
    """Errores en lenguaje natural, corrección de un valor, exclusión y resumen final."""
    a = Asistente(c)
    r = a.hasta_revisar("clientes", A / "07-clientes-con-errores.csv")
    s = summary(r.text)
    igual((s["Filas detectadas"], s["Nuevos"], s["Se actualizarán"], s["Duplicados"], s["Por decidir"], s["Con errores"]), (9, 3, 0, 0, 0, 6))
    t = text(r.text)
    for m in (
        "«maria.empresa51.example» no parece un correo electrónico válido",
        "contiene caracteres que no son de un teléfono",
        "la letra no corresponde al número del DNI",
        "«31/02/2024» no es una fecha válida",
        "Falta el nombre o la empresa",
        "«Fidelizado» no existe en el CRM",
        "Puedes corregirlo ahora o excluir esta fila",
        "la celda tiene varias direcciones",
    ):
        contiene(t, m)
    # Filtro por estado.
    r = a.pagina("revisar", "?f=E")
    assert "Fila 2 " not in text(r.text) and "Fila 3 " in text(r.text)
    # Corregir un valor concreto.
    r = a.revisar([("op", "corregir"), ("n", "3"), ("f_email", "maria@empresa51.example")])
    igual(summary(r.text)["Con errores"], 5)
    # Una corrección que sigue mal se queda en error.
    r = a.revisar([("op", "corregir"), ("n", "5"), ("f_telefono", "otra vez mal")])
    igual(summary(r.text)["Con errores"], 5)
    r = a.revisar([("op", "corregir"), ("n", "5"), ("f_telefono", "+34 911 222 333")])
    igual(summary(r.text)["Con errores"], 4)
    # Excluir una fila y volver a incluirla.
    r = a.revisar([("op", "excluir"), ("n", "6")])
    igual(summary(r.text)["Con errores"], 3)
    r = a.revisar([("op", "incluir"), ("n", "6")])
    igual(summary(r.text)["Con errores"], 4)
    # Excluir todas las filas con errores de una vez.
    r = a.revisar([("op", "excluir_errores")])
    igual(summary(r.text)["Con errores"], 0)
    r = a.confirmar()
    contiene(text(r.text), "5 registros creados")
    todos = filas(c, "clientes")
    xavier = next(f for f in todos if f["ID externo"] == "C-00052")
    igual(xavier["Correo electrónico"], "maria@empresa51.example")
    elena = next(f for f in todos if f["ID externo"] == "C-00059")
    igual(elena["Correo electrónico"], "correcto@empresa59.example", "correo normalizado")
    aitana = next(f for f in todos if f["ID externo"] == "C-00053")
    igual(aitana["Correo electrónico"], "dos@correos.example")
    contiene(aitana["Observaciones"], "otro@correos.example", "no se descarta información")
    assert not any(f["ID externo"] in ("C-00055", "C-00056", "C-00058") for f in todos)
    # Informe descargable con las filas que no entraron.
    lote = r.path.split("?")[0]
    cab, inf = leer_csv(c.get(lote + "/informe.csv").raw)
    igual(len(inf), 9, "una línea por fila del archivo")
    igual(sum(f["Resultado"] == "Creado" for f in inf), 5)
    fila7 = next(f for f in inf if f["Fila"] == "7")
    igual(fila7["Resultado"], "Excluida")
    contiene(fila7["Registro"], "Guillermo Ibáñez · Óptica Ejemplo 56 S.L.")
    assert Libro(c.get(lote + "/informe.xlsx").raw).sheets


@prueba
def importes_y_porcentajes(c):
    """1.234,56 €, 1,234.56, 1234,56 y 1234.56 son el mismo importe; céntimos exactos."""
    a = Asistente(c)
    r = a.hasta_revisar("productos", A / "11-productos-importes.csv")
    t = text(r.text)
    contiene(t, "«doce euros» no es un importe válido")
    contiene(t, "debe estar entre 0 y 100")
    contiene(t, "se redondea a 350,01 €")
    # Coincidencias solo por nombre: no se fusionan solas.
    igual(t.count("No es una coincidencia segura"), 3)
    for n in ("2", "3", "4"):
        r = a.revisar([("op", "decidir"), ("n", n), ("act", "crear")])
    r = a.confirmar()
    contiene(text(r.text), "6 registros creados")
    prods = filas(c, "productos")
    por_ref = {p["Referencia"]: p for p in prods if p["Referencia"]}
    for ref in ("00042", "00043", "A-7", "A-8"):
        igual(por_ref[ref]["Precio unitario"], "1234,56", ref)
    igual(por_ref["A-7"]["IVA %"], "10")
    igual(por_ref["A-10"]["Precio unitario"], "350,01")
    assert "00042" in por_ref, "se conserva el cero a la izquierda de la referencia"


@prueba
def fechas_ambiguas(c):
    """Las fechas que se pueden leer de dos formas se avisan y el usuario decide."""
    a = Asistente(c)
    r = a.hasta_revisar("facturas", A / "13-facturas-fechas-ambiguas.csv")
    t = text(r.text)
    contiene(t, "fechas que se puede")
    contiene(t, "día/mes/año")
    r = a.revisar([("op", "fechas"), ("valor", "mda")])
    contiene(text(r.text), "se leen como mes/día/año")
    r = a.confirmar()
    hist = filas(c, "historico")
    igual(len(hist), 8)
    primera = next(h for h in hist if h["Número de factura"] == "2024-001")
    igual(primera["Serie"], "A")
    igual(primera["Fecha de emisión"], "2024-01-02", "01/02/2024 leída como mes/día/año")
    igual(primera["Fecha de vencimiento"], "2024-01-10")


# ── Duplicados ───────────────────────────────────────────────────────────────


@prueba
def duplicados_en_el_crm_y_en_el_archivo(c):
    """Identificador externo, correo y nombre; si algo no cuadra, ni se fusionan solos ni se pierden."""
    importar(c, "clientes", A / "01-clientes-validos.xlsx")
    antes = {f["ID PulsePyme"]: f for f in filas(c, "clientes")}
    a = Asistente(c)
    r = a.hasta_revisar("clientes", A / "06-clientes-duplicados.csv")
    t = text(r.text)
    s = summary(r.text)
    igual((s["Filas detectadas"], s["Nuevos"], s["Duplicados"], s["Por decidir"], s["Se actualizarán"]), (8, 3, 2, 3, 0))
    # Primero lo que hay que decidir, después el resto y, al final, las opciones, plegadas.
    clases = re.findall(r"<div class='rv s(\w)' id=f(\d+)>", r.text)
    igual([x for x, _ in clases[:3]], ["R"] * 3)
    assert "R" not in [x for x, _ in clases[3:]] and [int(n) for x, n in clases[3:]] == sorted(int(n) for x, n in clases[3:]), clases
    assert r.text.index("id=f") < r.text.index("<article id=opciones><details><summary>Duplicados y opciones"), "las opciones van detrás y plegadas"
    contiene(t, "Si continúas ahora, se importarán 3 filas nuevas. 5 filas se quedarán fuera: 3 por decidir y 2 duplicadas.")
    contiene(t, "por el identificador externo")
    # Con el NIF o el correo de la fila 4 y otro nombre, son otras personas: entran sin el correo, y se avisa.
    igual(estados(r)[2:5], "NNN")
    contiene(tarjetas(r)[5][1], "El NIF de esta fila también lo trae la fila 4 de este archivo.")
    for n in (5, 6):
        contiene(tarjetas(r)[n][1], "El correo de esta fila ya lo usa la fila 4 de este archivo y no se guardará.")
    contiene(t, "por el nombre y la empresa, pero no en el teléfono. No es una coincidencia segura: decide tú qué hacer")
    contiene(t, "por el teléfono, pero no en el nombre, en la empresa, en el correo ni en el NIF. No es una coincidencia segura")
    # Comparación visual entre el valor actual y el nuevo.
    for trozo in ("Ahora en el CRM", "En el archivo", "Resultado", "Se conserva"):
        contiene(t, trozo)
    # Las que solo se parecen se deciden también de una vez, sin tocar las demás opciones, y se puede rectificar.
    contiene(t, "Crear todas como nuevas")
    r = a.revisar([("op", "parecidas"), ("act", "crear")])
    s = summary(r.text)
    igual((s["Nuevos"], s["Duplicados"], s["Por decidir"]), (6, 2, 0))
    assert "Crear todas como nuevas" not in text(r.text), "ya no queda ninguna por decidir"
    r = a.revisar([("op", "parecidas"), ("act", "omitir")])
    s = summary(r.text)
    igual((s["Nuevos"], s["Duplicados"], s["Por decidir"]), (3, 5, 0))
    r = a.revisar([("op", "parecidas"), ("act", "actualizar")])
    s = summary(r.text)
    igual((s["Nuevos"], s["Duplicados"], s["Por decidir"]), (3, 2, 3), "con lo que no vale, se decide una a una")
    # Sin decidir nada, los parecidos no se tocan y solo entran los registros nuevos.
    r = a.confirmar()
    contiene(text(r.text), "3 registros creados y 0 registros actualizados")
    despues = {f["ID PulsePyme"]: f for f in filas(c, "clientes")}
    igual(len(despues), len(antes) + 3)
    for k, v in antes.items():
        igual(despues[k], v, "una ficha existente ha cambiado sin permiso")


@prueba
def politicas_de_duplicados(c):
    """Omitir, completar vacíos, actualizar campos elegidos, revisar y crear independiente."""
    importar(c, "clientes", A / "01-clientes-validos.xlsx")
    clave = lambda: {f["ID externo"]: f for f in filas(c, "clientes") if f["ID externo"]}
    antes = clave()
    a = Asistente(c)
    a.hasta_revisar("clientes", A / "06-clientes-duplicados.csv")
    # Fila 9: mismo ID externo que C-00005, pero con otro nombre, correo, teléfono y NIF. No se cambia sin decidirlo.
    r = a.revisar([("op", "opciones"), ("dup", "actualizar"), ("weak", "revisar"), ("u", "phone"), ("u", "city")])
    igual(summary(r.text)["Se actualizarán"], 0)
    contiene(text(r.text), "por el identificador externo, pero no en el nombre, en la empresa, en el correo, en el teléfono ni en el NIF.")
    r = a.revisar([("op", "decidir"), ("n", "9"), ("act", "actualizar")])
    s = summary(r.text)
    igual(s["Se actualizarán"], 1)
    t = text(r.text)
    contiene(t, "Se cambiará")
    # Decisiones fila a fila: completar la 7 y crear aparte la 8; se conservan al cambiar el criterio general.
    a.revisar([("op", "decidir"), ("n", "7"), ("act", "completar")])
    a.revisar([("op", "decidir"), ("n", "8"), ("act", "crear")])
    r = a.revisar([("op", "opciones"), ("dup", "actualizar"), ("weak", "revisar"), ("u", "phone"), ("u", "city")])
    s = summary(r.text)
    igual((s["Nuevos"], s["Se actualizarán"]), (4, 2), "las decisiones por fila se conservan")
    r = a.confirmar()
    contiene(text(r.text), "4 registros creados y 2 registros actualizados")
    ahora = clave()
    c5 = ahora["C-00005"]
    igual(c5["Teléfono"], "610000546", "campo elegido actualizado")
    igual(c5["Ciudad"], "Zaragoza", "campo elegido actualizado")
    igual(c5["Nombre"], antes["C-00005"]["Nombre"], "campo no elegido intacto")
    igual(c5["Correo electrónico"], antes["C-00005"]["Correo electrónico"], "campo no elegido intacto")
    # Completar solo vacíos: la fila 7 trae observaciones y un teléfono distinto.
    c3 = ahora["C-00003"]
    igual(c3["Observaciones"], "Prefiere contacto por la tarde.", "campo vacío completado")
    igual(c3["Teléfono"], antes["C-00003"]["Teléfono"], "no se pisa un dato existente")
    # Crear independiente: hay dos fichas con el mismo teléfono.
    todos = filas(c, "clientes")
    igual(sum(f["Empresa"] == "Talleres Ejemplo 42 S.L." for f in todos), 1)


@prueba
def los_vacios_no_borran_datos(c):
    """Un valor vacío del archivo nunca borra un dato salvo confirmación expresa."""
    importar(c, "clientes", A / "01-clientes-validos.xlsx")
    antes = next(f for f in filas(c, "clientes") if f["ID externo"] == "C-00001")
    assert antes["Teléfono"] and antes["Ciudad"]
    vacio = "ID externo;Nombre;Teléfono;Ciudad\r\nC-00001;Marta Soler Vidal;;\r\n".encode()
    a = Asistente(c)
    a.hasta_revisar("clientes", "vacios.csv", raw=vacio)
    r = a.revisar([("op", "opciones"), ("dup", "actualizar"), ("weak", "revisar"), ("u", "phone"), ("u", "city")])
    igual(summary(r.text)["Se actualizarán"], 0, "sin la casilla expresa no hay cambios")
    r = a.revisar([("op", "opciones"), ("dup", "actualizar"), ("weak", "revisar"), ("u", "phone"), ("u", "city"), ("clear", "1")])
    igual(summary(r.text)["Se actualizarán"], 1, "con la casilla expresa sí se vacía")
    contiene(text(r.text), "Se vaciará")
    a.confirmar()
    ahora = next(f for f in filas(c, "clientes") if f["ID externo"] == "C-00001")
    igual((ahora["Teléfono"], ahora["Ciudad"]), ("", ""))
    igual(ahora["Correo electrónico"], antes["Correo electrónico"])


@prueba
def el_cero_del_codigo_postal_es_solo_de_los_de_aqui(c):
    """Sin columna País se recupera el cero que se come Excel, salvo que la ficha o la fila digan que es de otro país."""
    cab = "ID externo;Nombre;Correo electrónico;Teléfono;NIF/CIF;Código postal"
    postal = lambda: {f["ID externo"]: f["Código postal"] for f in filas(c, "clientes") if f["ID externo"].startswith("Z-")}
    aviso = "Código postal: se ha añadido el cero inicial que faltaba ({})."
    a = Asistente(c)
    r = a.hasta_revisar("clientes", "nuevas.csv", raw=hoja(cab, "Z-1;Aquí;z1@z.example;;;8001", "Z-2;Lieja;z2@z.example;+32 4 555 12 34;;4000", "Z-3;Gante;z3@z.example;;BE0123456789;9000", "Z-4;Girona;z4@z.example;+34 972 00 00 00;;17001"))
    igual([n for n, t in tarjetas(r).items() if "Código postal: se ha añadido" in t[1]], [2])
    contiene(tarjetas(r)[2][1], aviso.format("08001"))
    a.confirmar()
    igual(postal(), {"Z-1": "08001", "Z-2": "4000", "Z-3": "9000", "Z-4": "17001"})
    # Ya con su país en la ficha, el archivo no necesita decir nada más.
    importar(c, "clientes", "pais.csv", raw=hoja("ID externo;Nombre;País;Código postal", "Z-5;Brujas;Bélgica;8000"))
    a = Asistente(c)
    a.hasta_revisar("clientes", "otra.csv", raw=hoja("ID externo;Nombre;Código postal", "Z-1;Aquí;8002", "Z-5;Brujas;8200", "Z-3;Gante;9050"))
    r = opciones(a, "zip")
    igual((estados(r), [n for n, t in tarjetas(r).items() if "se ha añadido el cero" in t[1]]), ("UUU", [2]))
    a.confirmar()
    igual(postal(), {"Z-1": "08002", "Z-2": "4000", "Z-3": "9050", "Z-4": "17001", "Z-5": "8200"})
    # La provincia o la población pesan más que el teléfono, y con cero o sin él es el código que ya tiene.
    lista = hoja("ID externo;Nombre;Teléfono;Código postal;Ciudad;Provincia", "Z-6;John Smith;+44 7700 900123;3181;Torrevieja;Alicante", "Z-7;Jane Smith;+44 7700 900124;7001;Palma;")
    importar(c, "clientes", "costa.csv", raw=lista)
    igual([postal()[x] for x in ("Z-6", "Z-7")], ["03181", "07001"])
    a = Asistente(c)
    a.hasta_revisar("clientes", "costa-2.csv", raw=hoja("ID externo;Nombre;Teléfono;Código postal", "Z-6;John Smith;+44 7700 900123;3181", "Z-7;Jane Smith;+44 7700 900124;7001"))
    igual(estados(opciones(a, "zip")), "DD")
    a.cancelar()
    # Uno escrito como en su país no es un error si la ficha dice que es de allí.
    a = Asistente(c)
    r = a.hasta_revisar("clientes", "brujas.csv", raw=hoja("ID externo;Nombre;Código postal", "Z-5;Brujas;B-8200", "Z-1;Aquí;B-8200"))
    igual(estados(r), "DE")
    contiene(tarjetas(r)[3][1], "no es un código postal español de cinco cifras")
    igual(estados(opciones(a, "zip")), "UE")
    a.cancelar()


@prueba
def sin_apellidos_no_se_recorta_el_nombre(c):
    """«Marta;» no deja en «Marta» la ficha «Marta Ferrer», salvo con la casilla de vaciar o escrito a mano."""
    cab = "Nombre;Apellidos;Correo electrónico;Ciudad"
    ficha = lambda: next((f["Nombre"], f["Ciudad"]) for f in filas(c, "clientes") if f["Correo electrónico"] == "marta@clinicasonrisa.example")
    aviso = "Nombre: la fila no trae los apellidos y se conserva el de la ficha, «Marta Ferrer»."
    igual(ficha()[0], "Marta Ferrer")
    for ciudad, casillas, correccion, queda in (("Vic", {}, None, "Marta Ferrer"), ("Reus", dict(clear="1"), None, "Marta"), ("Olot", {}, ("f_nombre", "o_nombre", "Marta"), "Marta")):
        a = Asistente(c)
        a.hasta_revisar("clientes", "marta.csv", raw=hoja(cab, f"{'Mart' if correccion else 'Marta'};;marta@clinicasonrisa.example;{ciudad}"))
        r = opciones(a, "name", "city", **casillas)
        if correccion:
            r = a.revisar([("op", "corregir"), ("n", "2"), (correccion[0], correccion[2]), (correccion[1], "Mart")])
        igual((estados(r), aviso in tarjetas(r)[2][1]), ("U", queda == "Marta Ferrer"), ciudad)
        lote = a.confirmar().path.split("?")[0]
        igual(ficha(), (queda, ciudad))
        c.post(lote + "/deshacer", {"confirmo": "1"})
        igual(ficha()[0], "Marta Ferrer")


@prueba
def reimportar_el_mismo_archivo(c):
    """Repetir una importación no duplica nada y pide confirmación expresa."""
    importar(c, "clientes", A / "01-clientes-validos.xlsx")
    n = len(filas(c, "clientes"))
    a = Asistente(c)
    r = a.hasta_revisar("clientes", A / "01-clientes-validos.xlsx")
    s = summary(r.text)
    igual((s["Nuevos"], s["Duplicados"]), (0, 20))
    contiene(text(r.text), "no hay nada que importar")
    r = a.confirmar()
    assert "/datos/lote/" not in r.path, "no debe crearse un lote vacío"
    igual(len(filas(c, "clientes")), n)
    a.cancelar()
    # Mismo archivo con algo que importar: exige marcar la casilla de repetición.
    importar(c, "clientes", A / "07-clientes-con-errores.csv")
    b = Asistente(c)
    b.hasta_revisar("clientes", A / "07-clientes-con-errores.csv")
    b.revisar([("op", "corregir"), ("n", "3"), ("f_email", "maria@empresa51.example")])
    r = b.pagina("confirmar")
    contiene(text(r.text), "ya se importó")
    r = b.confirmar()
    assert "/datos/lote/" not in r.path
    contiene(text(r.text), "Marca la casilla si de verdad quieres importarlo otra vez")
    r = b.confirmar(repetir=True)
    assert "/datos/lote/" in r.path
    contiene(text(r.text), "1 registro creado")


@prueba
def dos_filas_de_un_mismo_registro(c):
    """Si dos filas cambian el mismo registro vale la primera; la otra se omite y se explica, sin bloquear nada."""
    igual(c.post("/guardar", dict(op="producto", text="Servicio", price="100", rate=21, reference="REF-1")).status, 303)
    igual(c.post("/guardar", dict(op="oportunidad", id=1, text="Reforma", price="100", rate=50, date="2027-03-01")).status, 303)
    importar(c, "facturas", "vieja.csv", raw=hoja("Número;Cliente;Fecha de emisión;Total;Estado de cobro;Importe cobrado", "H-1;Marta Ferrer;10/01/2026;1210;Pendiente;100"))
    venta = next(f["ID PulsePyme"] for f in filas(c, "oportunidades") if f["Oportunidad"] == "Reforma")
    for tipo, campo, columna, exportado, cabecera, fila, valores in (
        ("clientes", "city", "Ciudad", "clientes", "Nombre;Correo electrónico;Ciudad", "Marta Ferrer;marta@clinicasonrisa.example;{}", ("", "Lugo", "Vigo")),
        ("productos", "unit", "Precio unitario", "productos", "Referencia;Nombre;Precio unitario", "REF-1;Servicio;{}", ("100,00", "150,00", "175,00")),
        ("oportunidades", "amount", "Importe estimado", "oportunidades", "ID PulsePyme;Oportunidad;Cliente;Correo del cliente;Importe", venta + ";Reforma;Marta Ferrer;marta@clinicasonrisa.example;{}", ("100,00", "150,00", "175,00")),
        ("facturas", "paid", "Importe cobrado", "historico", "Número;Cliente;Fecha de emisión;Total;Estado de cobro;Importe cobrado", "H-1;Marta Ferrer;10/01/2026;1210;Pendiente;{}", ("100,00", "150,00", "175,00")),
    ):
        antes, primera, segunda = valores
        clave = {"clientes": ("Nombre", "Marta Ferrer"), "productos": ("Referencia", "REF-1"), "oportunidades": ("Oportunidad", "Reforma"), "facturas": ("Número de factura", "H-1")}[tipo]
        valor = lambda: next(f[columna] for f in filas(c, exportado) if f[clave[0]] == clave[1])
        igual(valor(), antes, f"{tipo}: de partida")
        a = Asistente(c)
        a.hasta_revisar(tipo, "dos.csv", raw=hoja(cabecera, fila.format(primera), fila.format(segunda)))
        r = opciones(a, campo)
        s = summary(r.text)
        igual((s["Se actualizarán"], s["Duplicados"]), (1, 1), tipo)
        contiene(text(r.text), "La fila 2 de este archivo ya actualiza este registro y esta se omite", tipo)
        # Sin la primera, vale la segunda.
        r = a.revisar([("op", "excluir"), ("n", "2")])
        igual(summary(r.text)["Se actualizarán"], 1, tipo)
        assert "ya actualiza este registro" not in text(r.text), tipo
        a.revisar([("op", "incluir"), ("n", "2")])
        r = a.confirmar()
        assert "/datos/lote/" in r.path, f"{tipo}: se importa a la primera: " + text(r.text)[:300]
        lote = r.path.split("?")[0]
        igual(valor(), primera, f"{tipo}: queda lo de la primera")
        i = informe(c, lote)
        igual((i[2][0], i[3][0]), ("Actualizado", "Duplicado omitido"), tipo)
        contiene(i[3][1], "ya actualiza este registro", tipo)
        c.post(lote + "/deshacer", {"confirmo": "1"})
        igual(valor(), antes, f"{tipo}: al deshacer")


@prueba
def un_correo_no_acaba_en_dos_fichas(c):
    """El correo que una fila le da a una ficha no se le puede dar a otra en el mismo archivo."""
    correos = lambda: [f["Correo electrónico"] for f in filas(c, "clientes") if f["Correo electrónico"]]
    aviso = "El correo de esta fila ya lo usa la fila 2 de este archivo y no se {}"
    # Dos fichas distintas, y una ficha y un cliente nuevo.
    for datos, avisado in (
        (("1;Marta Ferrer;comun@prueba.example", "2;Jordi Puig;comun@prueba.example"), aviso.format("cambiará")),
        (("1;Marta Ferrer;otro@prueba.example", ";Persona Nueva;otro@prueba.example"), aviso.format("guardará")),
        ((";Otra Persona;tercero@prueba.example", "2;Jordi Puig;tercero@prueba.example"), aviso.format("cambiará")),
    ):
        a = Asistente(c)
        a.hasta_revisar("clientes", "correos.csv", raw=hoja("ID PulsePyme;Nombre;Correo electrónico", *datos))
        r = opciones(a, "email")
        contiene(text(r.text), avisado, datos)
        assert "/datos/lote/" in a.confirmar().path
        igual(len(correos()), len(set(correos())), f"dos fichas con el mismo correo tras {datos}")


@prueba
def un_identificador_no_acaba_en_dos_registros(c):
    """El ID externo o la referencia que una fila da a un registro no los lleva otro en el mismo archivo. El NIF lo
    comparten las personas de una empresa, y se avisa."""
    nif = "77008980N"
    cab = "ID PulsePyme;Nombre;Correo electrónico;NIF;ID externo"
    repetidos = lambda tipo, *campos: [(k, v) for k in campos for v in {f[k] for f in filas(c, tipo) if f[k]} if sum(f[k] == v for f in filas(c, tipo)) > 1]
    jordi = lambda: next(f for f in filas(c, "clientes") if f["ID PulsePyme"] == "2")
    primera = ";Jordi Puig;jordi@tallerespuig.example;{};EXT-80".format(nif)
    for caso, datos, estados, campos, con_nif in (
        ("la ficha que ya estaba, primero", (primera, f";Uno Nuevo;;{nif};", ";Otro Nuevo;;;EXT-80"), (1, 0, 2, 0), (nif, "EXT-80"), ["Jordi Puig", "Uno Nuevo"]),
        ("la ficha que ya estaba, después", (f";Uno Nuevo;;{nif};EXT-80", primera), (1, 0, 1, 0), (nif, ""), ["Jordi Puig", "Uno Nuevo"]),
        ("dos que ya estaban", (primera, f";Lucía Navarro;lucia@navarroabogados.example;{nif};EXT-80", f";Otra Nueva;;{nif};"), (2, 0, 1, 0), (nif, "EXT-80"), ["Jordi Puig", "Lucía Navarro", "Otra Nueva"]),
        ("por su ID PulsePyme", (primera, f"3;Lucía Navarro;;{nif};EXT-80"), (2, 0, 0, 0), (nif, "EXT-80"), ["Jordi Puig", "Lucía Navarro"]),
    ):
        a = Asistente(c)
        a.hasta_revisar("clientes", "dos.csv", raw=hoja(cab, *datos))
        r = opciones(a, dup="completar")
        s = summary(r.text)
        igual((s["Se actualizarán"], s["Duplicados"], s["Nuevos"], s["Por decidir"]), estados, caso)
        contiene(text(r.text), f"El identificador externo de esta fila ya lo usa la fila 2 de este archivo y no se {'guardará' if 'primero' in caso else 'cambiará'}.", caso)
        # Se avisa de la nueva que repite el de otra, no de las que ya estaban.
        repite = "El NIF de esta fila también lo trae la fila 2 de este archivo."
        igual(text(r.text).count("El NIF de esta fila"), text(r.text).count(repite), caso)
        igual(text(r.text).count(repite), int(s["Nuevos"] > 0 and "después" not in caso), caso)
        lote = a.confirmar().path.split("?")[0]
        igual(repetidos("clientes", "ID externo"), [], caso)
        igual(sorted(f["Nombre"] for f in filas(c, "clientes") if f["NIF/CIF"] == nif), con_nif, caso)
        igual((jordi()["NIF/CIF"], jordi()["ID externo"]), campos, caso)
        c.post(lote + "/deshacer", {"confirmo": "1"})
    # El que ya es de otra ficha del CRM tampoco se le da a la que se cita por su ID PulsePyme. El NIF sí, y se avisa.
    importar(c, "clientes", "ext.csv", raw=hoja(cab, f";Con Todo;;{nif};EXT-80"))
    a = Asistente(c)
    a.hasta_revisar("clientes", "ajeno.csv", raw=hoja(cab, f"2;Jordi Puig;;{nif};EXT-80"))
    r = opciones(a, "tax", "ext")
    igual(summary(r.text)["Se actualizarán"], 1)
    contiene(text(r.text), "El NIF de esta fila también lo tiene otra ficha. Comprueba que sean de la misma empresa.")
    contiene(text(r.text), "El identificador externo de esta fila pertenece a otra ficha y no se cambiará.")
    a.cancelar()
    # Productos: la referencia y el ID externo.
    cab = "ID PulsePyme;Referencia;Nombre;Precio unitario;ID externo"
    for caso, datos, estados in (
        # El nuevo que la repite con otro nombre entra sin ella.
        ("referencia dada a uno que ya estaba", ("1;RR-9;Página web corporativa;1200;PX-1", ";RR-9;Otro;10;", ";;Y otro;10;PX-1"), (1, 0, 2, 0)),
        ("a dos que ya estaban", ("1;RR-9;Página web corporativa;1200;PX-1", "2;RR-9;Tienda online;2400;PX-1"), (1, 1, 0, 0)),
        ("a uno nuevo con las dos cosas", (";RR-9;Otro;10;PX-1", ";;Y otro;10;PX-1", "2;RR-9;Tienda online;2400;PX-1"), (0, 1, 2, 0)),
    ):
        a = Asistente(c)
        a.hasta_revisar("productos", "dos.csv", raw=hoja(cab, *datos))
        r = opciones(a, dup="completar")
        s = summary(r.text)
        igual((s["Se actualizarán"], s["Duplicados"], s["Nuevos"], s["Por decidir"]), estados, caso)
        lote = a.confirmar().path.split("?")[0]
        igual(repetidos("productos", "Referencia", "ID externo"), [], caso)
        c.post(lote + "/deshacer", {"confirmo": "1"})
    # Oportunidades y facturas: la nueva que repite el ID externo de otra entra sin él si el nombre o el número son otros.
    aviso = "El identificador externo de esta fila ya lo usa la fila 2 de este archivo y no se {}."
    igual(c.post("/guardar", dict(op="oportunidad", id=1, text="Reforma", price="100", rate=50, date="2027-03-01")).status, 303)
    importar(c, "facturas", "vieja.csv", raw=hoja("Número;Cliente;Fecha de emisión;Total;ID externo", "H-1;Marta Ferrer;10/01/2026;121;", "H-2;Marta Ferrer;10/01/2026;121;F-2"))
    venta, factura = "{};Marta Ferrer;marta@clinicasonrisa.example;OP-1", "{};Marta Ferrer;10/01/2026;121;F-9"
    for tipo, exportado, cab, fila, nueva, otra, esta in (
        ("oportunidades", "oportunidades", "Oportunidad;Cliente;Correo del cliente;ID externo", venta, "Una", "Otra", "Reforma"),
        ("facturas", "historico", "Número;Cliente;Fecha de emisión;Total;ID externo", factura, "H-8", "H-9", "H-1"),
    ):
        for caso, datos, estados, dice in (
            ("dos nuevas", (nueva, otra), (0, 0, 2, 0), aviso.format("guardará")),
            ("la que ya estaba, primero", (esta, otra), (1, 0, 1, 0), aviso.format("guardará")),
            ("la que ya estaba, después", (nueva, esta), (0, 1, 1, 0), aviso.format("cambiará")),
        ):
            a = Asistente(c)
            a.hasta_revisar(tipo, "dos.csv", raw=hoja(cab, *(fila.format(x) for x in datos)))
            r = opciones(a, dup="completar")
            s = summary(r.text)
            igual((s["Se actualizarán"], s["Duplicados"], s["Nuevos"], s["Por decidir"]), estados, f"{tipo}: {caso}")
            contiene(text(r.text), dice, f"{tipo}: {caso}")
            lote = a.confirmar().path.split("?")[0]
            igual(repetidos(exportado, "ID externo"), [], f"{tipo}: {caso}")
            c.post(lote + "/deshacer", {"confirmo": "1"})
    # Un guion en la celda es no tenerlo.
    for tipo, cab, fila in (("oportunidades", "Oportunidad;Cliente;Correo del cliente;ID externo", venta), ("facturas", "Número;Cliente;Fecha de emisión;Total;ID externo", factura)):
        a = Asistente(c)
        r = a.hasta_revisar(tipo, "guion.csv", raw=hoja(cab, *(fila.format(x).replace(fila.split(";")[-1], y) for x, y in (("G-1", "-"), ("G-2", "-"), ("G-3", "")))))
        igual(summary(r.text)["Nuevos"], 3, f"{tipo}: {text(r.text)[-500:]}")
        a.cancelar()
    # El que ya es de otra factura del CRM.
    a = Asistente(c)
    a.hasta_revisar("facturas", "ajeno.csv", raw=hoja("Número;Cliente;Fecha de emisión;Total;ID externo", "H-1;Marta Ferrer;10/01/2026;121;F-2"))
    r = opciones(a, dup="completar")
    igual(summary(r.text)["Se actualizarán"], 0)
    contiene(text(r.text), "El identificador externo de esta fila pertenece a otra factura y no se cambiará.")
    a.cancelar()


@prueba
def un_codigo_repetido_no_deja_filas_fuera(c):
    """Una columna «Código» con la serie, igual en todas las filas, no convierte en duplicados registros distintos."""
    marta, jordi = "Marta Ferrer;marta@clinicasonrisa.example", "Jordi Puig;jordi@tallerespuig.example"
    aviso = "El identificador externo de esta fila ya lo usa la fila 2 de este archivo y no se guardará."
    for tipo, exportado, cab, datos, campos, clave, valor, seguras in (
        ("facturas", "historico", "Código;Número;Cliente;Fecha de emisión;Total", ("A;1;Marta Ferrer;10/01/2026;{}", "A;2;Marta Ferrer;10/01/2026;{}", "A;1;Jordi Puig;10/01/2025;{}"), ("total", "ext"), "Número de factura", "Total", 2),
        ("oportunidades", "oportunidades", "Código;Oportunidad;Cliente;Correo del cliente;Importe", (f"A;Web;{marta};{{}}", f"A;Tienda;{marta};{{}}", f"A;Web;{jordi};{{}}"), ("name", "amount", "ext"), "Oportunidad", "Importe estimado", 0),
        # A un producto sin referencia lo distingue el nombre.
        ("productos", "productos", "ID externo;Referencia;Nombre;Precio unitario", ("A;S-1;Silla;{}", "A;S-2;Silla;{}", "A;;Mesa;{}"), ("name", "unit", "ext"), "Nombre", "Precio unitario", 1),
    ):
        registros = lambda: sorted((f[clave], f[valor], f["ID externo"]) for f in filas(c, exportado) if f[clave] in ("1", "2", "Web", "Tienda", "Silla", "Mesa"))
        precios = lambda *x: hoja(cab, *(d.format(p) for d, p in zip(datos, x)))
        a = Asistente(c)
        r = a.hasta_revisar(tipo, "codigo.csv", raw=precios(10, 20, 30) + hoja(datos[1].format(20)))
        igual(a.mapa()["c0"], "id_externo", tipo)
        s = summary(r.text)
        igual((s["Nuevos"], s["Duplicados"]), (3, 1), f"{tipo}: " + text(r.text)[-900:])
        igual(text(r.text).count(aviso), 2, f"{tipo}: las dos que lo repiten lo dicen")
        lote = a.confirmar().path.split("?")[0]
        hay = registros()
        igual((sorted(x[1] for x in hay), sorted(x[2] for x in hay)), (["10,00", "20,00", "30,00"], ["", "", "A"]), tipo)
        # El mismo archivo con otros importes: cada fila cambia la suya, no la que se quedó con el código. Si solo la
        # reconoce el nombre, otro importe puede ser de otra: antes se decide.
        a = Asistente(c)
        a.hasta_revisar(tipo, "codigo-2.csv", raw=precios(10, 25, 35))
        r = opciones(a, *campos)
        igual((estados(r).count("U"), estados(r).count("R")), (seguras, 2 - seguras), f"{tipo}: " + text(r.text)[-900:])
        for n in [n for n, x in tarjetas(r).items() if x[0] == "R"]:
            r = a.revisar([("op", "decidir"), ("n", str(n)), ("act", "actualizar")])
        s = summary(r.text)
        igual((s["Nuevos"], s["Se actualizarán"]), (0, 2), f"{tipo}: " + text(r.text)[-900:])
        a.confirmar()
        ahora = registros()
        igual(sorted(x[1] for x in ahora), ["10,00", "25,00", "35,00"], tipo)
        igual([(x[0], x[2]) for x in ahora], [(x[0], x[2]) for x in hay], tipo)
        a.cancelar()
    # El código del cliente no es el de la factura ni el de la oportunidad: no se asocia solo.
    for tipo, cab, fila in (("facturas", "Número;Cliente;Fecha de emisión;Total;{}", "F-9;Marta Ferrer;10/01/2026;121;0012"), ("oportunidades", "Oportunidad;Cliente;Importe;{}", "Reforma;Marta Ferrer;100;0012")):
        for codigo in ("Código cliente", "Cód. cliente", "Código del cliente"):
            a = Asistente(c)
            a.subir(tipo, "cliente.csv", raw=hoja(cab.format(codigo), fila))
            a.archivo()
            igual(list(a.mapa().values())[-1], "", f"{tipo}: {codigo}")
            a.cancelar()


@prueba
def el_codigo_de_la_ficha_se_asocia_solo(c):
    """El código del cliente es el «ID externo» de su ficha: con él se reconoce al volver a importarla."""
    for n, codigo in enumerate(("ID cliente", "Id. cliente", "Nro. cliente", "Cta. cliente", "Nº cliente", "Cód. cliente")):
        cab, ana, eva = f"{codigo};Nombre;Empresa;Teléfono", f"Ana Ruiz {n}", f"Eva Mas {n}"
        a = Asistente(c)
        r = a.hasta_revisar("clientes", "codigo.csv", raw=hoja(cab, f"9{n}12;{ana};;60010{n}001", f"9{n}13;{eva};;60010{n}002"))
        igual(list(a.mapa().values()), ["id_externo", "nombre", "empresa", "telefono"], codigo)
        igual(summary(r.text)["Nuevos"], 2, codigo)
        a.confirmar()
        a = Asistente(c)
        a.hasta_revisar("clientes", "codigo-2.csv", raw=hoja(cab, f"9{n}12;{ana} Pérez;;60010{n}001", f"9{n}13;{eva};;60010{n}003"))
        r = opciones(a, "name", "phone")
        igual(summary(r.text)["Se actualizarán"], 2, codigo)
        a.confirmar()
        hay = {f["ID externo"]: (f["Nombre"], f["Empresa"]) for f in filas(c, "clientes") if f["Nombre"].startswith((ana, eva))}
        igual(hay, {f"9{n}12": (f"{ana} Pérez", ""), f"9{n}13": (eva, "")}, codigo)
    # En los demás datos, los encabezados que solo tienen una errata se siguen reconociendo.
    for tipo, cab, codigo, campo in (
        ("facturas", "Número;Cliente;Fecha de emisión;Total", "Cód. externo", "id_externo"),
        ("facturas", "Número;Cliente;Fecha de emisión;Total", "Ser factura", "serie"),
        ("oportunidades", "Oportunidad;Cliente;Importe", "Cod. externo", "id_externo"),
        ("productos", "Referencia;Nombre;Precio unitario", "Nº externo", "id_externo"),
    ):
        a = Asistente(c)
        a.subir(tipo, "errata.csv", raw=hoja(f"{cab};{codigo}", ";".join(["x"] * (cab.count(";") + 2))))
        a.archivo()
        igual(list(a.mapa().values())[-1], campo, f"{tipo}: {codigo}")
        a.cancelar()


@prueba
def un_identificador_propio_manda_sobre_el_nombre(c):
    """Con nombres o referencias cruzados, cada fila cambia el registro que lleva su ID externo, y no otro. Si se llama
    como otro que lleva el suyo, antes se decide."""
    marta = "Marta Ferrer;marta@clinicasonrisa.example"
    ventas, productos = "ID externo;Oportunidad;Cliente;Correo del cliente;Importe", "ID externo;Referencia;Nombre;Precio unitario"
    for tipo, cab, hay, otra, salen, campos, valor, queda in (
        ("oportunidades", ventas, (f"100;Renovación web;{marta};500", f"101;Renovación;{marta};900"), (f"100;Renovación;{marta};555", f"101;Renovación;{marta};999"), "RU", ("name", "amount"), "Importe estimado", {"100": "555,00", "101": "999,00"}),
        ("productos", productos, ("1;SIL-A;Silla;50", "2;SIL-B;Mesa;200"), ("1;SIL-B;Silla;55", "2;SIL-C;Mesa;210"), "UU", ("name", "unit", "reference"), "Precio unitario", {"1": "55,00", "2": "210,00"}),
        ("productos", productos, ("3;;Hora técnica;50", "4;;Hora;40"), ("3;;Hora;55", "4;;Hora;45"), "RU", ("name", "unit"), "Precio unitario", {"3": "55,00", "4": "45,00"}),
    ):
        importar(c, tipo, "hay.csv", raw=hoja(cab, *hay))
        a = Asistente(c)
        a.hasta_revisar(tipo, "otra.csv", raw=hoja(cab, *otra))
        r = opciones(a, *campos)
        igual(estados(r), salen, f"{tipo}: " + text(r.text)[-900:])
        if salen == "RU":
            igual(estados(a.revisar([("op", "decidir"), ("n", "2"), ("act", "actualizar")])), "UU", tipo)
        a.confirmar()
        igual({f["ID externo"]: f[valor] for f in filas(c, tipo) if f["ID externo"] in queda}, queda, tipo)


@prueba
def el_codigo_de_otro_registro_se_decide(c):
    """Una sola fila con el código de un registro que ya está, pero de otro, ni se omite ni lo cambia sin decidirlo.
    Lo que se corrige en un registro que lleva su propio código sigue sin preguntar nada."""
    marta, jordi = "Marta Ferrer;marta@clinicasonrisa.example", "Jordi Puig;jordi@tallerespuig.example"
    crear, actualizar = "Si creas uno independiente, la fila entra como nueva, sin ese identificador", "ya está toma los datos de esta fila en los campos marcados en las opciones"
    for tipo, exportado, cab, hay, nueva, corregida, campos, clave, valor, pero, sin in (
        ("facturas", "historico", "Código;Número;Cliente;Fecha de emisión;Total", "{0};N-{0};Marta Ferrer;10/01/2026;1{0}", "7;N-90;Marta Ferrer;10/02/2026;500", "{0};M-{0};Marta Ferrer;10/01/2026;1{0}", ("number", "total"), "Número de factura", "Total", ", y también en el cliente, pero no en el número, en la fecha ni en el total", "pertenece a otra factura"),
        ("oportunidades", "oportunidades", "Código;Oportunidad;Cliente;Correo del cliente;Importe;Fecha de cierre", f"{{0}};Venta {{0}};{marta};1{{0}};01/05/2027", f"7;Tienda 90;{jordi};500;02/05/2027", f"{{0}};Trato {{0}};{marta};1{{0}};01/05/2027", ("name", "amount"), "Oportunidad", "Importe estimado", ", pero no en el cliente, en el nombre, en el importe ni en la fecha de cierre", "pertenece a otra oportunidad"),
        ("productos", "productos", "ID externo;Referencia;Nombre;Precio unitario", "{0};R-{0};Pieza {0};1{0}", "7;R-90;Mesa;500", "{0};S-{0};Pieza {0};1{0}", ("reference", "name", "unit"), "Referencia", "Precio unitario", ", pero no en la referencia, en el nombre ni en el precio", "pertenece a otro producto"),
        ("clientes", "clientes", "Código;Nombre;Empresa;Teléfono", "{0};Persona {0};Firma {0};6000090{0}", "7;Berta Mas;Firma 7;600123123", "{0};Nombre {0};Firma {0};6000090{0}", ("name", "phone"), "Nombre", "Teléfono", ", y también en la empresa, pero no en el nombre ni en el teléfono", "pertenece a otra ficha"),
    ):
        codigos = [str(n) for n in range(7, 19)]
        lista = lambda: {f["ID PulsePyme"] if "ID PulsePyme" in f else f[clave]: (f[clave], f[valor], f["ID externo"]) for f in filas(c, exportado)}
        importar(c, tipo, "hay.csv", raw=hoja(cab, *(hay.format(n) for n in codigos)))
        antes = lista()
        for dup in ("omitir", "completar", "actualizar"):
            a = Asistente(c)
            a.hasta_revisar(tipo, "nueva.csv", raw=hoja(cab, nueva))
            igual(a.mapa()["c0"], "id_externo", tipo)
            r = opciones(a, *campos, dup=dup)
            t = text(r.text)
            igual(re.search(r"^Por decidir (\d+)$", t, re.M)[1], "1", f"{tipo}, {dup}: " + t[-900:])
            contiene(t, f"por el identificador externo{pero}. No es una coincidencia segura: decide tú qué hacer.", tipo)
            contiene(t, crear, tipo)
            contiene(t, actualizar, tipo)
            contiene(t, "Si omites, la fila no se importa.", tipo)
            assert "/datos/lote/" not in a.confirmar().path, f"{tipo}: sin decidir no hay nada que importar"
            a.cancelar()
        igual(lista(), antes, tipo)
        # Aparte, fila a fila o con la opción general: entra sin el código, y el que lo tiene sigue igual.
        for como in ("decidir", "general"):
            a = Asistente(c)
            a.hasta_revisar(tipo, "nueva.csv", raw=hoja(cab, nueva))
            r = a.revisar([("op", "decidir"), ("n", "2"), ("act", "crear")] if como == "decidir" else [("op", "opciones"), ("dup", "omitir"), ("weak", "crear")])
            igual(summary(r.text)["Nuevos"], 1, f"{tipo}, {como}")
            contiene(text(r.text), f"El identificador externo de esta fila {sin} y no se guardará.", tipo)
            lote = a.confirmar().path.split("?")[0]
            ahora = lista()
            igual({k: v for k, v in ahora.items() if k in antes}, antes, f"{tipo}, {como}")
            igual([v[2] for k, v in ahora.items() if k not in antes], [""], f"{tipo}, {como}")
            c.post(lote + "/deshacer", {"confirmo": "1"})
        # Actualizar, si se elige.
        a = Asistente(c)
        a.hasta_revisar(tipo, "nueva.csv", raw=hoja(cab, nueva))
        opciones(a, *campos)
        r = a.revisar([("op", "decidir"), ("n", "2"), ("act", "actualizar")])
        igual(summary(r.text)["Se actualizarán"], 1, tipo)
        lote = a.confirmar().path.split("?")[0]
        igual((len(filas(c, exportado)), next(f[clave] for f in filas(c, exportado) if f["ID externo"] == "7")), (len(antes), nueva.split(";")[1]), tipo)
        c.post(lote + "/deshacer", {"confirmo": "1"})
        # Corregir todos los nombres o referencias no pregunta nada. Con otro número puede ser otra factura del mismo
        # cliente, día e importe: hay que decirlo.
        a = Asistente(c)
        a.hasta_revisar(tipo, "corregida.csv", raw=hoja(cab, *(corregida.format(n) for n in codigos)))
        r = opciones(a, *campos)
        if tipo == "facturas":
            igual(estados(r), "R" * len(codigos))
            r = opciones(a, *campos, own_ids="1")
        s = summary(r.text)
        igual((s["Se actualizarán"], s["Duplicados"], s["Nuevos"]), (len(codigos), 0, 0), f"{tipo}: " + text(r.text)[-900:])
        lote = a.confirmar().path.split("?")[0]
        igual({f["ID externo"]: f[clave] for f in filas(c, exportado) if f["ID externo"]}, {n: corregida.format(n).split(";")[1] for n in codigos}, tipo)
        c.post(lote + "/deshacer", {"confirmo": "1"})
        # Y si se corrige todo a la vez, la casilla dice que el código es de cada uno.
        a = Asistente(c)
        a.hasta_revisar(tipo, "nueva.csv", raw=hoja(cab, nueva))
        r = opciones(a, *campos, own_ids="1")
        igual((summary(r.text)["Se actualizarán"], "[x] Cada registro tiene su propio ID externo" in text(r.text)), (1, True), tipo)
        a.cancelar()


@prueba
def lo_exportado_y_corregido_no_llena_la_revision(c):
    """Exportar, cambiar nombres o referencias y volver a importar no pide decidir nada si cada registro tiene su código.
    Con otro número de factura, basta marcar la casilla."""
    veinte = lambda cab, fila: hoja(cab, *(fila.format(n) for n in range(10, 30)))
    facturas = veinte("ID externo;Serie;Número;Cliente;Fecha de emisión;Base imponible;IVA %;Total", "F-{0};A;{0};Empresa {0};{0}/01/2026;100;21;121")
    productos = veinte("ID externo;Referencia;Nombre;Precio unitario", "P-{0};R-{0};Pieza {0};{0}")
    sin_referencia = veinte("ID externo;Nombre;Precio unitario", "S-{0};Servicio {0};{0}")
    for tipo, exportado, archivo, columna, campo in (
        ("clientes", "clientes", (A / "01-clientes-validos.xlsx").read_bytes(), "Nombre", "name"),
        ("facturas", "historico", facturas, "Número de factura", "number"),
        ("oportunidades", "oportunidades", (A / "25-oportunidades.xlsx").read_bytes(), "Oportunidad", "name"),
        ("productos", "productos", productos, "Nombre", "name"),
        ("productos", "productos", productos, "Referencia", "reference"),
        ("productos", "productos", sin_referencia, "Nombre", "name"),
    ):
        a = Asistente(c)
        a.hasta_revisar(tipo, "hay.xlsx", raw=archivo)
        a.revisar([("op", "opciones"), ("dup", "omitir"), ("weak", "revisar"), ("create_clients", "1")])
        a.confirmar()
        a.cancelar()
        cab, lista = leer_csv(exportar(c, exportado).raw)
        # Sin el identificador de PulsePyme, como si viniera de otro programa.
        cab = [x for x in cab if x != "ID PulsePyme"]
        lista = [f for f in lista if f["ID externo"]]
        assert len(lista) > 4, f"{tipo}: hacen falta registros con su código"
        for f in lista:
            f[columna] = "Otro " + f["ID externo"]
        celda = lambda v: '"' + v.replace('"', '""') + '"'
        a = Asistente(c)
        a.hasta_revisar(tipo, "corregido.csv", raw=hoja(";".join(cab), *(";".join(celda(f[x]) for x in cab) for f in lista)))
        r = opciones(a, campo)
        if tipo == "facturas":
            igual(estados(r), "R" * len(lista))
            r = opciones(a, campo, own_ids="1")
        s = summary(r.text)
        igual((s["Se actualizarán"], s["Duplicados"], s["Nuevos"]), (len(lista), 0, 0), f"{tipo}, {columna}: " + text(r.text)[-900:])
        a.cancelar()
    # Tampoco si cada oportunidad lleva el mismo número que su cliente, como al traer dos tablas numeradas desde uno.
    doce = lambda cab, fila: hoja(cab, *(fila.format(n) for n in range(1, 13)))
    importar(c, "clientes", "doce.csv", raw=doce("ID externo;Nombre;Correo electrónico", "{0};Cliente {0};c{0}@doce.example"))
    importar(c, "oportunidades", "doce.csv", raw=doce("ID externo;Oportunidad;Cliente;Importe", "{0};Venta {0};Cliente {0};1{0}"))
    cab, lista = leer_csv(exportar(c, "oportunidades").raw)
    cab = [x for x in cab if x != "ID PulsePyme"]
    lista = [f for f in lista if f["ID externo"].isdigit()]
    a = Asistente(c)
    a.hasta_revisar("oportunidades", "doce-2.csv", raw=hoja(";".join(cab), *(";".join('"' + (f[x] + " bis" if x == "Oportunidad" else f[x]).replace('"', '""') + '"' for x in cab) for f in lista)))
    igual(estados(opciones(a, "name")), "U" * 12)
    a.cancelar()


@prueba
def dos_proyectos_con_el_mismo_codigo_no_se_juntan(c):
    """Con el mismo ID externo y otro nombre es otro proyecto, y entra sin él. Sin nombre, o con el mismo, la fila sigue
    al suyo."""
    cab = "ID externo;Proyecto;Cliente;Tarea;Horas"
    raw = hoja(cab, "OB;Cocina;Marta Ferrer;Medir;1", "OB;;Marta Ferrer;Pintar;2", "OB;Baño;Marta Ferrer;Alicatar;3", "OB;cocina;Marta Ferrer;Cobrar;4", "OB;;Marta Ferrer;Sellar;5")
    a = Asistente(c)
    r = a.hasta_revisar("proyectos", "obras.csv", raw=raw)
    igual((summary(r.text)["Nuevos"], summary(r.text)["Con errores"]), (5, 0), text(r.text)[-900:])
    igual(text(r.text).count("El identificador externo de esta fila ya lo usa la fila 2 de este archivo y no se guardará."), 1)
    a.confirmar()
    obras = lambda: sorted((p["Proyecto"], p["ID externo"], re.findall(r"[A-Z][a-z]+", p["Tareas"])) for p in filas(c, "proyectos") if p["Proyecto"] in ("Cocina", "Baño", "Jardín"))
    # «Sellar» sigue a la última fila que trae el nombre, que es de la cocina.
    igual(obras(), [("Baño", "", ["Alicatar"]), ("Cocina", "OB", ["Medir", "Pintar", "Cobrar", "Sellar"])])
    # Otro proyecto con ese código, solo en su archivo: se decide.
    a = Asistente(c)
    r = a.hasta_revisar("proyectos", "otra.csv", raw=hoja(cab, "OB;Jardín;Marta Ferrer;Podar;1"))
    contiene(text(r.text), "Coincide con Cocina por el identificador externo, y también en el cliente, pero no en el nombre.")
    r = a.revisar([("op", "decidir"), ("n", "2"), ("act", "crear")])
    contiene(text(r.text), "El identificador externo de esta fila pertenece a otro proyecto y no se guardará.")
    a.confirmar()
    igual([x[:2] for x in obras()], [("Baño", ""), ("Cocina", "OB"), ("Jardín", "")])
    # El mismo archivo otra vez: el del código ya está, y el otro, que entró sin él, también.
    a = Asistente(c)
    r = a.hasta_revisar("proyectos", "obras-2.csv", raw=raw)
    t = text(r.text)
    igual([t.count(f"Coincide con {x}") for x in ("Cocina por el identificador externo.", "Baño por el nombre y el cliente.")], [4, 1], t[-1500:])
    igual(estados(r), "DDDDD")
    a.cancelar()


@prueba
def las_tareas_sin_nombre_no_van_a_otro_proyecto(c):
    """La fila sin nombre es de la última que lo traía. Si esa no entra, tampoco ella, y se dice cuál es."""
    cab = "ID externo;Proyecto;Cliente;Tarea;Fecha de vencimiento"
    mala = hoja(cab, "OB;Cocina;Marta Ferrer;Medir;", "OB;Baño;Marta Ferrer;Alicatar;32/13/2026", "OB;;Marta Ferrer;Sellar;", "OB;;Marta Ferrer;Cobrar;")
    obras = lambda: sorted((p["Proyecto"], re.findall(r"[A-Z][a-z]+", p["Tareas"])) for p in filas(c, "proyectos") if p["Proyecto"] in ("Cocina", "Baño", "Garaje", "Terraza", "Jardín"))
    a = Asistente(c)
    r = a.hasta_revisar("proyectos", "obras.csv", raw=mala)
    igual(estados(r), "NEEE")
    contiene(tarjetas(r)[4][1], "Falta el nombre del proyecto. Por el identificador externo es el de la fila 3, que tiene errores.")
    r = a.revisar([("op", "excluir"), ("n", "3")])
    igual(estados(r), "NXEE")
    contiene(tarjetas(r)[5][1], "es el de la fila 3, que has excluido.")
    # Con la fecha corregida, las tres son del baño.
    a.revisar([("op", "incluir"), ("n", "3")])
    r = a.revisar([("op", "corregir"), ("n", "3"), ("f_vencimiento", "31/12/2026")])
    igual(estados(r), "NNNN")
    a.revisar([("op", "excluir"), ("n", "3")])
    a.confirmar()
    igual(obras(), [("Cocina", ["Medir"])])
    # Si el suyo ya está, se omiten con él. Si está por decidir, al decidirlo van con él.
    importar(c, "proyectos", "garaje.csv", raw=hoja(cab, ";Garaje;Marta Ferrer;Limpiar;"))
    a = Asistente(c)
    r = a.hasta_revisar("proyectos", "mas.csv", raw=hoja(cab, "PX;Terraza;Marta Ferrer;Solar;", "PX;Garaje;Marta Ferrer;Puerta;", "PX;;Marta Ferrer;Motor;", "OB;Jardín;Jordi Puig;Podar;", "OB;;Jordi Puig;Regar;"))
    igual(estados(r), "NDDRR")
    contiene(tarjetas(r)[4][1], "Es del proyecto de la fila 3, que no se importa.")
    contiene(tarjetas(r)[6][1], "Es del proyecto de la fila 5, que está por decidir")
    assert "Cocina" not in tarjetas(r)[6][1], tarjetas(r)[6][1]
    assert "Qué hacer con esta fila" not in tarjetas(r)[6][1], "se decide en la fila que trae el nombre"
    r = a.revisar([("op", "decidir"), ("n", "5"), ("act", "crear")])
    igual(estados(r), "NDDNN")
    a.confirmar()
    igual(obras(), [("Cocina", ["Medir"]), ("Garaje", ["Limpiar"]), ("Jardín", ["Podar", "Regar"]), ("Terraza", ["Solar"])])


@prueba
def un_listado_de_obras_se_vuelve_a_importar_sin_preguntar(c):
    """Seis obras con el mismo código: al volver a importarlas con una más, solo entra la nueva y no se pregunta nada."""
    gente = ["Marta Ferrer", "Jordi Puig", "Lucía Navarro", "Andrés Molina", "Carmen Ortiz", "Pablo Serrano"]
    lista = [f"OB;Obra {n};{q};Medir" for n, q in enumerate(gente)]
    cab = "Código;Proyecto;Cliente;Tarea"
    importar(c, "proyectos", "obras.csv", raw=hoja(cab, *lista))
    antes = len(filas(c, "proyectos"))
    a = Asistente(c)
    r = a.hasta_revisar("proyectos", "obras-2.csv", raw=hoja(cab, *lista, "OB;Terraza;Marta Ferrer;Medir"))
    igual(estados(r), "DDDDDDN")
    a.confirmar()
    igual((len(filas(c, "proyectos")), [p["ID externo"] for p in filas(c, "proyectos") if p["Proyecto"] == "Terraza"]), (antes + 1, [""]))


@prueba
def los_proyectos_de_un_presupuesto_vuelven_a_su_sitio(c):
    """Los que nacen de un presupuesto aceptado se reconocen al volver a subir lo exportado."""
    antes = filas(c, "proyectos")
    de = [p for p in antes if p["Presupuesto de origen"]]
    assert de, "hay proyectos que nacen de un presupuesto"
    for formato in ("csv", "xlsx"):
        a = Asistente(c)
        r = a.hasta_revisar("proyectos", f"exportado.{formato}", raw=exportar(c, "proyectos", formato).raw)
        s = summary(r.text)
        igual((s["Nuevos"], s["Se actualizarán"], s["Con errores"], set(estados(r).replace("I", ""))), (0, 0, 0, {"D"}), text(r.text)[-900:])
        a.cancelar()
    # Con datos que el proyecto no tiene, tampoco: se omite y se dice.
    p = de[0]
    a = Asistente(c)
    r = a.hasta_revisar("proyectos", "otro.csv", raw=hoja("Proyecto;Cliente;Fecha de inicio", f"{p['Proyecto']};{p['Cliente']};01/02/2031"))
    igual(estados(r), "D")
    assert "Importar no cambia los proyectos que ya están en el CRM" in text(r.text)
    a.cancelar()
    igual(filas(c, "proyectos"), antes)


@prueba
def con_el_numero_de_linea_en_el_codigo_solo_entra_lo_nuevo(c):
    """Al mes siguiente hay una fila nueva arriba y todos los números se han corrido: lo que ya estaba se reconoce, se
    elija lo que se elija y aunque se marque la casilla, y no cambia por el vecino."""
    for tipo, exportado, cab, hay, nueva, campos, clave in (
        ("oportunidades", "oportunidades", "ID;Oportunidad;Cliente;Correo del cliente;Importe", ("Web;Marta Ferrer;marta@clinicasonrisa.example;1000", "Tienda;Jordi Puig;jordi@tallerespuig.example;2000", "SEO;Lucía Navarro;lucia@navarroabogados.example;300"), "Logo;Andrés Molina;andres@example.org;99", ("name", "amount"), "Oportunidad"),
        ("facturas", "historico", "ID;Número;Cliente;Fecha de emisión;Total", ("F-12;Lucía Navarro;12/01/2026;300", "F-11;Jordi Puig;11/01/2026;200", "F-10;Marta Ferrer;10/01/2026;100"), "F-13;Andrés Molina;13/01/2026;400", ("number", "name", "date", "total"), "Número de factura"),
        ("productos", "productos", "ID;Referencia;Nombre;Precio unitario", ("N-1;Silla N;10", "N-2;Mesa N;20", "N-3;Banco N;30"), "N-9;Puf N;40", ("reference", "name", "unit"), "Referencia"),
        ("proyectos", "proyectos", "ID;Proyecto;Cliente", ("Cocina N;Marta Ferrer", "Baño N;Jordi Puig", "Garaje N;"), "Jardín N;Marta Ferrer", (), "Proyecto"),
        ("clientes", "clientes", "ID;Nombre;Empresa;Teléfono", ("Rosa Mas;Mas SL;600700001", "Pau Sala;Sala SL;600700002", "Mar Pons;Mas SL;600700003"), "Unai Gil;Mas SL;600700004", ("name", "phone"), "Nombre"),
    ):
        lineas = lambda *datos: hoja(cab, *(f"{n};{x}" for n, x in enumerate(datos, 1)))
        importar(c, tipo, "enero.csv", raw=lineas(*hay))
        columnas = lambda: sorted((f["ID externo"], f[clave], f.get("Cliente", ""), f.get("Total") or f.get("Importe estimado") or f.get("Precio unitario") or f.get("Teléfono", "")) for f in filas(c, exportado))
        antes = columnas()
        for dup in ("omitir", "completar", "actualizar"):
            for casilla in ({}, {"own_ids": "1"}):
                a = Asistente(c)
                r = a.hasta_revisar(tipo, "febrero.csv", raw=lineas(nueva, *hay))
                igual(a.mapa()["c0"], "id_externo", tipo)
                r = a.revisar([("op", "opciones"), ("dup", dup), ("weak", "crear"), ("create_clients", "1")] + [("u", x) for x in campos] + list(casilla.items()))
                igual(estados(r), "NDDD", f"{tipo}, {dup}, {casilla}: {tarjetas(r)}")
                lote = a.confirmar().path.split("?")[0]
                ahora = columnas()
                igual(([x for x in antes if x not in ahora], [x[:2] for x in ahora if x not in antes]), ([], [("", nueva.split(";")[0])]), f"{tipo}, {dup}, {casilla}")
                c.post(lote + "/deshacer", {"confirmo": "1"})
                igual(columnas(), antes, f"{tipo}: al deshacer")


@prueba
def la_gente_de_una_empresa_con_el_codigo_de_su_ficha(c):
    """Con la ficha de la empresa ya en el CRM, sus contactos llevan su código: no se omiten ni la convierten en uno de
    ellos. Y con un código de zona, el listado que crece solo da de alta a los nuevos."""
    cab = "Código;Nombre;Empresa;Correo electrónico;Teléfono"
    importar(c, "clientes", "empresa.csv", raw=hoja("Código;Nombre", "430001;T-Vila SL"))
    for dup in ("omitir", "actualizar"):
        a = Asistente(c)
        a.hasta_revisar("clientes", "contactos.csv", raw=hoja(cab, "430001;Pedro Gil;T-Vila SL;pedro@tvila.example;600800001", "430001;Eva Mas;T-Vila SL;eva@tvila.example;600800002"))
        r = opciones(a, "name", dup=dup)
        igual(estados(r), "RR", dup)
        contiene(tarjetas(r)[2][1], "Coincide con T-Vila SL por el identificador externo, y también en la empresa, pero no en el nombre, en el correo ni en el teléfono.")
        a.cancelar()
    zona = ("Z1;Rosa Mas;600900001", "Z1;Pau Sala;600900002", "Z2;Mar Pons;600900003", "Z2;Pol Vidal;600900004")
    for casilla in ({}, {"own_ids": "1"}):
        a = Asistente(c)
        a.hasta_revisar("clientes", "zona.csv", raw=hoja("Código;Nombre;Teléfono", *zona))
        r = opciones(a, "name", **casilla)
        # El código lo llevan dos personas: no es de ninguna, y se avisa.
        igual(estados(r), "NNNN", casilla)
        for n, otra in ((3, 2), (5, 4)):
            contiene(tarjetas(r)[n][1], f"El identificador externo de esta fila ya lo usa la fila {otra} de este archivo y no se guardará.")
        assert "marca «Cada registro" not in text(r.text), "con otra fila del archivo no resuelve nada"
        a.cancelar()


@prueba
def el_codigo_de_uno_y_los_datos_de_otro_se_deciden(c):
    """Si el código es de un registro y el NIF, la referencia o el nombre llevan a otro que tiene el suyo, no se cambia
    ninguno de los dos sin decidirlo."""
    for tipo, exportado, cab, hay, nuevas, campos, clave, valor, coincide, quedan in (
        ("clientes", "clientes", "Código;Nombre;Empresa;Correo electrónico;Teléfono;NIF/CIF",
         ("C-1;Jordi Vila;Talleres Vila S.L.;jordi@vila.example;600100100;B10000370", "C-2;Ana Gil;Talleres Vila S.L.;ana@vila.example;600100101;"),
         ("C-2;Laura Mas;Talleres Vila S.L.;laura@vila.example;600100199;B10000370",), ("name", "email", "phone"), "Nombre", "Teléfono",
         "Coincide con Ana Gil · Talleres Vila S.L. por el identificador externo, y también en la empresa, pero no en el nombre, en el correo, en el teléfono ni en el NIF.",
         {"C-1": ("Jordi Vila", "600100100"), "C-2": ("Laura Mas", "600100199")}),
        ("productos", "productos", "ID externo;Referencia;Nombre;Precio unitario", ("1;SIL-1;Silla;50", "2;SIL-2;Mesa;200"),
         ("1;SIL-2;Silla de roble;55", "2;SIL-3;Mesa;210"), ("name", "unit", "reference"), "Nombre", "Precio unitario",
         "Coincide con Silla por el identificador externo, pero no en la referencia, en el nombre ni en el precio.",
         {"1": ("Silla de roble", "55,00"), "2": ("Mesa", "210,00")}),
        ("oportunidades", "oportunidades", "ID externo;Oportunidad;Cliente;Correo del cliente;Importe",
         ("OP-1;Mantenimiento;Marta Ferrer;marta@clinicasonrisa.example;100", "OP-2;Mantenimiento;Jordi Puig;jordi@tallerespuig.example;900"),
         ("OP-1;Mantenimiento;Jordi Puig;jordi@tallerespuig.example;150", "OP-2;Mantenimiento;Jordi Puig;jordi@tallerespuig.example;950"), ("name", "amount"), "Oportunidad", "Importe estimado",
         "Coincide con Mantenimiento · Marta Ferrer · Clínica Dental Sonrisa por el identificador externo, y también en el nombre, pero no en el cliente ni en el importe.",
         {"OP-1": ("Mantenimiento", "150,00"), "OP-2": ("Mantenimiento", "950,00")}),
        # La numeración, corrida una posición: la 1 pasa a ser la 2, que ya es otra.
        ("facturas", "historico", "Código;Número;Cliente;Fecha de emisión;Total", ("A;1;Marta Ferrer;10/01/2026;100", "B;2;Jordi Puig;11/01/2026;200"),
         ("A;2;Marta Ferrer;10/01/2026;100", "B;3;Jordi Puig;11/01/2026;200"), ("number", "date", "name", "total"), "Número de factura", "Total",
         "Coincide con 1 · Marta Ferrer por el identificador externo, y también en el cliente, en la fecha y en el total, pero no en el número.",
         {"A": ("2", "100,00"), "B": ("3", "200,00")}),
    ):
        importar(c, tipo, "hay.csv", raw=hoja(cab, *hay))
        lista = lambda: {f["ID externo"]: (f[clave], f[valor]) for f in filas(c, exportado) if f["ID externo"] in quedan}
        antes = lista()
        a = Asistente(c)
        a.hasta_revisar(tipo, "nuevas.csv", raw=hoja(cab, *nuevas))
        r = opciones(a, *campos)
        # Con otro número, una factura se decide siempre.
        salen = "RR" if tipo == "facturas" else "RU"[: len(nuevas)]
        igual(estados(r), salen, f"{tipo}: {tarjetas(r)}")
        contiene(tarjetas(r)[2][1], coincide, tipo)
        a.confirmar()
        a.cancelar()
        igual(lista(), {**antes, **{k: v for k, v in quedan.items() if k == nuevas[-1].split(";")[0] and salen == "RU"}}, tipo)
        # Actualizar cambia el que lleva el código, y no al otro. Una factura no recibe un número hasta que queda libre.
        for _ in range(2 if tipo == "facturas" else 1):
            a = Asistente(c)
            a.hasta_revisar(tipo, "nuevas.csv", raw=hoja(cab, *nuevas))
            opciones(a, *campos)
            for n in range(2, 2 + salen.count("R")):
                a.revisar([("op", "decidir"), ("n", str(n)), ("act", "actualizar")])
            a.confirmar(repetir=True)
        igual(lista(), quedan, tipo)
    # Una factura no recibe el número de otra aunque se elija actualizarla, ni entra aparte con él.
    a = Asistente(c)
    r = a.hasta_revisar("facturas", "ocupado.csv", raw=hoja("Código;Número;Cliente;Fecha de emisión;Total", "A;3;Marta Ferrer;10/01/2026;150"))
    assert "Crear un registro independiente" not in tarjetas(r)[2][1], tarjetas(r)
    opciones(a, "number", "total")
    r = a.revisar([("op", "decidir"), ("n", "2"), ("act", "actualizar")])
    contiene(tarjetas(r)[2][1], "El número de esta fila pertenece a otra factura (3 · Jordi Puig) y no se cambiará.")
    a.confirmar()
    igual({f["ID externo"]: (f["Número de factura"], f["Total"]) for f in filas(c, "historico")}, {"A": ("2", "150,00"), "B": ("3", "200,00")})
    # El correo es de una sola ficha: con el código de otra, no se puede saber cuál es.
    a = Asistente(c)
    r = a.hasta_revisar("clientes", "correo.csv", raw=hoja("Código;Nombre;Correo electrónico", "C-2;Berta Pons;jordi@vila.example"))
    igual(estados(r), "R")
    contiene(tarjetas(r)[2][1], "Esta fila coincide con fichas distintas")
    a.cancelar()


@prueba
def otra_persona_de_la_misma_empresa_no_pisa_a_la_que_ya_esta(c):
    """Ni un nombre a una letra ni la centralita bastan si el correo, el teléfono o el NIF son de otra persona. La razón
    social en la columna del nombre sí es la empresa de la ficha."""
    cab = "Código cliente;Nombre;Empresa;Teléfono;Correo electrónico;NIF/CIF"
    hay = ("C-100;Ana López;Talleres Norte SL;910000001;ana@norte.example;", "C-200;Mario Ruiz;Ruiz Hermanos;600000001;mario@ruiz.example;12345678Z", "C-300;Juan Soler;;600000003;juan@soler.example;", "430001;Jordi Vila;Talleres Vila;600000004;jordi@vila.example;")
    importar(c, "clientes", "hay.csv", raw=hoja(cab, *hay))
    lista = lambda: {f["ID externo"]: (f["Nombre"], f["Teléfono"], f["Correo electrónico"]) for f in filas(c, "clientes") if f["ID externo"]}
    antes = lista()
    nuevas = hoja(cab, "C-100;Pedro Gil;Talleres Norte SL;910000001;pedro@norte.example;", "C-200;María Ruiz;Otra Empresa;699999999;maria@otra.example;", "C-300;Juan Soler Prats;;600000033;prats@soler.example;", "430001;TALLERES VILA, S.L.;;;;",
                  "Z;Eva Sanz;Zeta SL;910000009;eva@zeta.example;", "Z;Luis Mora;Zeta SL;910000009;luis@zeta.example;")
    for dup in ("actualizar", "omitir"):
        a = Asistente(c)
        a.hasta_revisar("clientes", "nuevas.csv", raw=nuevas)
        r = opciones(a, "name", "email", "phone", dup=dup)
        igual(estados(r), "RRR" + ("D" if dup == "omitir" else "U") + "NN", dup)
        t = tarjetas(r)
        contiene(t[2][1], "Coincide con Ana López · Talleres Norte SL por el identificador externo, y también en la empresa y en el teléfono, pero no en el nombre ni en el correo.")
        contiene(t[3][1], "pero no en el nombre, en la empresa, en el correo ni en el teléfono.")
        contiene(t[7][1], "El identificador externo de esta fila ya lo usa la fila 6 de este archivo y no se guardará.")
        assert "Cada registro tiene su propio ID externo" not in t[7][1], "con otra fila del archivo no resuelve nada"
        if dup == "omitir":
            contiene(t[2][1], "marca «Cada registro tiene su propio ID externo» en las opciones")
            a.confirmar()
            igual({k: v for k, v in lista().items() if k in antes}, antes)
        a.cancelar()


@prueba
def los_importes_de_otra_factura_no_se_prestan(c):
    """Una factura exenta con el código de otra se puede decidir, y sus importes son los suyos. Sin total en el archivo se
    comparan los importes que trae."""
    cab = "Código;Serie;Número;Cliente;Fecha de emisión;Base imponible;IVA;IRPF;Total"
    importar(c, "facturas", "hay.csv", raw=hoja(cab, "A;;1;Marta Ferrer;10/01/2026;100;21;;121", "F-10;A;10;Jordi Puig;10/01/2026;100;21;15;106", "F-11;A;11;Acme S.L.;10/01/2026;100;21;15;106"))
    exenta = hoja("Código;Número;Cliente;Fecha de emisión;Base imponible;Importe cobrado;Estado de cobro", "A;4;Jordi Puig;10/02/2026;100;100;Cobrada")
    a = Asistente(c)
    r = a.hasta_revisar("facturas", "exenta.csv", raw=exenta)
    igual(estados(r), "R", str(tarjetas(r)))
    assert "121,00" not in tarjetas(r)[2][1].split("Coincide con")[0], "el total de la otra no es el suyo"
    a.revisar([("op", "decidir"), ("n", "2"), ("act", "crear")])
    a.confirmar()
    igual([(f["Total"], f["Importe cobrado"], f["ID externo"]) for f in filas(c, "historico") if f["Número de factura"] == "4"], [("100,00", "100,00", "")])
    # Cambia el año, y el archivo no trae la retención ni el total. El cliente sin ficha, escrito de otra manera. Si lo
    # que cambia es la serie, puede ser otra factura, y si cambia el año de todas, las de otro año.
    diez, once = "F-10;{};10;Jordi Puig;{};100;21", "F-11;{};11;Acme SL;{};100;21"
    for serie, dia, lista, salen in (("A", "10/01/2025", (diez,), "U"), ("A", "10/01/2025", (once,), "U"), ("B", "10/01/2026", (diez, once), "RR"), ("A", "10/01/2025", (diez, once), "RR")):
        a = Asistente(c)
        a.hasta_revisar("facturas", "serie.csv", raw=hoja("Código;Serie;Número;Cliente;Fecha de emisión;Base imponible;IVA %", *(x.format(serie, dia) for x in lista)))
        igual(estados(opciones(a, "series", "date")), salen)
        a.cancelar()


@prueba
def decidir_y_cambiar_despues_las_opciones(c):
    """Una decisión que ya no se puede tomar da paso al criterio general, y completar un registro sin huecos lo dice."""
    cab = "Código;Número;Cliente;Fecha de emisión;Total"
    importar(c, "facturas", "hay.csv", raw=hoja(cab, "A;1;Marta Ferrer;10/01/2026;121"))
    a = Asistente(c)
    a.hasta_revisar("facturas", "otra.csv", raw=hoja(cab, "A;4;Marta Ferrer;10/02/2026;300"))
    opciones(a, "number", "total")
    igual(estados(a.revisar([("op", "decidir"), ("n", "2"), ("act", "crear")])), "N")
    igual(estados(opciones(a, "number", "total", own_ids="1")), "U")
    a.cancelar()
    importar(c, "clientes", "ana.csv", raw=hoja("Código;Nombre;Correo electrónico", "C-1;Ana López;ana@norte.example"))
    a = Asistente(c)
    a.hasta_revisar("clientes", "berta.csv", raw=hoja("Código;Nombre;Correo electrónico", "C-1;Berta Mas;berta@mas.example"))
    r = a.revisar([("op", "decidir"), ("n", "2"), ("act", "completar")])
    contiene(tarjetas(r)[2][1], "No se cambiará nada: el que ya está no tiene vacío ninguno de estos datos.")
    assert "ya tiene estos datos" not in tarjetas(r)[2][1]
    a.cancelar()


@prueba
def un_listado_que_crece_no_pisa_lo_que_ya_estaba(c):
    """Si el archivo repite el código en registros distintos, el código no dice de quién es la fila: lo nuevo entra
    y el que lo tiene en el CRM no se convierte en otro. Da igual el orden, y que el suyo no venga."""
    factura, venta = "A;{};Marta Ferrer;10/01/2026;{}", "A;{};{};{}"
    marta, jordi = "Marta Ferrer;marta@clinicasonrisa.example", "Jordi Puig;jordi@tallerespuig.example"
    for tipo, exportado, cab, hay, otra, campos, clave, valor in (
        ("facturas", "historico", "Código;Número;Cliente;Fecha de emisión;Total", (factura.format(1, 100), factura.format(2, 200)), factura.format(3, 300), ("number", "total"), "Número de factura", "Total"),
        ("oportunidades", "oportunidades", "Código;Oportunidad;Cliente;Correo del cliente;Importe", (venta.format("Web", marta, 100), venta.format("App", marta, 200)), venta.format("Tienda", jordi, 300), ("name", "amount"), "Oportunidad", "Importe estimado"),
    ):
        registros = lambda: sorted((f[clave], f["Cliente"], f[valor], f["ID externo"]) for f in filas(c, exportado) if f[clave] in ("1", "2", "3", "4", "Web", "App", "Tienda", "Tienda 2"))
        importar(c, tipo, "enero.csv", raw=hoja(cab, *hay))
        antes = registros()
        igual((len(antes), sum(x[3] == "A" for x in antes)), (2, 1), tipo)
        cuarta = otra.replace(";3;", ";4;").replace("Tienda", "Tienda 2")
        for caso, datos, nuevas in (("crece", hay + (otra,), 1), ("la nueva, primero", (otra,) + hay, 1), ("solo las nuevas", (otra, cuarta), 2)):
            for dup in ("omitir", "completar", "actualizar"):
                a = Asistente(c)
                a.hasta_revisar(tipo, "febrero.csv", raw=hoja(cab, *datos))
                r = opciones(a, *campos, dup=dup)
                s = summary(r.text)
                igual((s["Nuevos"], s["Se actualizarán"]), (nuevas, 0), f"{tipo}, {caso}, {dup}: " + text(r.text)[-900:])
                contiene(text(r.text), f"El identificador externo de esta fila pertenece a otra {tipo[:-1] if tipo == 'facturas' else 'oportunidad'} y no se guardará.", caso)
                lote = a.confirmar().path.split("?")[0]
                ahora = registros()
                igual(([x for x in ahora if x in antes], len(ahora)), (antes, 2 + nuevas), f"{tipo}, {caso}, {dup}")
                c.post(lote + "/deshacer", {"confirmo": "1"})
                igual(registros(), antes, f"{tipo}, {caso}: al deshacer")
    # Productos: dos referencias son dos productos, aunque se llamen igual que uno anterior que no la tiene.
    r = importar(c, "productos", "sillas.csv", raw=hoja("ID externo;Referencia;Nombre;Precio unitario", "A;;Taburete;10", "A;S-1;Taburete;20", "A;S-2;Taburete;30"))
    igual([(f["Referencia"], f["Precio unitario"], f["ID externo"]) for f in filas(c, "productos") if f["Nombre"] == "Taburete"], [("", "10,00", "A"), ("S-1", "20,00", ""), ("S-2", "30,00", "")])


@prueba
def las_fichas_de_una_empresa_comparten_su_nif(c):
    """Dos fichas que ya estaban reciben el mismo NIF; otra persona que lo trae entra, y se avisa."""
    nif, cab = "77008980N", "Nombre;Empresa;Correo electrónico;NIF"
    con_nif = lambda: sorted(f["Nombre"] for f in filas(c, "clientes") if f["NIF/CIF"])
    por_correo = ("Marta;;marta@clinicasonrisa.example", "Jordi;;jordi@tallerespuig.example")
    # Sin correo se reconocen por el nombre y la empresa.
    por_nombre = ("Marta Ferrer;Clínica Dental Sonrisa;", "Jordi Puig;Talleres Puig e Hijos;")
    for caso, datos in (("por el correo", por_correo), ("por el nombre", por_nombre)):
        archivo = hoja(cab, *(f"{x};{nif}" for x in datos + ("Persona Nueva;;",)))
        a = Asistente(c)
        a.hasta_revisar("clientes", "nif.csv", raw=archivo)
        r = opciones(a, "tax")
        s = summary(r.text)
        igual((s["Se actualizarán"], s["Nuevos"], s["Duplicados"]), (2, 1, 0), f"{caso}: " + text(r.text)[-900:])
        contiene(tarjetas(r)[4][1], "El NIF de esta fila también lo trae la fila 2 de este archivo. Comprueba que sean de la misma empresa.", caso)
        lote = a.confirmar().path.split("?")[0]
        igual(con_nif(), ["Jordi Puig", "Marta Ferrer", "Persona Nueva"], caso)
        # Una tercera ficha de la empresa, reconocida por su correo, también lo recibe.
        a = Asistente(c)
        a.hasta_revisar("clientes", "otra.csv", raw=hoja(cab, f"Lucía;;lucia@navarroabogados.example;{nif}"))
        r = opciones(a, dup="completar")
        contiene(text(r.text), "El NIF de esta fila también lo tiene otra ficha", caso)
        otro = a.confirmar().path.split("?")[0]
        igual(con_nif(), ["Jordi Puig", "Lucía Navarro", "Marta Ferrer", "Persona Nueva"], caso)
        for x in (otro, lote):
            c.post(x + "/deshacer", {"confirmo": "1"})
        igual(con_nif(), [], caso)


@prueba
def un_guion_no_es_un_identificador(c):
    """Con un guion, o solo signos, en «ID externo» o «Referencia», una fila no se confunde con otra ni la pisa."""
    # Un registro que ya lo tiene guardado, como los que dejaban las versiones anteriores.
    igual(c.post("/guardar", dict(op="producto", text="Con guion", price="5", rate=21, reference="-")).status, 303)
    for tipo, cab, fila, campos in (
        ("productos", "Referencia;Nombre;Precio unitario;ID externo", "{0};{1};10;{0}", ("name", "unit")),
        ("clientes", "ID externo;Nombre", "{0};{1}", ("name",)),
        ("proyectos", "ID externo;Proyecto", "{0};{1}", ()),
        ("oportunidades", "ID externo;Oportunidad;Cliente;Correo del cliente", "{0};{1};Marta Ferrer;marta@clinicasonrisa.example", ("name",)),
        ("facturas", "ID externo;Número;Cliente;Fecha de emisión;Total", "{0};{1};Marta Ferrer;10/01/2026;121", ("number",)),
    ):
        antes = filas(c, {"facturas": "historico"}.get(tipo, tipo))
        for n, signos in enumerate(("-", "...")):
            a = Asistente(c)
            a.hasta_revisar(tipo, f"guion-{n}.csv", raw=hoja(cab, *(fila.format(signos, f"{x} {n}") for x in ("Uno", "Dos"))))
            r = opciones(a, *campos)
            igual(summary(r.text)["Nuevos"], 2, f"{tipo} con «{signos}»: " + text(r.text)[-700:])
            a.confirmar()
        ahora = filas(c, {"facturas": "historico"}.get(tipo, tipo))
        igual(len(ahora), len(antes) + 4, tipo)
        igual([f for f in antes if f not in ahora], [], f"{tipo}: lo que había sigue igual")
        igual({f["ID externo"] for f in ahora if f not in antes}, {""}, tipo)


@prueba
def vaciar_el_importe_de_una_oportunidad(c):
    """«Se vaciará» también es verdad en el importe y en la probabilidad."""
    cab, marta = "Oportunidad;Cliente;Correo del cliente;Importe;Probabilidad %", "Marta Ferrer;marta@clinicasonrisa.example"
    importar(c, "oportunidades", "v.csv", raw=hoja(cab, f"Reforma;{marta};500;80"))
    venta = lambda: next((f["Importe estimado"], f["Probabilidad %"]) for f in filas(c, "oportunidades") if f["Oportunidad"] == "Reforma")
    a = Asistente(c)
    a.hasta_revisar("oportunidades", "vacia.csv", raw=hoja(cab, f"Reforma;{marta};;"))
    r = opciones(a, "amount", "prob", clear="1")
    igual(text(r.text).count("Se vaciará"), 2)
    lote = a.confirmar().path.split("?")[0]
    igual(venta(), ("0,00", "0"))
    contiene(text(c.get(lote).text), "Importe estimado: 500,00 € → 0,00 €")
    c.post(lote + "/deshacer", {"confirmo": "1"})
    igual(venta(), ("500,00", "80"))


@prueba
def lo_que_no_viene_no_cambia_lo_que_hay(c):
    """Un dato sin columna, o con la celda vacía, no pone su valor por defecto en un registro que ya está."""
    marta = "Marta Ferrer;marta@clinicasonrisa.example"
    importar(c, "productos", "p.csv", raw=hoja("Referencia;Nombre;Precio unitario;IVA %;Activo", "REF-1;Servicio;100;4;No"))
    importar(c, "oportunidades", "v.csv", raw=hoja("Oportunidad;Cliente;Correo del cliente;Estado;Importe;Probabilidad %", f"Reforma;{marta};Ganada;500;80"))
    importar(c, "facturas", "f.csv", raw=hoja("Número;Cliente;Fecha de emisión;Base imponible;IVA;Retención IRPF;Total;Estado de cobro;Importe cobrado", "H-1;Marta Ferrer;10/01/2026;1000;210;150;1060;Pendiente;100", "A-1;Marta Ferrer;10/01/2026;;;;121;Anulada;"))
    producto, venta, factura = "Referencia;Nombre;Precio unitario", "Oportunidad;Cliente;Correo del cliente", "Número;Cliente;Fecha de emisión"
    for tipo, exportado, buscado, campos, cab, fila in (
        ("productos", "productos", ("Referencia", "REF-1"), ("name", "unit", "rate", "active"), producto, "REF-1;Servicio;100"),
        ("productos", "productos", ("Referencia", "REF-1"), ("name", "unit", "rate", "active"), producto + ";IVA %;Activo", "REF-1;Servicio;100;;"),
        ("oportunidades", "oportunidades", ("Oportunidad", "Reforma"), ("name", "status", "amount", "prob"), venta, f"Reforma;{marta}"),
        ("oportunidades", "oportunidades", ("Oportunidad", "Reforma"), ("name", "status"), venta + ";Estado", f"Reforma;{marta};"),
        # El nombre de la ficha, que en una nueva puede ser el de la empresa.
        ("clientes", "clientes", ("ID PulsePyme", "1"), ("name", "company", "stage"), "Empresa;Correo electrónico", "Clínica Dental Sonrisa;marta@clinicasonrisa.example"),
        # Ni el de los apellidos solos.
        ("clientes", "clientes", ("ID PulsePyme", "1"), ("name", "company"), "Nombre;Apellidos;Correo electrónico", ";Ferrer;marta@clinicasonrisa.example"),
        ("clientes", "clientes", ("ID PulsePyme", "1"), ("name", "company"), "Apellidos;Correo electrónico;Empresa", "Ferrer;marta@clinicasonrisa.example;Clínica Dental Sonrisa"),
        # El total, sin el IVA o sin la retención. Lo cobrado, si solo dice que está pendiente.
        ("facturas", "historico", ("Número de factura", "H-1"), ("base", "vat", "withheld", "total", "state", "paid"), factura + ";Base imponible", "H-1;Marta Ferrer;10/01/2026;1000"),
        ("facturas", "historico", ("Número de factura", "H-1"), ("base", "vat", "withheld", "total", "state", "paid"), factura + ";Base imponible;IVA", "H-1;Marta Ferrer;10/01/2026;1000;210"),
        ("facturas", "historico", ("Número de factura", "H-1"), ("base", "vat", "withheld", "total", "state", "paid"), factura + ";Total;Estado de cobro", "H-1;Marta Ferrer;10/01/2026;1060;Pendiente"),
        ("facturas", "historico", ("Número de factura", "H-1"), ("base", "vat", "withheld", "total", "state", "paid"), factura + ";Total;IVA %", "H-1;Marta Ferrer;10/01/2026;1060;21"),
        ("facturas", "historico", ("Número de factura", "H-1"), ("base", "vat", "withheld", "total", "state", "paid"), factura + ";Base imponible;Total", "H-1;Marta Ferrer;10/01/2026;1000;1060"),
        # Una anulada, si no dice el estado. Su saldo es cero, pero no por haberla cobrado.
        ("facturas", "historico", ("Número de factura", "A-1"), ("state", "paid"), factura + ";Total;Importe cobrado", "A-1;Marta Ferrer;10/01/2026;121;0"),
        ("facturas", "historico", ("Número de factura", "A-1"), ("state", "paid"), factura + ";Total;Estado de cobro;Importe cobrado", "A-1;Marta Ferrer;10/01/2026;121;;0"),
        ("facturas", "historico", ("Número de factura", "A-1"), ("state", "paid"), factura + ";Total;Saldo pendiente", "A-1;Marta Ferrer;10/01/2026;121;0"),
    ):
        registro = lambda: next(f for f in filas(c, exportado) if f[buscado[0]] == buscado[1])
        antes = registro()
        for casillas in ({}, {"clear": "1"}):
            a = Asistente(c)
            a.hasta_revisar(tipo, "otra.csv", raw=hoja(cab, fila))
            r = opciones(a, *campos, **casillas)
            s = summary(r.text)
            igual((s["Se actualizarán"], s["Con errores"]), (0, 0), f"{cab} {casillas}: " + text(r.text)[-700:])
            a.confirmar()
            a.cancelar()
            igual(registro(), antes, f"{cab} {casillas}")
    # Un producto nuevo sí lleva el IVA elegido, y una oportunidad nueva nace abierta.
    a = Asistente(c)
    a.hasta_revisar("productos", "nuevo.csv", raw=hoja(producto, "REF-9;Nuevo;10"))
    contiene(text(opciones(a, "rate", rate="10").text), "IVA de los productos nuevos si la fila no lo indica")
    a.confirmar()
    nuevo = next(f for f in filas(c, "productos") if f["Referencia"] == "REF-9")
    igual((nuevo["IVA %"], nuevo["Activo"]), ("10", "Sí"))
    importar(c, "oportunidades", "nueva.csv", raw=hoja(venta, f"Otra;{marta}"))
    igual(next(f for f in filas(c, "oportunidades") if f["Oportunidad"] == "Otra")["Estado"], "Abierta")


@prueba
def los_importes_de_una_factura_que_ya_esta(c):
    """El total que falta se calcula si se sabe el IVA; si no, se conserva y se avisa. Y cuadra con lo que consta."""
    cab = "Número;Cliente;Fecha de emisión;"
    fila = "{};Marta Ferrer;10/01/2026;{}"
    importar(c, "facturas", "f.csv", raw=hoja(cab + "Total;Estado de cobro", fila.format("B-1", "500;Pendiente"), fila.format("B-2", "500;Pendiente"), fila.format("B-3", "500;Pendiente")))
    importar(c, "facturas", "g.csv", raw=hoja(cab + "Base imponible;IVA;Retención IRPF;Total;Estado de cobro", fila.format("C-1", "1000;210;150;1060;Pendiente"), fila.format("C-2", "1000;210;150;1060;Pendiente")))
    calculado = "Total: no viene en el archivo y se calcula como base + IVA − IRPF = 1.210,00 €."
    conservado = "Total: no viene en el archivo y, sin el IVA, no se puede calcular. Se conserva el que tiene la factura, 500,00 €"
    retenido = "Total: el archivo dice 1.210,00 €, pero con el IVA o la retención que ya tiene la factura y el archivo no trae serían 1.060,00 €."
    for numero, columnas, datos, dice, queda in (
        # Solo se sabía el total. Sin columna de IRPF, porque no hay retención. Ya hay desglose que enseñar.
        ("B-1", "Base imponible;IVA;Estado de cobro", "1000;210;Cobrada", calculado, ("1210,00", "Cobrada", "1210,00")),
        ("B-2", "Base imponible", "1000", conservado, ("500,00", "Pendiente", "0,00")),
        ("B-3", "Base imponible;Total", "1000;1210", "", ("1210,00", "Pendiente", "0,00")),
        # Con el IVA y la retención que ya constan, cuadra.
        ("C-1", "Base imponible;Total;Estado de cobro", "1000;1060;Cobrada", "", ("1060,00", "Cobrada", "1060,00")),
        ("C-2", "Base imponible;IVA;Total", "1000;210;1210", retenido, ("1210,00", "Pendiente", "0,00")),
    ):
        a = Asistente(c)
        a.hasta_revisar("facturas", "otra.csv", raw=hoja(cab + columnas, fila.format(numero, datos)))
        r = opciones(a, "base", "vat", "withheld", "total", "state", "paid")
        s, t = summary(r.text), text(r.text)
        igual((s["Se actualizarán"], s["Con errores"]), (1, 0), f"{numero}: " + t[-700:])
        contiene(t, dice, numero)
        igual("Total: " in t, bool(dice), f"{numero}: aviso del total")
        a.confirmar()
        f = next(f for f in filas(c, "historico") if f["Número de factura"] == numero)
        igual((f["Total"], f["Estado de cobro"], f["Importe cobrado"]), queda, numero)
    desglose = {f["Número de factura"]: (f["Base imponible"], f["IVA"]) for f in filas(c, "historico")}
    igual(desglose, {"B-1": ("1000,00", "210,00"), "B-2": ("", ""), "B-3": ("", ""), "C-1": ("1000,00", "210,00"), "C-2": ("1000,00", "210,00")}, "sin el IVA no hay desglose")


@prueba
def el_desglose_de_una_factura_que_no_lo_tenia(c):
    """Con la base y el IVA, lleguen juntos o uno a uno, se ven en la pantalla y en la exportación."""
    cab, fila = "Número;Cliente;Fecha de emisión;", "{};Marta Ferrer;10/01/2026;{}"
    importar(c, "facturas", "f.csv", raw=hoja(cab + "Total", *(fila.format(f"B-{n}", 1210) for n in (1, 2, 3))))
    desglose_de = lambda numero: next((f["Base imponible"], f["IVA"], f["Retención IRPF"]) for f in filas(c, "historico") if f["Número de factura"] == numero)
    pantalla_de = lambda numero: re.search(rf"<b>{numero}</b>.*?data-l='Base'>(.*?)</td>.*?data-l='IVA'>(.*?)</td>", c.get("/historico").text, re.S).groups()
    desglose, pantalla = (lambda n: desglose_de(f"B-{n}")[:2]), (lambda n: pantalla_de(f"B-{n}"))
    igual(pantalla(1), ("—", "—"))
    completo = ("Base imponible;IVA;Total", "1000;210;1210")
    for n, pasos in (
        (1, ((completo, dict(dup="actualizar")),)),
        (2, ((completo, dict(dup="completar")),)),
        (3, ((("Base imponible;Total", "1000;1210"), {}), (("IVA;Total", "210;1210"), {}))),
    ):
        for (columnas, datos), criterio in pasos:
            igual(desglose(n), ("", ""), f"B-{n}")
            a = Asistente(c)
            a.hasta_revisar("facturas", "g.csv", raw=hoja(cab + columnas, fila.format(f"B-{n}", datos)))
            r = opciones(a, "base", "vat", **criterio)
            igual(summary(r.text)["Se actualizarán"], 1, f"B-{n}")
            lote = a.confirmar().path.split("?")[0]
        igual(desglose(n), ("1000,00", "210,00"), f"B-{n}")
        igual(pantalla(n), ("1.000,00 €", "210,00 €"), f"B-{n}")
        contiene(text(c.get(lote).text), "Desglose: No → Sí")
    c.post(lote + "/deshacer", {"confirmo": "1"})
    igual(desglose(3), ("", ""), "al deshacer")
    # Si con la base y el IVA no sale el total que se conserva, no se enseñan, y lo exportado se puede volver a importar.
    importar(c, "facturas", "r.csv", raw=hoja(cab + "Total", fila.format("R-1", 1060), fila.format("R-2", 500), fila.format("R-3", 1060)))
    for numero, columnas, datos, criterio, total, queda in (
        ("R-1", "Base imponible;IVA", "1000;210", dict(dup="completar"), "1060,00", ("", "")),
        ("R-2", "Base imponible;IVA;Total", "1000;210;1210", dict(dup="actualizar"), "500,00", ("", "")),
        ("R-3", "Base imponible;IVA;Retención IRPF", "1000;210;150", dict(dup="completar"), "1060,00", ("1000,00", "210,00")),
    ):
        a = Asistente(c)
        a.hasta_revisar("facturas", "s.csv", raw=hoja(cab + columnas, fila.format(numero, datos)))
        r = opciones(a, "base", "vat", **criterio)
        aviso = f"Total: la factura queda con {total.replace("1060", "1.060")} €, pero su base + IVA − IRPF suma 1.210,00 €. El desglose no se enseñará mientras no cuadre."
        igual(aviso in text(r.text), queda == ("", ""), f"{numero}: " + text(r.text)[-700:])
        a.confirmar()
        igual(next((f["Base imponible"], f["IVA"], f["Total"]) for f in filas(c, "historico") if f["Número de factura"] == numero), (*queda, total), numero)
    # La base y el IVA constaban: en cuanto cuadran con el total se enseñan, aunque la fila no los traiga.
    a = Asistente(c)
    a.hasta_revisar("facturas", "t.csv", raw=hoja(cab + "Total", fila.format("R-1", 1210)))
    assert "Desglose" not in text(opciones(a, "total").text)
    a.confirmar()
    igual((desglose_de("R-1"), pantalla_de("R-1")), (("1000,00", "210,00", "0,00"), ("1.000,00 €", "210,00 €")))
    # Y lo exportado, sin tocar, sigue sin cambiar nada.
    a = Asistente(c)
    r = a.hasta_revisar("facturas", "exportado.csv", raw=exportar(c, "historico").raw)
    igual((summary(r.text)["Con errores"], summary(r.text)["Duplicados"]), (0, len(filas(c, "historico"))), text(r.text)[-900:])
    igual(estados(opciones(a, "base", "vat", "withheld", "total")), "D" * len(filas(c, "historico")))


@prueba
def oportunidades_que_ya_comparten_identificador(c):
    """Las que tienen el mismo ID externo se actualizan cada una por su lado."""
    cab = "Oportunidad;Cliente;Correo del cliente;ID externo;Importe"
    marta, jordi = "Marta Ferrer;marta@clinicasonrisa.example", "Jordi Puig;jordi@tallerespuig.example"
    importar(c, "oportunidades", "dos.csv", raw=hoja(cab, f"Una;{marta};OP-1;100", f"Otra;{jordi};OP-2;200"))
    datos = copia(c)
    igual(datos.count(b'"ext":"OP-2"'), 1)
    n = restaurar(datos.replace(b'"ext":"OP-2"', b'"ext":"OP-1"'))
    try:
        entrar(n)
        a = Asistente(n)
        a.hasta_revisar("oportunidades", "otra.csv", raw=hoja(cab, f"Una;{marta};OP-1;150", f"Otra;{jordi};OP-1;250"))
        r = opciones(a, "name", "amount")
        igual(summary(r.text)["Se actualizarán"], 2, text(r.text)[-700:])
        contiene(text(r.text), "por el identificador externo")
        a.confirmar()
        ventas = {(f["Oportunidad"], f["Cliente"], f["Importe estimado"]) for f in filas(n, "oportunidades") if f["ID externo"]}
        igual(ventas, {("Una", "Marta Ferrer", "150,00"), ("Otra", "Jordi Puig", "250,00")})
    finally:
        n.close()


@prueba
def lo_que_no_cabe_no_pisa_las_observaciones(c):
    """Lo que no cabe en su campo se anota en una ficha nueva, pero nunca encima de lo que ya hay escrito."""
    igual(c.post("/guardar", dict(op="perfil", id=1, notes="Notas valiosas")).status, 303)
    notas = lambda: next(f for f in filas(c, "clientes") if f["ID PulsePyme"] == "1")["Observaciones"]
    a = Asistente(c)
    a.hasta_revisar("clientes", "correos.csv", raw=hoja("Nombre;Correo electrónico;Teléfono", "Marta Ferrer;marta@clinicasonrisa.example, segundo@x.example;699111222", "Jordi Puig;jordi@tallerespuig.example, tercero@x.example;600 222 333"))
    r = opciones(a, "phone", "notes")
    s = summary(r.text)
    igual((s["Se actualizarán"], s["Duplicados"]), (1, 1), "una fila sin nada que cambiar no es una actualización")
    r = a.confirmar()
    igual(notas(), "Notas valiosas")
    i = informe(c, r.path.split("?")[0])
    contiene(i[2][1], "No importado · Otros correos: segundo@x.example")
    contiene(i[3][1], "tercero@x.example")
    contiene(text(r.text), "Otros correos: segundo@x.example", "también en la ficha de la importación")
    # Lo mismo con un dato incorrecto de una oportunidad.
    ventas = lambda: {o["Oportunidad"]: o["Observaciones"] for o in filas(c, "oportunidades")}
    cab = "Oportunidad;Cliente;Correo del cliente;Fecha prevista de cierre;Observaciones;Importe"
    importar(c, "oportunidades", "ventas.csv", raw=hoja(cab, "Reforma;Marta Ferrer;marta@clinicasonrisa.example;01/03/2027;Llamar en enero;100"))
    a = Asistente(c)
    a.hasta_revisar("oportunidades", "ventas-2.csv", raw=hoja("Oportunidad;Cliente;Correo del cliente;Fecha prevista de cierre;Importe", "Reforma;Marta Ferrer;marta@clinicasonrisa.example;en primavera;200", "Tienda;Marta Ferrer;marta@clinicasonrisa.example;en otoño;300"))
    opciones(a, "amount", "notes", lenient="1")
    # Sin código y con otro importe puede ser otra: se decide.
    r = a.revisar([("op", "decidir"), ("n", "2"), ("act", "actualizar")])
    igual((summary(r.text)["Se actualizarán"], summary(r.text)["Nuevos"]), (1, 1))
    r = a.confirmar()
    igual(ventas(), {"Reforma": "Llamar en enero", "Tienda": "No importado · Fecha prevista de cierre: en otoño"})
    contiene(informe(c, r.path.split("?")[0])[2][1], "No importado · Fecha prevista de cierre: en primavera")


@prueba
def dato_opcional_incorrecto(c):
    """La casilla que importa filas con un dato incorrecto: el dato no entra y su valor queda en el informe."""
    a = Asistente(c)
    r = a.hasta_revisar("clientes", "malos.csv", raw=hoja("Nombre;NIF;Código postal;Teléfono", "Ana Mal;12345678A;1;a voces", "Berta Bien;;08001;600 700 800"))
    igual((summary(r.text)["Con errores"], summary(r.text)["Nuevos"]), (1, 1), "sin la casilla, la fila no entra")
    r = opciones(a, dup="omitir", lenient="1")
    igual((summary(r.text)["Con errores"], summary(r.text)["Nuevos"]), (0, 2))
    contiene(text(r.text), "el valor original queda en el informe de la importación")
    r = a.confirmar()
    lote = r.path.split("?")[0]
    ana = next(f for f in filas(c, "clientes") if f["Nombre"] == "Ana Mal")
    igual((ana["NIF/CIF"], ana["Código postal"], ana["Teléfono"]), ("", "", ""))
    igual(ana["Observaciones"], "No importado · Teléfono: a voces", "lo fiscal no se anota donde lo ve más gente")
    linea = "NIF/CIF: 12345678A; Código postal: 1; Teléfono: a voces"
    por_orden = lambda t: sorted(t.replace("No importado · ", "").split("; "))
    i = informe(c, lote)
    igual((len(i), i[2][0], por_orden(i[2][1])), (2, "Creado", por_orden(linea)), "una línea por fila")
    contiene(text(r.text), "Filas importadas sin algún dato")
    contiene(text(r.text), "NIF/CIF: 12345678A")
    c.post(lote + "/deshacer", {"confirmo": "1"})
    i = informe(c, lote)
    igual((i[2][0], por_orden(i[2][1])), ("Importada sin algún dato", por_orden(linea)), "se conserva al deshacer")
    # Un proyecto no tiene observaciones: el informe es el único sitio.
    b = Asistente(c)
    b.hasta_revisar("proyectos", "obras.csv", raw=hoja("Proyecto;Cliente;NIF del cliente;Presupuesto;Tarea;Horas", "Obra;Marta Ferrer;12345678A;mil euros;Medir;1", "Obra;Marta Ferrer;;;Pintar;muchas"))
    r = opciones(b, dup="omitir", lenient="1")
    igual(summary(r.text)["Con errores"], 0, text(r.text)[:600])
    r = b.confirmar()
    i = informe(c, r.path.split("?")[0])
    contiene(i[2][1], "Presupuesto: mil euros")
    contiene(i[2][1], "NIF del cliente: 12345678A")
    contiene(i[3][1], "muchas", "tampoco se pierde el de una fila que solo añade una tarea")
    contiene(text(r.text), "Presupuesto: mil euros")
    obra = next(p for p in filas(c, "proyectos") if p["Proyecto"] == "Obra")
    assert "mil euros" not in " ".join(obra.values()), obra


@prueba
def un_dato_que_no_se_entiende_no_vacia_el_que_hay(c):
    """Vaciar es para las celdas vacías: un dato mal escrito, o que el archivo no trae, conserva el del CRM."""
    igual(c.post("/guardar", dict(op="perfil", id=4, tax="12345678Z", phone2="600 100 100", site="https://labrasa.example")).status, 303)
    igual(c.post("/guardar", dict(op="asignar", id=4, name=REP)).status, 303)
    datos = lambda: {k: v for k, v in next(f for f in filas(c, "clientes") if f["ID PulsePyme"] == "4").items() if k in ("Teléfono", "Teléfono 2", "NIF/CIF", "Responsable", "Página web", "Ciudad")}
    antes = datos()
    assert all(v for k, v in antes.items() if k != "Ciudad"), antes
    cab = "ID PulsePyme;Nombre;Teléfono;Teléfono 2;NIF;Responsable;Página web"
    campos = ("phone", "phone2", "tax", "assigned", "site")
    a = Asistente(c)
    a.hasta_revisar("clientes", "malos.csv", raw=hoja(cab, "4;Andrés Molina;no-tiene;;MALO;nadie-asi;#N/A"))
    r = opciones(a, *campos, lenient="1", clear="1")
    contiene(text(r.text), "«no-tiene»")
    igual(text(r.text).count("Se vaciará"), 1, "solo el teléfono 2, que llega vacío")
    r = a.confirmar()
    igual(datos(), antes | {"Teléfono 2": ""})
    c.post(r.path.split("?")[0] + "/deshacer", {"confirmo": "1"})
    igual(datos(), antes)
    # Una factura: ni lo mal escrito, ni lo que no viene, ni una celda vacía sin la casilla ponen a cero lo que hay.
    cab = "Número;Cliente;Fecha de emisión;Total"
    mas = "Base imponible;IVA;Estado de cobro;Importe cobrado;Fecha de vencimiento"
    importar(c, "facturas", "vieja.csv", raw=hoja(f"{cab};{mas}", "H-1;Marta Ferrer;10/01/2026;1210;1000;210;Cobrada;1210;10/02/2026", "H-2;Marta Ferrer;10/01/2026;1210;1000;210;Pendiente;100;10/02/2026"))
    facturas = lambda: {f["Número de factura"]: tuple(f[k] for k in ("Base imponible", "IVA", "Estado de cobro", "Importe cobrado", "Fecha de vencimiento")) for f in filas(c, "historico")}
    antes = facturas()
    igual(antes["H-2"], ("1000,00", "210,00", "Pendiente", "100,00", "2026-02-10"))
    campos = ("base", "vat", "state", "paid", "due")
    for caso, cabecera, resto, casillas in (
        ("no viene", cab, "", {}),
        ("no viene, y se vacía", cab, "", dict(clear="1")),
        ("vacío", f"{cab};{mas}", ";;;;;", {}),
        ("mal escrito", f"{cab};{mas}", ";mil;poco;;muchos;ayer", dict(lenient="1")),
        ("mal escrito, y se vacía", f"{cab};{mas}", ";mil;poco;Pendiente;muchos;ayer", dict(lenient="1", clear="1")),
    ):
        a = Asistente(c)
        a.hasta_revisar("facturas", "otra.csv", raw=hoja(cabecera, *(f"{n};Marta Ferrer;10/01/2026;1210{resto}" for n in ("H-1", "H-2"))))
        r = opciones(a, *campos, **casillas)
        igual(summary(r.text)["Se actualizarán"], 0, caso)
        a.confirmar()
        a.cancelar()
        igual(facturas(), antes, caso)
    a = Asistente(c)
    a.hasta_revisar("facturas", "vaciar.csv", raw=hoja(f"{cab};{mas}", "H-2;Marta Ferrer;10/01/2026;1210;;;;;"))
    opciones(a, *campos, clear="1")
    a.confirmar()
    igual(facturas()["H-2"], ("0,00", "0,00", "Pendiente", "0,00", ""), "con la casilla, lo que llega vacío sí se vacía")


# ── Otros tipos de datos ─────────────────────────────────────────────────────


@prueba
def oportunidades(c):
    """Las oportunidades se asocian a su cliente; los que faltan se crean solo si se pide."""
    importar(c, "clientes", A / "01-clientes-validos.xlsx")
    a = Asistente(c)
    r = a.hasta_revisar("oportunidades", A / "25-oportunidades.xlsx")
    s = summary(r.text)
    assert s["Con errores"] >= 1, "el cliente que no existe debe avisarse"
    contiene(text(r.text), "no encuentro a «Cliente Nuevo")
    r = a.revisar([("op", "opciones"), ("dup", "omitir"), ("weak", "revisar"), ("create_clients", "1"), ("move_stage", "1")])
    igual(summary(r.text)["Con errores"], 0)
    r = a.confirmar()
    ops = filas(c, "oportunidades")
    igual(len(ops), 8)
    una = next(o for o in ops if o["ID externo"])
    assert una["Cliente"] and una["Importe estimado"]
    assert {o["Estado"] for o in ops} <= {"Abierta", "Ganada", "Perdida"}
    assert any(f["Nombre"].startswith("Cliente Nuevo") for f in filas(c, "clientes")), "se crea la ficha del cliente que faltaba"
    # Se ven en la ficha del cliente.
    cid = next(f["ID PulsePyme"] for f in filas(c, "clientes") if f["ID externo"] == "C-00001")
    contiene(text(c.get("/f/" + cid).text), "Oportunidades")
    # Reimportar no duplica.
    b = Asistente(c)
    r = b.hasta_revisar("oportunidades", A / "25-oportunidades.xlsx")
    igual(summary(r.text)["Nuevos"], 0)
    b.cancelar()


@prueba
def solo_crea_el_cliente_la_fila_que_entra(c):
    """«Crear las fichas de los clientes que falten» no crea la de una fila con errores, repetida o por decidir."""
    crear = [("op", "opciones"), ("dup", "omitir"), ("weak", "revisar"), ("create_clients", "1")]
    nuevas = lambda: sorted(f["Nombre"] for f in filas(c, "clientes") if f["Nombre"].startswith("Falta"))
    igual(c.post("/guardar", dict(op="oportunidad", id=1, text="Reforma", price="100", rate=50, date="2027-03-01")).status, 303)
    importar(c, "oportunidades", "ext.csv", raw=hoja("Oportunidad;Cliente;Correo del cliente;ID externo", "Con ID;Marta Ferrer;marta@clinicasonrisa.example;OP-1"))
    importar(c, "proyectos", "ext.csv", raw=hoja("Proyecto;ID externo", "Obra;PR-1"))
    importar(c, "facturas", "ext.csv", raw=hoja("Número;Cliente;Fecha de emisión;Total", "H-1;Marta Ferrer;10/01/2026;121"))
    for tipo, cab, datos, quedan in (
        ("oportunidades", "Oportunidad;Cliente;Importe;ID externo", (";Falta Uno;10;", "Venta;Falta Dos;mil;", "Repetida;Falta Tres;10;OP-1", "Buena;Falta Cuatro;10;", "Otra;Falta Cuatro;20;"), ["Falta Cuatro"]),
        # La ficha la crea la primera fila que entra, aunque una anterior con errores cite al mismo cliente.
        ("oportunidades", "Oportunidad;Cliente;Importe;ID externo", (";Falta Uno;10;", "Buena;Falta Uno;10;"), ["Falta Uno"]),
        ("proyectos", "Proyecto;Cliente;Presupuesto;ID externo", (";Falta Uno;10;", "Nuevo;Falta Dos;mil;", "Repetido;Falta Tres;10;PR-1", "Bueno;Falta Cuatro;10;"), ["Falta Cuatro"]),
        ("facturas", "Número;Cliente;Fecha de emisión;Total", ("H-5;Falta Uno;ayer;10", "H-1;Falta Dos;10/01/2026;121", "F-2026-014;Falta Tres;10/01/2026;121", "H-6;Falta Cuatro;10/01/2026;121"), ["Falta Cuatro"]),
    ):
        a = Asistente(c)
        a.hasta_revisar(tipo, "faltan.csv", raw=hoja(cab, *datos))
        r = a.revisar(crear)
        igual(text(r.text).count("no existe en el CRM y se creará su ficha"), 1, tipo)
        r = a.confirmar()
        lote = r.path.split("?")[0]
        igual(nuevas(), quedan, tipo)
        hechas = [f for f in leer_csv(c.get(lote + "/informe.csv").raw)[1] if f["Tipo"] == "Contacto"]
        igual([(f["Resultado"], f["Registro"]) for f in hechas], [("Creado", quedan[0])], tipo)
        c.post(lote + "/deshacer", {"confirmo": "1"})
        igual(nuevas(), [], tipo)
    # Un archivo en el que no entra ninguna fila no tiene nada que importar.
    a = Asistente(c)
    a.hasta_revisar("oportunidades", "nada.csv", raw=hoja("Oportunidad;Cliente;Importe;ID externo", "Repetida;Falta Tres;10;OP-1"))
    a.revisar(crear)
    assert "/datos/lote/" not in a.confirmar().path
    igual(nuevas(), [])


@prueba
def el_nif_del_cliente_citado(c):
    """Uno extranjero sirve si es el de una ficha. Uno que no se entiende no deja la fila en error sin decir por qué."""
    a = Asistente(c)
    a.hasta_revisar("clientes", "pais.csv", raw=hoja("ID PulsePyme;Nombre;NIF;País", "2;Jordi Puig;12-3456789;Estados Unidos"))
    opciones(a, dup="completar")
    a.confirmar()
    for tipo, cab, fila in (
        ("facturas", "Número;Cliente;NIF del cliente;Fecha de emisión;Total", "H-{0};;{1};10/01/2026;121"),
        ("oportunidades", "Oportunidad;Cliente;NIF del cliente;Importe", "Venta {0};;{1};10"),
        ("proyectos", "Proyecto;Cliente;NIF del cliente;Presupuesto", "Obra {0};;{1};10"),
    ):
        a = Asistente(c)
        r = a.hasta_revisar(tipo, "nif.csv", raw=hoja(cab, fila.format(1, "12-3456789"), fila.format(2, "98-7654321")))
        s = summary(r.text)
        igual((s["Nuevos"], s["Con errores"]), (1, 1), tipo)
        contiene(text(r.text), "«98-7654321» no tiene el formato", tipo)
        r = a.confirmar()
        assert "/datos/lote/" in r.path, tipo
    pagina = text(c.get("/f/2").text)
    contiene(pagina, "Venta 1")
    igual(next(p["Cliente"] for p in filas(c, "proyectos") if p["Proyecto"] == "Obra 1"), "Talleres Puig e Hijos")
    igual([f["NIF del cliente"] for f in filas(c, "historico")], ["123456789"])
    # Un proyecto puede no tener cliente: si lo único que decía de él no se entiende, entra sin cliente.
    a = Asistente(c)
    r = a.hasta_revisar("proyectos", "obra.csv", raw=hoja("Proyecto;Cliente;NIF del cliente", "Obra X;;MALNIF", "Obra Y;;12345678Z"))
    r = opciones(a, dup="omitir", lenient="1")
    s = summary(r.text)
    igual((s["Nuevos"], s["Con errores"]), (1, 1))
    contiene(text(r.text), "Cliente: no encuentro a «12345678Z» en el CRM.", "y si se entiende y no es de nadie, se dice")
    lote = a.confirmar().path.split("?")[0]
    igual(next(p["Cliente"] for p in filas(c, "proyectos") if p["Proyecto"] == "Obra X"), "Interno")
    contiene(informe(c, lote)[2][1], "NIF del cliente: MALNIF")


@prueba
def proyectos_y_tareas(c):
    """Varias filas del mismo proyecto se agrupan en un proyecto con sus tareas."""
    importar(c, "clientes", A / "01-clientes-validos.xlsx")
    antes = len(filas(c, "proyectos"))
    a = Asistente(c)
    r = a.hasta_revisar("proyectos", A / "26-proyectos-y-tareas.xlsx")
    contiene(text(r.text), "«En el limbo» no es una columna del tablero")
    r = a.revisar([("op", "excluir_errores")])
    r = a.confirmar()
    assert "/datos/lote/" in r.path, text(r.text)[:400]
    pro = filas(c, "proyectos")
    web = next(p for p in pro if p["Proyecto"] == "Nueva web corporativa")
    igual(web["Cliente"], "Clínica Ejemplo 1 S.L.")
    assert web["Tareas"].count("\n") >= 2 and all(t[:4] in ("[x] ", "[ ] ") for t in web["Tareas"].split("\n")), "las tres filas del proyecto se agrupan en un proyecto con tres tareas: " + web["Tareas"]
    igual(sum(p["Proyecto"] == "Nueva web corporativa" for p in pro), 1)
    assert len(pro) > antes
    tareas = filas(c, "tareas")
    assert any(t["Contacto o proyecto"] == "Nueva web corporativa" for t in tareas)
    contiene(text(c.get("/proyectos").text), "Nueva web corporativa")


@prueba
def facturacion_historica(c):
    """Las facturas antiguas quedan como documentos externos: sin numeración, sin registro fiscal."""
    fiscal_antes = c.get("/facturas.csv").raw
    facturas_antes = filas(c, "facturas")
    cobros_antes = text(c.get("/cobros").text)
    a = Asistente(c)
    r = a.hasta_revisar("facturas", A / "12-facturas-historicas.csv")
    t = text(r.text)
    contiene(t, "no tiene ficha en el CRM. La factura se guarda con el nombre, sin enlazar")
    r = a.confirmar()
    contiene(text(r.text), "8 registros creados")
    hist = filas(c, "historico")
    igual(len(hist), 8)
    f2 = next(h for h in hist if h["Número de factura"] == "2024-002")
    igual((f2["Base imponible"], f2["IVA"], f2["Retención IRPF"], f2["Total"]), ("1000,00", "210,00", "150,00", "1060,00"))
    igual((f2["Estado de cobro"], f2["Importe cobrado"], f2["Saldo pendiente"]), ("Pendiente", "200,00", "860,00"))
    # Nada fiscal ha cambiado: ni facturas emitidas, ni su CSV, ni la numeración.
    igual(c.get("/facturas.csv").raw, fiscal_antes, "el CSV fiscal existente ha cambiado")
    igual(filas(c, "facturas"), facturas_antes, "han aparecido facturas emitidas")
    pagina = text(c.get("/historico").text)
    contiene(pagina, "Facturación histórica")
    contiene(pagina, "2024-002")
    contiene(pagina, "Externa · importada", "identificadas como documentos externos")
    contiene(pagina, "No son facturas fiscales del CRM")
    # El siguiente presupuesto conserva su numeración.
    igual(c.post("/guardar", dict(op="presupuesto", id=4, index=0, text="Prueba de numeración", qty=1, price="100", rate=21)).status, 303)
    assert any(p["Número"] == "P-0004-001" for p in filas(c, "presupuestos"))
    # Duplicados por serie, número y ejercicio.
    b = Asistente(c)
    r = b.hasta_revisar("facturas", A / "12-facturas-historicas.csv")
    s = summary(r.text)
    igual((s["Nuevos"], s["Duplicados"]), (0, 8))
    b.cancelar()
    # No permite facturas sin presupuesto previo... sí: ninguna de estas lo tiene.
    assert all(not h.get("Presupuesto") for h in hist)


# ── Deshacer ─────────────────────────────────────────────────────────────────


@prueba
def deshacer_una_importacion(c):
    """Deshacer retira solo lo que creó el lote y deja intacto el resto."""
    antes = filas(c, "clientes")
    r = importar(c, "clientes", A / "01-clientes-validos.xlsx")
    lote = r.path.split("?")[0]
    igual(len(filas(c, "clientes")), len(antes) + 20)
    previa = text(c.get(lote + "/deshacer").text)
    contiene(previa, "Solo se toca lo que creó o cambió esta importación")
    contiene(previa, "20")
    igual(len(filas(c, "clientes")), len(antes) + 20, "la vista previa no cambia nada")
    r = c.post(lote + "/deshacer", {})
    igual(len(filas(c, "clientes")), len(antes) + 20, "sin confirmación expresa no se deshace")
    r = c.post(lote + "/deshacer", {"confirmo": "1"})
    igual(r.status, 303)
    igual(filas(c, "clientes"), antes, "el CRM vuelve exactamente al estado anterior")
    contiene(text(c.get(lote).text), "Deshecha")
    # Deshacer dos veces no hace nada.
    c.post(lote + "/deshacer", {"confirmo": "1"})
    igual(filas(c, "clientes"), antes)
    # Tras deshacer, el mismo archivo se puede importar otra vez sin aviso de repetición.
    r = importar(c, "clientes", A / "01-clientes-validos.xlsx")
    contiene(text(r.text), "20 registros creados")


@prueba
def deshacer_tras_cambios_posteriores(c):
    """Lo modificado después o con operaciones asociadas se conserva y se explica."""
    r = importar(c, "clientes", A / "01-clientes-validos.xlsx")
    lote = r.path.split("?")[0]
    por_ext = {f["ID externo"]: f for f in filas(c, "clientes") if f["ID externo"]}
    editado, con_presupuesto = por_ext["C-00001"]["ID PulsePyme"], por_ext["C-00002"]["ID PulsePyme"]
    igual(c.post("/guardar", dict(op="editar", id=editado, name="Marta Soler (editada)", company="Clínica Ejemplo 1 S.L.", email="contacto1@empresa1.example", phone="610000000")).status, 303)
    igual(c.post("/guardar", dict(op="presupuesto", id=con_presupuesto, index=0, text="Trabajo posterior", qty=1, price="500", rate=21)).status, 303)
    previa = text(c.get(lote + "/deshacer").text)
    contiene(previa, "Se eliminarán 18")
    contiene(previa, "Se conservarán 2")
    contiene(previa, "Marta Soler Vidal · Clínica Ejemplo 1 S.L. Contacto · Tiene actividad posterior")
    contiene(previa, "Jordi Castaño · Talleres Ejemplo 2 S.L. Contacto · Tiene actividad posterior")
    igual(c.post(lote + "/deshacer", {"confirmo": "1"}).status, 303)
    quedan = {f["ID externo"] for f in filas(c, "clientes") if f["ID externo"]}
    igual(quedan, {"C-00001", "C-00002"}, "solo se conservan las dos fichas con trabajo posterior")
    pagina = text(c.get(lote).text)
    contiene(pagina, "Deshecha en parte")
    assert any(p["Concepto"] == "Trabajo posterior" for p in filas(c, "presupuestos")), "el presupuesto posterior sigue ahí"


@prueba
def deshacer_actualizaciones(c):
    """Al deshacer un lote que actualizó fichas se restauran los valores previos, salvo los cambiados después."""
    importar(c, "clientes", A / "01-clientes-validos.xlsx")
    antes = {f["ID externo"]: f for f in filas(c, "clientes") if f["ID externo"]}
    datos = "ID externo;Nombre;Teléfono;Ciudad\r\nC-00003;Lucía Domènech;699000111;Lugo\r\nC-00004;Íñigo Puig i Roca;699000222;Ourense\r\n".encode()
    a = Asistente(c)
    a.hasta_revisar("clientes", "cambios.csv", raw=datos)
    a.revisar([("op", "opciones"), ("dup", "actualizar"), ("weak", "revisar"), ("u", "phone"), ("u", "city")])
    r = a.confirmar()
    lote = r.path.split("?")[0]
    contiene(text(r.text), "0 registros creados y 2 registros actualizados")
    tras = {f["ID externo"]: f for f in filas(c, "clientes") if f["ID externo"]}
    igual((tras["C-00003"]["Teléfono"], tras["C-00003"]["Ciudad"]), ("699000111", "Lugo"))
    # Cambio posterior del teléfono de C-00004 desde la ficha.
    f4 = tras["C-00004"]
    igual(c.post("/guardar", dict(op="editar", id=f4["ID PulsePyme"], name=f4["Nombre"], company=f4["Empresa"], email=f4["Correo electrónico"], phone="600 999 999")).status, 303)
    igual(c.post(lote + "/deshacer", {"confirmo": "1"}).status, 303)
    fin = {f["ID externo"]: f for f in filas(c, "clientes") if f["ID externo"]}
    igual(fin["C-00003"], antes["C-00003"], "valores previos restaurados")
    igual(fin["C-00004"]["Ciudad"], antes["C-00004"]["Ciudad"], "campo no tocado después: restaurado")
    igual(fin["C-00004"]["Teléfono"], "600 999 999", "campo cambiado después: se respeta")


@prueba
def deshacer_no_repite_un_correo(c):
    """Si el correo que había ya es de otra ficha, se conserva el importado, se explica y queda pendiente."""
    de = lambda n: next(f for f in filas(c, "clientes") if f["ID PulsePyme"] == str(n))
    viejo, nuevo = "marta@clinicasonrisa.example", "importado@prueba.example"
    a = Asistente(c)
    a.hasta_revisar("clientes", "correo.csv", raw=hoja("ID PulsePyme;Nombre;Correo electrónico;Teléfono", f"1;Marta Ferrer;{nuevo};699 000 111"))
    opciones(a, "email", "phone")
    lote = a.confirmar().path.split("?")[0]
    igual(de(1)["Correo electrónico"], nuevo)
    igual(c.post("/guardar", dict(op="alta", name="Otra Marta", company="", email=viejo, phone="")).status, 303)
    otra = next(f["ID PulsePyme"] for f in filas(c, "clientes") if f["Nombre"] == "Otra Marta")
    motivo = "El correo que tenía lo usa ahora otra ficha y se conserva el que hay."
    contiene(text(c.get(lote + "/deshacer").text), motivo, "se avisa antes de confirmar")
    c.post(lote + "/deshacer", {"confirmo": "1"})
    igual((de(1)["Correo electrónico"], de(1)["Teléfono"], de(otra)["Correo electrónico"]), (nuevo, "600 111 222", viejo))
    contiene(text(c.get(lote).text), motivo)
    contiene(text(c.get(lote).text), "Deshecha en parte")
    # Cuando queda libre, se puede terminar.
    igual(c.post("/guardar", dict(op="editar", id=otra, name="Otra Marta", company="", email="", phone="")).status, 303)
    c.post(lote + "/deshacer", {"confirmo": "1"})
    igual(de(1)["Correo electrónico"], viejo)
    assert "Deshecha en parte" not in text(c.get(lote).text)


@prueba
def deshacer_devuelve_la_fase_original(c):
    """Si el archivo cambió dos veces la misma ficha, al deshacer vuelve a como estaba antes de la primera."""
    for n, correo in ((1, "fase1@prueba.example"), (2, "fase2@prueba.example")):
        igual(c.post("/guardar", dict(op="alta", name=f"Ficha de fase {n}", company="", email=correo, phone="")).status, 303)
    fase = lambda n: next(f["Estado comercial"] for f in filas(c, "clientes") if f["Nombre"] == f"Ficha de fase {n}")
    igual((fase(1), fase(2)), ("Lead", "Lead"))
    datos = "".join(f"{x}\r\n" for x in ("Oportunidad;Cliente;Correo del cliente;Importe;Estado", "Primera;Ficha de fase 1;fase1@prueba.example;100;Abierta", "Segunda;Ficha de fase 1;fase1@prueba.example;200;Ganada",
                                          "Tercera;Ficha de fase 2;fase2@prueba.example;300;Abierta", "Cuarta;Ficha de fase 2;fase2@prueba.example;400;Ganada"))
    a = Asistente(c)
    a.hasta_revisar("oportunidades", "fases.csv", raw=datos.encode())
    r = a.revisar([("op", "opciones"), ("dup", "omitir"), ("weak", "revisar"), ("move_stage", "1")])
    igual(summary(r.text)["Con errores"], 0, text(r.text)[:600])
    lote = a.confirmar().path.split("?")[0]
    igual((fase(1), fase(2)), ("Cliente", "Cliente"), "cada ficha ha pasado por Oportunidad y por Cliente")
    # La segunda ficha la cambia alguien después: esa se respeta.
    id2 = next(f["ID PulsePyme"] for f in filas(c, "clientes") if f["Nombre"] == "Ficha de fase 2")
    igual(c.post("/guardar", dict(op="fase", id=id2, stage="Archivado")).status, 303)
    igual(c.post(lote + "/deshacer", {"confirmo": "1"}).status, 303)
    igual(fase(1), "Lead", "vuelve a la fase que tenía antes de importar")
    igual(fase(2), "Archivado", "la que se cambió después se respeta")
    igual([o for o in filas(c, "oportunidades") if o["Cliente"].startswith("Ficha de fase")], [], "las oportunidades del lote se retiran")


@prueba
def deshacer_nombra_los_campos_que_conserva(c):
    """El aviso de lo que se conserva dice qué campos son, también en productos."""
    igual(c.post("/guardar", dict(op="producto", text="Servicio de prueba", price="100", rate=21, reference="REF-77")).status, 303)
    a = Asistente(c)
    a.hasta_revisar("productos", "tarifas.csv", raw="Referencia;Nombre;Precio unitario;IVA %\r\nREF-77;Servicio de prueba;150;10\r\n".encode())
    a.revisar([("op", "opciones"), ("dup", "actualizar"), ("weak", "revisar"), ("u", "unit"), ("u", "rate")])
    r = a.confirmar()
    contiene(text(r.text), "1 registro")
    lote = r.path.split("?")[0]
    producto = next(p for p in filas(c, "productos") if p["Referencia"] == "REF-77")
    igual(c.post("/guardar", dict(op="producto", product=producto["ID PulsePyme"], text="Servicio de prueba", price="175", rate=4, reference="REF-77")).status, 303)
    previa = text(c.get(lote + "/deshacer").text)
    contiene(previa, "se conserva tal como está")
    assert "Campo" not in previa, "no debe decir «Campo»: " + previa[-500:]


@prueba
def deshacer_respeta_dependencias(c):
    """No se elimina un cliente importado del que cuelgan oportunidades de otra importación."""
    r = importar(c, "clientes", A / "01-clientes-validos.xlsx")
    lote = r.path.split("?")[0]
    a = Asistente(c)
    a.hasta_revisar("oportunidades", A / "25-oportunidades.xlsx")
    a.revisar([("op", "excluir_errores")])
    a.confirmar()
    n = len(filas(c, "oportunidades"))
    assert n >= 6
    igual(c.post(lote + "/deshacer", {"confirmo": "1"}).status, 303)
    igual(len(filas(c, "oportunidades")), n, "las oportunidades posteriores no se pierden")
    contiene(text(c.get(lote).text), "Deshecha en parte")


# ── Concurrencia ─────────────────────────────────────────────────────────────


@prueba
def importaciones_simultaneas(c):
    """Dos borradores a la vez; el segundo se recomprueba si el primero cambia el CRM."""
    a, b = Asistente(c), Asistente(c)
    a.hasta_revisar("clientes", A / "01-clientes-validos.xlsx")
    b.hasta_revisar("clientes", A / "03-clientes-validos-coma.csv")
    # Un tercero no cabe: máximo dos importaciones abiertas por usuario.
    r = c.upload("clientes", A / "04-clientes-validos-punto-y-coma.csv")
    assert not r.id, "debe rechazarse la tercera importación abierta"
    contiene(text(r.text), "importaciones")
    r = a.confirmar()
    contiene(text(r.text), "20 registros creados")
    # b se analizó antes de que a cambiara el CRM: no debe duplicar nada.
    r = b.confirmar()
    assert "/datos/lote/" not in r.path, "b no puede importarse con una comprobación caducada"
    t = text(r.text)
    assert "han cambiado" in t or "nada que importar" in t, t[:400]
    igual(len([f for f in filas(c, "clientes") if f["ID externo"].startswith("C-000")]), 20)
    b.cancelar()


@prueba
def lo_que_no_tiene_que_ver_no_invalida_la_revision(c):
    """Solo hay que comprobar otra vez el archivo si cambia algo de lo que se ha comparado."""
    n = iter(range(100))
    hoy = time.strftime("%Y-%m-%d")

    def revisada(tipo, *lineas):
        a = Asistente(c)
        a.hasta_revisar(tipo, "revisada.csv", raw=hoja(*lineas))
        return a

    def clientes():
        return revisada("clientes", "Nombre;Correo electrónico", f"Persona {next(n)};persona{next(n)}@nueva.example")

    def guardar(**kw):
        igual(c.post("/guardar", kw).status, 303, kw)

    def entra(a, que):
        r = a.confirmar()
        assert "/datos/lote/" in r.path, f"{que} no debe invalidar la revisión: " + text(r.text)[:300]

    def caduca(a, que):
        r = a.confirmar()
        assert "/datos/lote/" not in r.path, f"{que} tiene que invalidar la revisión"
        contiene(text(r.text), "han cambiado mientras revisabas el archivo", que)
        a.cancelar()

    a = clientes()
    exportar(c, "productos")
    igual(c.post("/ajustes/control", dict(limit=50, budget="10", rate="0,5")).status, 303)
    igual(c.post("/mando", dict(op="goal", key=hoy[:7], value="6000")).status, 303)
    guardar(op="producto", text="Producto nuevo", price="10", rate=21)
    guardar(op="nota", id=3, text="Ha llamado")
    guardar(op="tarea", id=3, text="Llamar", date=hoy)
    igual(c.post("/proyectos", dict(op="create", key="", rev=0, back="card", title="Otro proyecto", tag="", priority=0, phase=0, start="", due="", brief="", client=0, assigned="")).status, 303)
    entra(a, "lo que no se compara")
    a = revisada("productos", "Referencia;Nombre;Precio unitario", "NUEVA-1;Servicio;10")
    guardar(op="alta", name="Ficha nueva", company="", email="ficha@nueva.example", phone="")
    entra(a, "una ficha, al importar productos")
    # Lo que sí se compara.
    for que, cambio in (
        ("una ficha nueva", dict(op="alta", name="Otra ficha", company="", email="otra@nueva.example", phone="")),
        ("el correo de una ficha", dict(op="editar", id=3, name="Lucía Navarro", company="Navarro Abogados", email="lucia2@navarroabogados.example", phone="600 333 444")),
        ("la fase de una ficha", dict(op="fase", id=3, stage="Cliente")),
    ):
        a = clientes()
        guardar(**cambio)
        caduca(a, que)
    # La ficha que se va a cambiar se compara entera.
    a = revisada("clientes", "Nombre;Correo electrónico;Ciudad", "Marta Ferrer;marta@clinicasonrisa.example;Lugo")
    opciones(a, "city")
    guardar(op="nota", id=1, text="Ha llamado")
    caduca(a, "una nota en la ficha que se actualiza")
    a = revisada("proyectos", "Proyecto", "Obra nueva")
    igual(c.post("/proyectos", dict(op="columns", labels="A\nB\nC\nD")).status, 303)
    caduca(a, "las columnas del tablero")
    guardar(op="estado", id=3, index=0, status="Aceptado")
    a = revisada("facturas", "Número;Cliente;Fecha de emisión;Total", f"F-2030-001;Marta Ferrer;{hoy};100")
    igual(c.post("/mando", dict(op="invoice", key="P-0003-001", value="F-2030-001", date=hoy)).status, 303)
    caduca(a, "una factura registrada con la misma referencia")


@prueba
def doble_envio_del_mismo_formulario(c):
    """Dos pulsaciones simultáneas de «Importar ahora» crean un único lote."""
    a = Asistente(c)
    a.hasta_revisar("clientes", A / "01-clientes-validos.xlsx")
    f = form(a.pagina("confirmar").text, "/confirmar")
    datos = setv(f["data"], confirmo="1")
    salidas = []
    hilos = [threading.Thread(target=lambda: salidas.append(c.post(f["action"], datos).location)) for _ in range(4)]
    [h.start() for h in hilos]
    [h.join() for h in hilos]
    igual(len([f for f in filas(c, "clientes") if f["ID externo"].startswith("C-000")]), 20, "sin duplicados por doble envío")
    hist = text(c.get("/datos/historial").text)
    igual(hist.count("01-clientes-validos.xlsx"), 1, "un único lote en el historial")


@prueba
def otros_usuarios_siguen_trabajando(c):
    """Mientras se comprueba un archivo grande, el resto del CRM responde."""
    filas_csv = ["Nombre;Empresa;Correo electrónico;ID externo"] + [f"Persona {i};Empresa Volumen {i} S.L.;p{i}@volumen.example;V-{i:05d}" for i in range(8000)]
    a = Asistente(c)
    a.subir("clientes", "volumen.csv", raw="\r\n".join(filas_csv).encode())
    a.archivo()
    d = c.get(a.base + "/columnas").text
    f = form(d, "/columnas")
    c.post(f["action"], setv(f["data"], op="seguir", visto="1"))
    tiempos = []
    for _ in range(12):
        t0 = time.time()
        igual(c.get("/contactos", who=REP).status, 200)
        tiempos.append(time.time() - t0)
    assert max(tiempos) < 2.0, f"el CRM tarda {max(tiempos):.2f} s en responder durante una importación"
    r = a.pagina("revisar")
    igual(summary(r.text)["Nuevos"], 8000)
    a.cancelar()


@prueba
def capacidad_del_crm(c):
    """Una importación que dejaría el CRM por encima de su capacidad medida se bloquea con una explicación."""

    def lote(desde, n):
        return "\r\n".join(["Nombre;Empresa;Correo electrónico;ID externo"] + [f"Persona {i};Empresa {i} S.L.;p{i}@capacidad.example;K-{i:06d}" for i in range(desde, desde + n)]).encode()

    r = importar(c, "clientes", "capacidad-1.csv", raw=lote(0, 20_000))
    contiene(text(r.text), "20.000 registros creados")
    # El listado va paginado y sigue respondiendo.
    lista = c.get("/contactos")
    igual(lista.status, 200)
    contiene(text(lista.text), "Página 1 de 201")
    assert len(lista.raw) < 400_000, "el listado de contactos no debe crecer con el total"
    contiene(text(c.get("/contactos?p=201").text), "Página 201 de 201")
    a = Asistente(c)
    r = a.hasta_revisar("clientes", "capacidad-2.csv", raw=lote(20_000, 10_500))
    contiene(text(r.text), "Este archivo no cabe en el CRM")
    contiene(text(r.text), "hasta 30.000 contactos")
    r = a.confirmar()
    assert "/datos/lote/" not in r.path
    igual(c.post(a.base + "/confirmar", {"confirmo": "1"}).status, 303)
    igual(len(filas(c, "clientes", q="capacidad.example")), 20_000, "no se ha importado nada de más")
    a.cancelar()
    b = Asistente(c)
    r = b.hasta_revisar("clientes", "capacidad-3.csv", raw=lote(20_000, 5_000))
    assert "no cabe" not in text(r.text)
    b.cancelar()


# ── Seguridad y permisos ─────────────────────────────────────────────────────


@prueba
def permisos(c):
    """Importar es solo del propietario; exportar respeta lo que ve cada usuario."""
    for ruta in ("/datos/importar?tipo=clientes", "/datos/historial", "/datos/plantilla/clientes.xlsx", "/historico", "/datos/exportar/archivo?tipo=facturas&formato=csv", "/datos/exportar/archivo?tipo=recibos&formato=csv", "/datos/exportar/archivo?tipo=historico&formato=xlsx"):
        igual(c.get(ruta, who=REP).status, 403, ruta)
    igual(c.upload("clientes", A / "01-clientes-validos.xlsx", who=REP).status, 403)
    a = Asistente(c)
    a.hasta_revisar("clientes", A / "01-clientes-validos.xlsx")
    for ruta in ("/archivo", "/columnas", "/revisar", "/confirmar"):
        igual(c.get(a.base + ruta, who=REP).status, 403, ruta)
    igual(c.post(a.base + "/confirmar", {"confirmo": "1"}, who=REP).status, 403)
    igual(c.post(a.base + "/cancelar", {}, who=REP).status, 403)
    r = a.confirmar()
    lote = r.path.split("?")[0]
    igual(c.get(lote, who=REP).status, 403)
    igual(c.post(lote + "/deshacer", {"confirmo": "1"}, who=REP).status, 403)
    igual(len([f for f in filas(c, "clientes") if f["ID externo"].startswith("C-000")]), 20, "el comercial no ha podido deshacer")
    # El comercial exporta solo sus fichas asignadas.
    suyas = filas(c, "clientes", who=REP)
    igual({f["Nombre"] for f in suyas}, {"Carmen Ortiz", "Pablo Serrano"})
    assert len(filas(c, "clientes")) > len(suyas)
    libro = Libro(exportar(c, "clientes", "xlsx", who=REP).raw)
    datos = libro.filas(list(libro.sheets)[0])
    assert not any("Marta Ferrer" in " ".join(f) for f in datos)
    # Sin sesión no hay acceso.
    igual(c.get("/datos", cookie="").status, 303)
    igual(c.get("/datos/exportar/archivo?tipo=clientes&formato=csv", cookie="").status, 303)
    igual(c.get("/datos", who="desconocido@example.com", cookie="").status in (303, 403), True)


@prueba
def proteccion_csrf(c):
    """Sin el origen correcto no se admite ninguna operación que cambie datos."""
    a = Asistente(c)
    a.hasta_revisar("clientes", A / "01-clientes-validos.xlsx")
    for origen in ("https://otro.example", None):
        igual(c.post(a.base + "/confirmar", {"confirmo": "1"}, origin=origen).status, 403, f"origen {origen}")
        igual(c.upload("clientes", A / "01-clientes-validos.xlsx", origin=origen).status, 403)
        igual(c.post(a.base + "/cancelar", {}, origin=origen).status, 403)
    assert not any(f["ID externo"] for f in filas(c, "clientes")), "nada importado sin origen válido"
    r = a.confirmar()
    lote = r.path.split("?")[0]
    igual(c.post(lote + "/deshacer", {"confirmo": "1"}, origin="https://otro.example").status, 403)
    # Los identificadores de borrador de otro usuario o inventados no sirven.
    igual(c.get("/datos/i/" + "0" * 32 + "/revisar").status in (303, 404, 410), True)


@prueba
def limites_y_archivos_maliciosos(c):
    """Tamaño, filas, columnas, celdas largas y bombas de compresión."""
    # Archivo por encima del tamaño máximo.
    r = c.upload("clientes", "grande.csv", raw=b"Nombre;Empresa\r\n" + b"x;y\r\n" * (21 * 1024 * 1024 // 5))
    assert r.status in (400, 413) and not r.id, r.status
    contiene(text(r.text), "20 MB")
    # Demasiadas filas.
    muchas = ["Nombre;ID externo"] + [f"Persona {i};L-{i}" for i in range(20_050)]
    r = c.upload("clientes", "filas.csv", raw="\r\n".join(muchas).encode())
    t = text(c.follow(r.location).text) if r.location else text(r.text)
    contiene(t, "más de 20.000 filas")
    if r.id:
        # Con demasiadas filas no se puede pasar del paso de configuración.
        f = form(c.get(f"/datos/i/{r.id}/archivo").text, "/archivo")
        p = c.follow(c.post(f["action"], setv(f["data"], op="seguir")).location)
        assert p.path.endswith("/archivo"), "un archivo con demasiadas filas no debe avanzar"
        c.post(f"/datos/i/{r.id}/cancelar")
    # Demasiadas columnas: se leen las admitidas y se avisa.
    ancho = ";".join(["Nombre"] + [f"Columna {i}" for i in range(150)]) + "\r\n" + ";".join(["Ana"] + ["x"] * 150) + "\r\n"
    r = c.upload("clientes", "ancho.csv", raw=ancho.encode())
    t = text(c.follow(r.location).text) if r.location else text(r.text)
    contiene(t, "80 columnas")
    if r.id:
        c.post(f"/datos/i/{r.id}/cancelar")
    # Celda descomunal: se recorta y se avisa.
    larga = "Nombre;Observaciones\r\nAna;" + "a" * 20000 + "\r\n"
    a = Asistente(c)
    a.subir("clientes", "larga.csv", raw=larga.encode())
    contiene(text(c.get(a.base + "/archivo").text), "4.000 caracteres")
    a.cancelar()
    # Bomba de compresión: un XLSX pequeño que se expande a cientos de megas.
    import io, zipfile
    origen = zipfile.ZipFile(A / "01-clientes-validos.xlsx")
    bomba = io.BytesIO()
    with zipfile.ZipFile(bomba, "w", zipfile.ZIP_DEFLATED) as z:
        for item in origen.infolist():
            if item.filename.startswith("xl/worksheets/sheet"):
                with z.open(item.filename, "w", force_zip64=True) as hoja:
                    hoja.write(b'<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>')
                    trozo = b'<row><c t="inlineStr"><is><t>' + b"A" * 1000 + b"</t></is></c></row>" * 1
                    bloque = trozo * 1000
                    for _ in range(600):
                        hoja.write(bloque)
                    hoja.write(b"</sheetData></worksheet>")
            else:
                z.writestr(item, origen.read(item.filename))
    assert len(bomba.getvalue()) < 2 * 1024 * 1024
    t0 = time.time()
    r = c.upload("clientes", "bomba.xlsx", raw=bomba.getvalue())
    assert time.time() - t0 < 60
    assert r.status == 400 and not r.id, f"la bomba de compresión debe rechazarse ({r.status})"
    contiene(text(r.text), "demasiado")
    igual(c.get("/datos").status, 200, "el servidor sigue en pie")
    igual(temporales(c), [], "no quedan temporales")


# ── Exportación ──────────────────────────────────────────────────────────────

TIPOS = ("clientes", "productos", "oportunidades", "presupuestos", "proyectos", "tareas", "facturas", "recibos", "historico")


@prueba
def exportaciones_csv_y_xlsx(c):
    """Los nueve tipos se exportan en CSV y en un XLSX con formato profesional."""
    importar(c, "clientes", A / "01-clientes-validos.xlsx")
    importar(c, "facturas", A / "12-facturas-historicas.csv")
    a = Asistente(c)
    a.hasta_revisar("oportunidades", A / "25-oportunidades.xlsx")
    a.revisar([("op", "excluir_errores")])
    a.confirmar()
    for tipo in TIPOS:
        r = exportar(c, tipo)
        contiene(r.headers.get("content-disposition", ""), f"pulsepyme-{tipo}-")
        contiene(r.headers.get("content-type", ""), "text/csv")
        assert r.raw.startswith(b"\xef\xbb\xbf"), f"{tipo}: el CSV lleva BOM para Excel"
        assert b"\r\n" in r.raw
        cab, datos = leer_csv(r.raw)
        assert datos, f"{tipo}: sin filas"
        x = exportar(c, tipo, "xlsx")
        contiene(x.headers.get("content-type", ""), "spreadsheetml")
        libro = Libro(x.raw)
        hoja = list(libro.sheets)[0]
        xml = libro.hoja(hoja)
        assert 'state="frozen"' in xml, f"{tipo}: encabezado inmovilizado"
        assert "<autoFilter" in xml, f"{tipo}: filtros"
        assert "<cols>" in xml, f"{tipo}: anchos de columna"
        celdas = libro.filas(hoja)
        igual(celdas[0], cab, f"{tipo}: mismos encabezados en CSV y XLSX")
        igual(libro.formulas(), 0, f"{tipo}: sin fórmulas")
        assert "vbaProject" not in " ".join(libro.names) and "externalLink" not in " ".join(libro.names)
    # Importes y fechas reales en el XLSX, con fila de totales.
    libro = Libro(exportar(c, "presupuestos", "xlsx").raw)
    celdas = libro.filas("Presupuestos")
    igual(celdas[-1][0], "Total")
    total = celdas[0].index("Total")
    igual(float(celdas[-1][total]), sum(float(f[total]) for f in celdas[1:-1]))
    fecha = celdas[0].index("Fecha")
    assert celdas[1][fecha].isdigit(), "la fecha es un número de serie de Excel, no texto"
    estilos = libro.xml("xl/styles.xml")
    contiene(estilos, "dd/mm/yyyy")
    contiene(estilos, "#,##0.00")


@prueba
def exportacion_con_filtros_y_columnas(c):
    """Registros filtrados, seleccionados y columnas elegidas."""
    importar(c, "clientes", A / "01-clientes-validos.xlsx")
    todos = filas(c, "clientes")
    pagina = text(c.get("/datos/exportar?tipo=clientes").text)
    contiene(pagina, f"{len(todos)} registros coinciden")
    # Búsqueda.
    r = filas(c, "clientes", q="Talleres")
    assert r and all("Talleres" in f["Empresa"] for f in r)
    # Por fechas.
    r = filas(c, "clientes", desde="2024-06-01", hasta="2024-08-31")
    assert r and all("2024-06-01" <= f["Fecha de alta"] <= "2024-08-31" for f in r)
    # Seleccionados.
    ids = [todos[0]["ID PulsePyme"], todos[3]["ID PulsePyme"]]
    raw = c.get("/datos/exportar/archivo?tipo=clientes&formato=csv&id=" + "&id=".join(ids)).raw
    igual([f["ID PulsePyme"] for f in leer_csv(raw)[1]], ids)
    # Columnas elegidas.
    f = form(c.get("/datos/exportar?tipo=clientes").text, "/exportar")
    assert any(b[2] and b[2].endswith("/exportar/archivo") and b[1] == "xlsx" for b in f["buttons"]), "botón de descarga en Excel"
    cols = [v for k, v in f["data"] if k == "col"]
    assert len(cols) > 5
    raw = c.get("/datos/exportar/archivo?tipo=clientes&formato=csv&col=" + "&col=".join(cols[:3])).raw
    igual(len(leer_csv(raw)[0]), 3)
    # Tipo desconocido o formato raro.
    assert c.get("/datos/exportar/archivo?tipo=inventado&formato=csv").status in (303, 400, 404)


@prueba
def exportar_y_volver_a_importar(c):
    """Lo exportado se puede reimportar sin crear duplicados."""
    importar(c, "clientes", A / "01-clientes-validos.xlsx")
    a = Asistente(c)
    a.hasta_revisar("productos", A / "11-productos-importes.csv")
    a.revisar([("op", "excluir_errores")])
    a.confirmar()
    importar(c, "facturas", A / "12-facturas-historicas.csv")
    for tipo, kind in (("clientes", "clientes"), ("productos", "productos"), ("historico", "facturas")):
        antes = filas(c, tipo)
        for formato in ("csv", "xlsx"):
            raw = exportar(c, tipo, formato).raw
            b = Asistente(c)
            r = b.hasta_revisar(kind, f"exportado.{formato}", raw=raw)
            s = summary(r.text)
            igual(s["Nuevos"], 0, f"{tipo}.{formato}: registros nuevos al reimportar")
            igual(s["Con errores"], 0, f"{tipo}.{formato}: errores al reimportar")
            igual(s["Duplicados"], len(antes), f"{tipo}.{formato}: todos reconocidos como existentes")
            b.cancelar()
        igual(filas(c, tipo), antes)
    # Ida y vuelta con edición: se cambia una ciudad en el CSV y se actualiza solo ese campo.
    cab, datos = leer_csv(exportar(c, "clientes").raw)
    texto = exportar(c, "clientes").raw.decode("utf-8-sig").replace('"Barcelona"', '"Girona"')
    b = Asistente(c)
    b.hasta_revisar("clientes", "editado.csv", raw=texto.encode("utf-8"))
    r = b.revisar([("op", "opciones"), ("dup", "actualizar"), ("weak", "revisar"), ("u", "city")])
    cambiadas = sum(f["Ciudad"] == "Barcelona" for f in datos)
    assert cambiadas > 0
    igual(summary(r.text)["Se actualizarán"], cambiadas)
    b.confirmar()
    ahora = filas(c, "clientes")
    igual(len(ahora), len(datos))
    igual(sum(f["Ciudad"] == "Girona" for f in ahora), cambiadas)


@prueba
def compatibilidad_del_csv_fiscal(c):
    """La exportación CSV de facturación que ya existía sigue igual."""
    r = c.get("/facturas.csv")
    igual(r.status, 200)
    contiene(r.headers.get("content-type", ""), "text/csv")
    antes = r.raw
    contiene(antes.decode("utf-8-sig"), "F-2026-015")
    importar(c, "facturas", A / "12-facturas-historicas.csv")
    exportar(c, "facturas")
    exportar(c, "historico", "xlsx")
    igual(c.get("/facturas.csv").raw, antes)
    igual(c.get("/facturas.csv", who=REP).status, 403)


# ── Plantillas ───────────────────────────────────────────────────────────────


@prueba
def plantillas(c):
    """Cada tipo tiene plantilla XLSX y CSV; los ejemplos nunca se importan por accidente."""
    for tipo in ("clientes", "productos", "oportunidades", "proyectos", "facturas"):
        x = c.get(f"/datos/plantilla/{tipo}.xlsx")
        igual(x.status, 200, tipo)
        libro = Libro(x.raw)
        igual(list(libro.sheets), ["Datos", "Instrucciones", "Ejemplos"], tipo)
        hoja = libro.hoja("Datos")
        assert 'state="frozen"' in hoja and "<cols>" in hoja, f"{tipo}: encabezado fijo y anchos"
        cab = libro.filas("Datos")[0]
        assert any(h.endswith(" *") for h in cab), f"{tipo}: campos obligatorios señalados"
        igual(len(libro.filas("Datos")), 1, f"{tipo}: la hoja de datos solo trae los encabezados")
        contiene(libro.filas("Ejemplos")[0][0], "EJEMPLOS FICTICIOS", tipo)
        contiene(" ".join(" ".join(f) for f in libro.filas("Instrucciones")), "PulsePyme", tipo)
        igual(libro.formulas(), 0)
        # Subida tal cual: no hay nada que importar.
        a = Asistente(c)
        a.subir(tipo, f"plantilla-{tipo}.xlsx", raw=x.raw)
        a.archivo()
        igual(a.mapa().get("c0") != "", True, f"{tipo}: la plantilla se reconoce sola")
        r = a.columnas()
        s = summary(r.text)
        igual((s.get("Nuevos", 0), s.get("Se actualizarán", 0)), (0, 0), f"{tipo}: plantilla vacía")
        a.cancelar()
        # CSV con sus filas de ejemplo: se reconocen y se ignoran.
        v = c.get(f"/datos/plantilla/{tipo}.csv")
        igual(v.status, 200, tipo)
        contiene(v.raw.decode("utf-8-sig"), "EJEMPLO (no se importa)", tipo)
        b = Asistente(c)
        r = b.hasta_revisar(tipo, f"plantilla-{tipo}.csv", raw=v.raw)
        s = summary(r.text)
        igual((s["Nuevos"], s["Con errores"]), (0, 0), f"{tipo}: los ejemplos del CSV no se importan")
        assert s["Excluidas"] >= 1, tipo
        b.cancelar()
    igual(c.get("/datos/plantilla/inventada.xlsx").status, 404)
    # La plantilla rellenada se importa sin tocar la asociación de columnas.
    libro = Libro(c.get("/datos/plantilla/clientes.xlsx").raw)
    cab = [h.replace(" *", "") for h in libro.filas("Datos")[0]]
    fila = {"Nombre": "Plantilla", "Apellidos": "Rellenada", "Empresa": "Plantilla Rellenada S.L.", "Correo electrónico": "plantilla@rellenada.example"}
    csv = ";".join(libro.filas("Datos")[0]) + "\r\n" + ";".join(fila.get(h, "") for h in cab) + "\r\n"
    r = importar(c, "clientes", "plantilla-rellenada.csv", raw=csv.encode())
    contiene(text(r.text), "1 registro creado")


# ── Historial, auditoría y limpieza ──────────────────────────────────────────


@prueba
def historial_auditoria_y_privacidad(c):
    """El historial recoge cada lote; la auditoría y los registros del servidor no llevan datos personales."""
    r = importar(c, "clientes", A / "01-clientes-validos.xlsx")
    importar(c, "facturas", A / "12-facturas-historicas.csv")
    exportar(c, "clientes", "xlsx")
    h = text(c.get("/datos/historial").text)
    for trozo in ("01-clientes-validos.xlsx", "12-facturas-historicas.csv", OWNER, "Completada", "Clientes y contactos", "Facturación histórica"):
        contiene(h, trozo)
    lote = text(c.get("/datos/lote/1").text)
    for trozo in ("Filas procesadas 20", "Creados 20", "Actualizados 0", "Duplicados omitidos 0", "Con errores 0", "Tiempo", "Informe Excel", "Informe CSV", "Deshacer esta importación", "Ver contactos"):
        contiene(lote, trozo)
    c.post("/datos/lote/1/deshacer", {"confirmo": "1"})
    actividad = text(c.get("/ajustes/equipo/registro").text)
    for trozo in ("Importación", "Clientes y contactos", "N.º 1 · 20 creados, 0 actualizados", "Facturación histórica", "N.º 2 · 8 creados", "N.º 1 · deshecha en parte · 12 eliminados, 0 restaurados, 8 conservados", "Exportación", "registros · XLSX"):
        contiene(actividad, trozo)
    alertas = text(c.get("/ajustes/control").text)
    for trozo in ("Importación", "Exportación"):
        assert trozo not in alertas, f"«{trozo}» no va en «Alertas y límites»"
    auditoria = actividad + alertas
    for dato in ("empresa1.example", "Soler Vidal", "B10000370", "610000013"):
        assert dato not in auditoria, f"la auditoría contiene un dato personal: {dato}"
    registro = c.registro()
    for dato in ("empresa1.example", "Soler", "B10000370", "610000013", "Clínica Ejemplo"):
        assert dato not in registro, f"el registro del servidor contiene un dato personal: {dato}"
    igual(c.get("/datos/lote/999").status, 404)


@prueba
def limpieza_de_temporales(c):
    """Los archivos subidos se borran al cancelar, al terminar y al reiniciar."""
    a = Asistente(c)
    a.hasta_revisar("clientes", A / "01-clientes-validos.xlsx")
    igual(len(temporales(c)), 1)
    modo = os.stat(os.path.join(c.dir, "import-tmp", a.id)).st_mode & 0o777
    igual(modo, 0o700, "directorio temporal privado")
    a.cancelar()
    igual(temporales(c), [], "al cancelar")
    igual(c.get(a.base + "/revisar").status in (303, 404, 410), True)
    importar(c, "clientes", A / "01-clientes-validos.xlsx")
    igual(temporales(c), [], "al terminar")
    b = Asistente(c)
    b.hasta_revisar("clientes", A / "06-clientes-duplicados.csv")
    igual(len(temporales(c)), 1)
    c.restart()
    igual(temporales(c), [], "al reiniciar no quedan archivos de importaciones a medias")
    assert "Importaciones a medias" not in text(c.get("/datos").text)
    # Las exportaciones no dejan temporales.
    exportar(c, "clientes", "xlsx")
    igual(temporales(c), [])
    # El lote ya importado sobrevive al reinicio.
    contiene(text(c.get("/datos/historial").text), "01-clientes-validos.xlsx")


@prueba
def caducidad_de_borradores(c):
    """Un borrador abandonado caduca solo y sus archivos temporales se borran."""
    # En producción caduca a las dos horas; aquí se acorta el plazo para poder comprobarlo.
    corta = Crm(env={"CRM_IMPORT_TTL": "2"})
    try:
        corta.start()
        corta.seed(rich=False)
        a = Asistente(corta)
        a.hasta_revisar("clientes", A / "01-clientes-validos.xlsx")
        igual(len(temporales(corta)), 1)
        contiene(text(corta.get("/datos").text), "sin guardar todavía")
        for _ in range(80):
            if not temporales(corta):
                break
            time.sleep(0.1)
        igual(temporales(corta), [], "el archivo temporal se borra al caducar")
        igual(corta.get(a.base + "/revisar").status in (303, 404, 410), True, "el borrador caducado ya no se puede abrir")
        assert "sin guardar todavía" not in text(corta.get("/datos").text)
        # No se ha importado nada por el camino.
        assert "01-clientes-validos.xlsx" not in text(corta.get("/datos/historial").text)
    finally:
        corta.close()


@prueba
def configuraciones_de_columnas_guardadas(c):
    """Una asociación guardada se aplica sola a los archivos con los mismos encabezados."""
    raro = "Titular;Sociedad;Buzón;Móvil de guardia\r\nAna Raro;Raro Uno S.L.;ana@raro.example;600123123\r\n".encode()
    a = Asistente(c)
    a.subir("clientes", "raro.csv", raw=raro)
    a.archivo()
    r = a.columnas(c0="nombre", c1="empresa", c2="email", c3="telefono", guardar="Mi gestoría")
    assert r.path.endswith("/revisar"), text(r.text)[:300]
    a.cancelar()
    contiene(text(c.get("/datos").text), "Mi gestoría")
    b = Asistente(c)
    b.subir("clientes", "raro-2.csv", raw=raro.replace(b"Ana Raro", b"Berta Raro").replace(b"ana@", b"berta@"))
    contiene(text(c.get(b.base + "/archivo").text), "Hemos aplicado tu configuración guardada «Mi gestoría»")
    b.archivo()
    igual(b.mapa(), {"c0": "nombre", "c1": "empresa", "c2": "email", "c3": "telefono"})
    b.cancelar()
    f = next(x for x in forms(c.get("/datos").text) if x["action"].endswith("/configuracion"))
    igual(c.post(f["action"], f["data"]).status, 303)
    assert "Mi gestoría" not in text(c.get("/datos").text)


@prueba
def asociaciones_dudosas_piden_revision(c):
    """Una columna reconocida con poca seguridad obliga a confirmarla a mano."""
    dudoso = "Nombre;Tel. fijo oficina;Correo\r\nAna Duda;911222333;ana@duda.example\r\n".encode()
    a = Asistente(c)
    a.subir("clientes", "dudoso.csv", raw=dudoso)
    a.archivo()
    d = c.get(a.base + "/columnas").text
    if "Revisar" in text(d):
        r = a.columnas(visto=False)
        assert r.path.endswith("/columnas"), "sin marcar la casilla no se puede continuar"
        contiene(text(r.text), "Marca la casilla")
        r = a.columnas(visto=True)
    else:
        r = a.columnas()
    assert r.path.endswith("/revisar")
    # Dos columnas al mismo campo: no se admite.
    r = a.pagina("columnas")
    b = Asistente(c)
    b.subir("clientes", "doble.csv", raw=dudoso)
    b.archivo()
    r = b.columnas(c0="nombre", c1="email", c2="email")
    assert r.path.endswith("/columnas")
    contiene(text(r.text), "Dos columnas apuntan al campo")
    r = b.columnas(c0="", c1="", c2="email")
    contiene(text(r.text), "Falta asociar")


@prueba
def ficha_del_contacto(c):
    """Los campos nuevos se ven y se editan en la ficha; las oportunidades también."""
    igual(c.post("/guardar", dict(op="perfil", id=1, tax="B10000370", address="Calle Nueva 3", zip="08001", city="Barcelona", region="Barcelona", country="España", site="empresa.example", person="Marta", phone2="930 000 000", source="Feria", tags="vip, Barcelona", notes="Primera línea")).status, 303)
    ficha = text(c.get("/f/1").text)
    for trozo in ("B10000370", "Calle Nueva 3, 08001 Barcelona", "https://empresa.example", "Feria", "vip", "Primera línea"):
        contiene(ficha, trozo)
    f = next(x for x in filas(c, "clientes") if x["ID PulsePyme"] == "1")
    igual((f["NIF/CIF"], f["Código postal"], f["Etiquetas"]), ("B10000370", "08001", "vip, Barcelona"))
    # NIF incorrecto: no se guarda.
    assert c.post("/guardar", dict(op="perfil", id=1, tax="12345678A")).status != 303
    igual(next(x for x in filas(c, "clientes") if x["ID PulsePyme"] == "1")["NIF/CIF"], "B10000370")
    # Uno extranjero se admite con su país, igual que al importar, y la ficha se puede seguir editando.
    igual(c.post("/guardar", dict(op="perfil", id=2, tax="123456789", country="Portugal")).status, 303)
    r = c.post("/guardar", dict(op="perfil", id=2, tax="123456789"))
    igual(r.status, 400, "sin país se entiende que es español")
    contiene(r.text, "Si no es español, indica también el país")
    igual(c.post("/guardar", dict(op="perfil", id=2, tax="12345678A", country="España")).status, 400)
    importar(c, "clientes", "portugal.csv", raw=hoja("Nombre;NIF;País", "Amália Fictícia;501442600;Portugal"))
    amalia = next(x for x in filas(c, "clientes") if x["Nombre"] == "Amália Fictícia")["ID PulsePyme"]
    f = next(x for x in forms(c.get("/f/" + amalia).text) if ("op", "perfil") in x["data"])
    igual(c.post(f["action"], setv(f["data"], city="Oporto")).status, 303, "un cliente extranjero importado se puede editar")
    # Oportunidades desde la ficha.
    igual(c.post("/guardar", dict(op="oportunidad", id=1, text="Ampliación de la web", price="1500,50", rate=60, date="2027-03-01")).status, 303)
    contiene(text(c.get("/f/1").text), "Ampliación de la web")
    o = filas(c, "oportunidades")
    igual((o[0]["Oportunidad"], o[0]["Importe estimado"], o[0]["Estado"], o[0]["Probabilidad %"]), ("Ampliación de la web", "1500,50", "Abierta", "60"))
    igual(c.post("/guardar", dict(op="estado_oportunidad", id=1, product=1, status="Ganada")).status, 303)
    igual(filas(c, "oportunidades")[0]["Estado"], "Ganada")
    # Un comercial no ve fichas ajenas.
    igual(c.get("/f/1", who=REP).status, 404)


@prueba
def catalogo_y_accesos_desde_los_modulos(c):
    """El catálogo conserva los campos importados al editar; cada módulo enlaza con importar y exportar."""
    a = Asistente(c)
    a.hasta_revisar("productos", A / "11-productos-importes.csv")
    a.revisar([("op", "excluir_errores")])
    for n in ("2", "3", "4"):
        a.revisar([("op", "decidir"), ("n", n), ("act", "crear")])
    a.confirmar()
    p = next(x for x in filas(c, "productos") if x["Referencia"] == "A-9")
    pagina = c.get("/catalogo").text
    contiene(text(pagina), "A-9")
    f = next(x for x in forms(pagina) if ("product", p["ID PulsePyme"]) in x["data"] and any(k == "text" for k, _ in x["data"]))
    igual(dict(f["data"])["reference"], "A-9", "el formulario trae la referencia")
    igual(c.post("/guardar", setv(f["data"], price="99,90")).status, 303)
    q = next(x for x in filas(c, "productos") if x["ID PulsePyme"] == p["ID PulsePyme"])
    igual((q["Precio unitario"], q["Referencia"], q["Categoría"], q["Descripción"]), ("99,90", p["Referencia"], p["Categoría"], p["Descripción"]))
    for ruta, importar_tipo, exportar_tipo in (
        ("/contactos", "clientes", "clientes"),
        ("/catalogo", "productos", "productos"),
        ("/tablero", "oportunidades", "oportunidades"),
        ("/proyectos", "proyectos", "proyectos"),
        ("/cobros", "", "facturas"),
        ("/documentos", "", "presupuestos"),
        ("/agenda", "", "tareas"),
    ):
        h = c.get(ruta).text
        contiene(h, f"/crm/datos/exportar?tipo={exportar_tipo}", ruta)
        if importar_tipo:
            contiene(h, f"/crm/datos/importar?tipo={importar_tipo}", ruta)
    contiene(c.get("/cobros").text, "/crm/historico")
    contiene(c.get("/ajustes").text, "/crm/datos")
    # El comercial no ve accesos de importación.
    for ruta in ("/contactos", "/tablero", "/agenda"):
        h = c.get(ruta, who=REP).text
        assert "/crm/datos/importar" not in h, ruta
        contiene(h, "/crm/datos/exportar", ruta)


# ── Copias de seguridad ──────────────────────────────────────────────────────


def copia(c):
    return subprocess.check_output([c.exe, "snapshot"], env=c.env())


def restaurar(datos):
    """Restaura una copia en un directorio nuevo y devuelve una instancia sobre él (sin arrancar)."""
    nueva = Crm()
    subprocess.run([nueva.exe, "restore"], input=datos, cwd=nueva.dir, check=True, env=nueva.env(), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    return nueva


def entrar(c):
    c.start()
    c.enroll(OWNER)
    return c


@prueba
def copia_de_seguridad_y_restauracion(c):
    """Lotes, diario, facturas históricas y asociaciones guardadas viajan en la copia."""
    r = importar(c, "clientes", A / "01-clientes-validos.xlsx")
    importar(c, "facturas", A / "12-facturas-historicas.csv")
    a = Asistente(c)
    a.hasta_revisar("oportunidades", A / "25-oportunidades.xlsx")
    a.revisar([("op", "excluir_errores")])
    a.confirmar()
    raro = "Titular;Sociedad;Buzón\r\nAna Raro;Raro Uno S.L.;ana@raro.example\r\n".encode()
    b = Asistente(c)
    b.subir("clientes", "raro.csv", raw=raro)
    b.archivo()
    b.columnas(c0="nombre", c1="empresa", c2="email", guardar="Mi gestoría")
    b.cancelar()
    esperado = {t: filas(c, t) for t in TIPOS}
    historial = text(c.get("/datos/historial").text)
    datos = copia(c)
    for dato in (b"\"imports\"", b"\"journals\"", b"\"past\"", b"\"presets\"", b"C-00001"):
        assert dato in datos, "la copia no incluye los datos nuevos"
    # Una copia truncada no se restaura a medias.
    rota = Crm()
    try:
        assert subprocess.run([rota.exe, "restore"], input=datos[: len(datos) // 2], cwd=rota.dir, env=rota.env(), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode != 0
    finally:
        rota.close()
    n = restaurar(datos)
    try:
        entrar(n)
        for t in TIPOS:
            igual(filas(n, t), esperado[t], f"{t} tras restaurar")
        igual(text(n.get("/datos/historial").text), historial, "historial tras restaurar")
        contiene(text(n.get("/datos").text), "Mi gestoría")
        # El lote restaurado se puede deshacer: el diario también se ha restaurado.
        igual(n.post("/datos/lote/2/deshacer", {"confirmo": "1"}).status, 303)
        igual(filas(n, "historico"), [])
        # Y se puede seguir importando con normalidad.
        r = importar(n, "productos", A / "14-libro-varias-hojas.xlsx")
        assert "/datos/lote/4" in r.path, r.path
    finally:
        n.close()


@prueba
def la_copia_no_junta_los_diarios_en_memoria(c):
    """Con muchas importaciones grandes, la copia se escribe por partes y es la misma, byte a byte."""
    importar(c, "clientes", "muchos.csv", raw=hoja("Nombre;Empresa;ID externo", *(f"Persona {n};Empresa «{n}»;M-{n}" for n in range(5000))))
    linea, _, resto = copia(c).partition(b"\n")
    escribe = lambda d: json.dumps(d, ensure_ascii=False, separators=(",", ":")).encode()
    datos = json.loads(linea)
    igual(escribe(datos), linea, "el formato de la copia")
    # La misma importación, sesenta veces.
    lotes = range(1, 61)
    datos["imports"] = [datos["imports"][0] | {"id": n} for n in lotes]
    datos["journals"] = [[n, datos["journals"][0][1]] for n in lotes]
    pesan = len(escribe(datos["journals"])) / 1e6
    entera = escribe(datos) + b"\n" + resto
    n = restaurar(entera)
    n.setup = ""  # Sin enlace: crearlo cambiaría los datos.
    try:
        n.start()
        memoria = lambda que: int(re.search(que + r":\s+(\d+)", open(f"/proc/{n.pid()}/status").read())[1]) / 1000
        with open(f"/proc/{n.pid()}/clear_refs", "w") as f:
            f.write("5")
        antes = memoria("VmHWM")
        assert copia(n) == entera, "la copia ha cambiado"
        sube = memoria("VmHWM") - antes
        assert sube < pesan, f"la copia ocupa {sube:.0f} MB en memoria y los diarios son {pesan:.0f} MB"
    finally:
        n.close()


# ── Ejecución ────────────────────────────────────────────────────────────────


def main():
    filtro = [a for a in sys.argv[1:] if not a.startswith("-")]
    elegidas = [p for p in PRUEBAS if not filtro or any(f in p.__name__ for f in filtro)]
    fallos = 0
    inicio = time.time()
    for p in elegidas:
        t0 = time.time()
        c = Crm()
        try:
            c.start()
            c.seed()
            p(c)
            print(f"ok     {p.__name__}  ({time.time() - t0:.1f} s)")
        except Exception as e:
            fallos += 1
            print(f"FALLA  {p.__name__}: {e}")
            if "-v" in sys.argv:
                traceback.print_exc()
            else:
                tb = traceback.extract_tb(e.__traceback__)
                print("       " + " ← ".join(f"{os.path.basename(f.filename)}:{f.lineno}" for f in tb[-3:]))
        finally:
            c.close()
    print(f"\n{len(elegidas) - fallos} de {len(elegidas)} pruebas correctas en {time.time() - inicio:.1f} s")
    sys.exit(1 if fallos else 0)


if __name__ == "__main__":
    main()
