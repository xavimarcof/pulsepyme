"""Personas ficticias del simulador de correo: plantilla, contactos del CRM, leads y proveedores.

Los diez contactos coinciden con los de `tests/permisos/demo.py` (mismos nombres, empresas,
correos y fases). Los demás remitentes NO están en el CRM. Todos los dominios son reservados.
"""
from mundo import D, DIRECCION, EMPRESA, WEB, persona

# --------------------------------------------------------------- Plantilla
def _equipo(nombre, cargo, n):
    quita = str.maketrans("áéíóúñÁÉÍÓÚ", "aeiounAEIOU")
    a = ".".join(nombre.lower().translate(quita).split()) + "@" + D
    return persona(nombre, a, cargo, EMPRESA, f"600 000 1{n:02d}", DIRECCION, WEB, legal=n in (1, 2, 6))


ANA = _equipo("Ana García", "Directora general", 1)
BRUNO = _equipo("Bruno Vidal", "Responsable de administración", 2)
CARLA = _equipo("Carla Ruiz", "Directora comercial", 3)
CARLOS = _equipo("Carlos Mora", "Comercial zona norte", 4)
LAURA = _equipo("Laura Gil", "Comercial zona sur", 5)
FEDE = _equipo("Fede Soto", "Técnico de facturación", 6)
GEMA = _equipo("Gema Pons", "Contable", 7)
HUGO = _equipo("Hugo Leal", "Jefe de proyectos", 8)
INES = _equipo("Inés Vera", "Diseñadora", 9)
JAVI = _equipo("Javi Roca", "Atención al cliente", 10)
MARTA_S = _equipo("Marta Sanz", "Marketing", 11)
OSCAR = _equipo("Óscar Luna", "Comercial en prácticas", 13)

HOLA = "hola@" + D
VENTAS = "ventas@" + D
ADMIN = "administracion@" + D
B_HOLA = {"n": EMPRESA, "a": HOLA}
B_VENTAS = {"n": "Ventas · " + EMPRESA, "a": VENTAS}
B_ADMIN = {"n": "Administración · " + EMPRESA, "a": ADMIN}

# ------------------------------------------------- Contactos que están en el CRM
CONTACTOS = [
    {"nombre": "Marta Ferrer", "empresa": "Clínica Dental Sonrisa", "correo": "marta@cliente1.example", "fase": "Cliente", "telefono": "600 001 001"},
    {"nombre": "Jordi Puig", "empresa": "Talleres Puig e Hijos", "correo": "jordi@cliente2.example", "fase": "Cliente", "telefono": "600 002 002"},
    {"nombre": "Lucía Navarro", "empresa": "Navarro Abogados", "correo": "lucia@cliente3.example", "fase": "Oportunidad", "telefono": "600 003 003"},
    {"nombre": "Andrés Molina", "empresa": "Restaurante La Brasa", "correo": "andres@cliente4.example", "fase": "Oportunidad", "telefono": "600 004 004"},
    {"nombre": "Carmen Ortiz", "empresa": "Floristería Ortiz", "correo": "carmen@cliente5.example", "fase": "Lead", "telefono": "600 005 005"},
    {"nombre": "Pablo Serrano", "empresa": "Gimnasio Impulso", "correo": "pablo@cliente6.example", "fase": "Lead", "telefono": "600 006 006"},
    {"nombre": "Elena Vidal", "empresa": "Academia Vidal", "correo": "elena@cliente7.example", "fase": "Lead", "telefono": "600 007 007"},
    {"nombre": "Sergio Campos", "empresa": "Reformas Campos", "correo": "sergio@cliente8.example", "fase": "Cliente", "telefono": "600 008 008"},
    {"nombre": "Rosa Marín", "empresa": "Óptica Mirada", "correo": "rosa@cliente9.example", "fase": "Lead", "telefono": "600 009 009"},
    {"nombre": "Tomás Rey", "empresa": "Fisioterapia Avance", "correo": "tomas@cliente10.example", "fase": "Oportunidad", "telefono": "600 010 010"},
]


def _c(i, cargo, direccion="", **kw):
    c = CONTACTOS[i - 1]
    return persona(c["nombre"], c["correo"], cargo, c["empresa"], c["telefono"], direccion, **kw)


MARTA = _c(1, "Directora", "Avenida de la Muestra 14, 1.º B, 28020 Madrid", sep=True)
JORDI = _c(2, "Gerente", "Polígono Industrial Norte 4, 08201 Sabadell", estilo="outlook", legal=True)
LUCIA = _c(3, "Socia directora", "Calle del Foro 7, 3.ª planta, 47001 Valladolid", estilo="outlook", legal=True)
ANDRES = _c(4, "", firma="Andrés Molina\nRestaurante La Brasa · Reservas: 600 004 004")
CARMEN = _c(5, "", firma="Carmen\nFloristería Ortiz")
PABLO = _c(6, "Director", "Calle del Deporte 22, 50010 Zaragoza", sep=True)
ELENA = _c(7, "Coordinadora", "Plaza del Saber 3, 37002 Salamanca")
SERGIO = _c(8, "", firma="Sergio Campos\nReformas Campos · 600 008 008\nReformas integrales, cocinas y baños")
ROSA = _c(9, "Propietaria", "Calle de la Lente 5, 46003 Valencia")
TOMAS = _c(10, "Fisioterapeuta colegiado", "Paseo de la Salud 18, 48009 Bilbao", sep=True)

# Parecidos que NO deben vincularse a los contactos (mismo dominio y otra persona, o mismo nombre y otro dominio).
RAUL_FERRER = persona("Raúl Ferrer", "raul@cliente1.example", "Administración", "Clínica Dental Sonrisa", "600 001 077")
MARTA_OTRA = persona("Marta Ferrer", "marta.ferrer@correo-personal.example", firma="Marta Ferrer")
NURIA_PUIG = persona("Núria Puig", "nuria@cliente2.example", "Recambios y almacén", "Talleres Puig e Hijos", "600 002 045", estilo="outlook")
JORDI_OTRO = persona("Jordi Puig", "jordi.puig@puig-consultores.example", "Consultor", "Puig Consultores", "600 220 318", sep=True)
LUCIA_OTRA = persona("Lucía Navarro", "lucia@cliente3.example.com", firma="Lucía Navarro Giménez\nProfesora de piano")
ANDRES_OTRO = persona("Andrés Molina", "andres@cliente44.example", "Compras", "Molina Distribuciones", "600 044 044")
SERGIO_HIJO = persona("Sergio Campos (hijo)", "sergio.jr@cliente8.example", firma="Sergio hijo\nReformas Campos")

# --------------------------------------------------- Leads nuevos (no están en el CRM)
INIGO = persona("Íñigo Beltrán", "inigo@panaderia-loreto.example", "", "Panadería Loreto", "600 100 201", "Calle del Horno 3, 31001 Pamplona")
NOELIA = persona("Noelia Castaño", "noelia.castano@veterinaria-huellas.example", "Directora clínica", "Centro Veterinario Huellas", "600 100 202", "Avenida del Parque 51, 33201 Gijón", sep=True)
RUBEN = persona("Rubén Ochoa", "ruben@ochoa-clima.example", "Gerente", "Ochoa Climatización", "600 100 203", estilo="outlook")
PATRICIA = persona("Patricia Lozano", "p.lozano@lozano-asesores.example", "Socia", "Lozano & Asociados Asesores", "600 100 204", "Calle del Balance 12, 2.º, 30001 Murcia", estilo="outlook", legal=True)
MATEO = persona("Mateo Fuentes", "mateo@bodegafuentes.example", "", "Bodega Fuentes del Valle", "600 100 205", "Camino de las Viñas s/n, 26200 Haro")
SILVIA = persona("Silvia Arroyo", "silvia@yogacalma.example", firma="Silvia Arroyo\nEstudio de Yoga Calma\nwww.yogacalma.example")
GONZALO = persona("Gonzalo Pardo", "gonzalo.pardo@autoescuelapardo.example", "Director", "Autoescuela Pardo", "600 100 207", sep=True)
BEATRIZ = persona("Beatriz Sáez", "beatriz@inmosaez.example", "Agente inmobiliaria", "Inmobiliaria Sáez", "600 100 208", "Calle del Portal 9, 29001 Málaga", estilo="outlook")
DANIEL = persona("Daniel Cortés", "daniel@ferreteriacortes.example", firma="Daniel Cortés\nFerretería Cortés, desde 1974")
IRENE = persona("Irene Maldonado", "irene@peluqueriairene.example", firma="Irene")
VICTOR = persona("Víctor Hidalgo", "victor.hidalgo@hidalgotransportes.example", "Director de operaciones", "Hidalgo Transportes", "600 100 211", "Polígono La Ruta, parcela 8, 45200 Illescas (Toledo)", estilo="outlook", legal=True)
ALICIA = persona("Alicia Romero", "direccion@escuelapasitos.example", "Directora", "Escuela Infantil Pasitos", "600 100 212")
OSCAR_B = persona("Óscar Benítez", "reservas@hotelencina.example", "", "Hotel Rural La Encina", "600 100 213", "Carretera de la Sierra km 12, 10400 Jaraíz de la Vera", sep=True)
NURIA_E = persona("Nuria Esteban", "nuria@libreriaesteban.example", "", "Librería Esteban", "600 100 214")
FERNANDO = persona("Fernando Quiroga", "fquiroga@quirogaabogados.example", "Abogado", "Quiroga Abogados", "600 100 215", "Calle de la Toga 2, 15003 A Coruña", estilo="outlook", legal=True)
TERESA = persona("Teresa Lamas", "teresa@podologialamas.example", "Podóloga", "Clínica Podológica Lamas", "600 100 216")
JOAQUIN = persona("Joaquín Bravo", "joaquin@bravocatering.example", "", "Bravo Catering", "600 100 217", sep=True)
MONICA = persona("Mónica Peña", "monica@penainteriorismo.example", "Interiorista", "Peña Interiorismo", "600 100 218", "Calle del Boceto 16, 41004 Sevilla")
SIN_NOMBRE = {"n": "", "a": "taller.mecanico.rios@correo-libre.example", "firma": "Taller Ríos", "estilo": "gmail", "corto": "", "sep": False}

# ------------------------------------------------------------ Proveedores
NIMBO_FACT = persona("Nimbo Alojamiento · Facturación", "facturacion@nimbo-alojamiento.example", firma="Departamento de Facturación\nNimbo Alojamiento Web S.L.\nÁrea de cliente: https://clientes.nimbo-alojamiento.example")
NIMBO_SOP = persona("Soporte Nimbo", "soporte@nimbo-alojamiento.example", firma="Equipo de Soporte\nNimbo Alojamiento Web S.L.\nCentro de ayuda: https://ayuda.nimbo-alojamiento.example")
DOMINIA = persona("Dominia Registros", "avisos@dominia-registros.example", firma="Dominia Registros\nhttps://panel.dominia-registros.example")
PILAR = persona("Pilar Rivas", "pilar.rivas@gestoria-almena.example", "Asesora fiscal y contable", "Gestoría Almena", "600 300 401", "Calle del Asiento 8, 1.º, 28010 Madrid", estilo="outlook", legal=True)
NOMINAS = persona("Gestoría Almena · Laboral", "laboral@gestoria-almena.example", "", "Gestoría Almena", "600 300 402", estilo="outlook", legal=True)
FOTOGRAFO = persona("Álex Durán", "alex@duranfotografia.example", "Fotógrafo", "Durán Fotografía", "600 300 410", sep=True)
REDACTORA = persona("Sara Olmos", "sara@olmos-textos.example", "Redactora y correctora", "", "600 300 411")
SEGUROS = persona("Correduría Amparo", "polizas@correduria-amparo.example", firma="Correduría de Seguros Amparo\nAtención a empresas: 600 300 420")
