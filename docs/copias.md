# Copias de seguridad

Cada noche, a las 03:15, se hace una copia de **todo**: clientes, presupuestos, facturas, proyectos, correo, archivos, cuentas conectadas, quién puede entrar y las claves. Si el equipo estaba apagado, se hace al poco de encenderlo. Antes de darla por buena se restaura aparte y se vuelve a leer entera: una copia que no se ha probado no es una copia.

## Lo único que tienes que hacer tú

1. **Apuntar la clave.** Está en Ajustes → Copias de seguridad, o con `mostrador clave`. Sin ella, las copias no se abren, y nadie puede recuperarla por ti.
2. **Llevarte una copia fuera.** Están en el mismo equipo que los datos: si se rompe, se van con él. Descarga una de vez en cuando desde esa misma pantalla, o automatízalo.

Si tu proveedor ya copia el servidor entero, lo segundo lo tienes hecho.

### Llevarlas fuera solas

Los archivos van cifrados: se pueden dejar en cualquier sitio. Por ejemplo, cada mañana, a otro equipo:

```bash
mostrador copia - | ssh copias@otro-equipo 'cat > mostrador-$(date +%F).age'
```

O la carpeta entera con [rclone](https://rclone.org), [restic](https://restic.net) o lo que uses. Con Docker está en el volumen `mostrador`, dentro de `copias/`; sin Docker, en `/var/lib/mostrador/copias/`.

## Recuperar una

```bash
mostrador restaurar mostrador-20260115-031500.tar.gz.age
```

En el mismo servidor no pide nada más. En otro, pide la clave. Lo que hubiera antes se aparta en una carpeta, no se borra.

## Sin Mostrador también se abren

El formato es [age](https://age-encryption.org), que tiene programas para todos los sistemas, y dentro hay un `tar.gz` normal con los datos en JSON. Tus datos son tuyos aunque un día este proyecto desaparezca:

```bash
age -d mostrador-20260115-031500.tar.gz.age | tar xz
```

El archivo `LEEME.txt` de dentro explica qué es cada cosa.
