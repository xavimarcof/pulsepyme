# Copias de seguridad

Cada noche, a las 03:15, se hace una copia de lo que hace falta para volver a empezar: clientes, presupuestos, facturas, proyectos, correo, archivos, cuentas conectadas, quién puede entrar y las claves. Si el equipo estaba apagado, se hace al poco de encenderlo. Antes de darla por buena se restaura aparte y se vuelve a leer entera: una copia que no se ha probado no es una copia.

Se quedan fuera tres cosas pequeñas: los archivos adjuntos de los correos que aún no has enviado, qué móviles reciben avisos (se activan otra vez en cada uno) y los cambios del buzón que estuvieran a medio pasar a tu proveedor.

## Lo único que tienes que hacer tú

1. **Apuntar la clave.** Está en Ajustes → Copias de seguridad, o con `pulsepyme clave`. En esa misma pantalla puedes comprobar que la has copiado bien. Sin ella, las copias no se abren, y nadie puede recuperarla por ti.
2. **Llevarte una copia fuera.** Están en el mismo equipo que los datos: si se rompe, se van con él. Descarga una de vez en cuando desde esa misma pantalla, o automatízalo.

Si tu proveedor ya copia el servidor entero, lo segundo lo tienes hecho.

### Llevarlas fuera solas

Los archivos van cifrados: se pueden dejar en cualquier sitio. Por ejemplo, cada mañana, a otro equipo:

```bash
pulsepyme copia - | ssh copias@otro-equipo 'cat > pulsepyme-$(date +%F).age'
```

O la carpeta entera con [rclone](https://rclone.org), [restic](https://restic.net) o lo que uses. Con Docker está en el volumen `pulsepyme`, dentro de `copias/`; sin Docker, en `/var/lib/pulsepyme/copias/`.

## Recuperar una

```bash
pulsepyme restaurar pulsepyme-20260115-031500.tar.gz.age
```

En el mismo servidor no pide nada más. En otro, pide la clave. Lo que hubiera antes se aparta en una carpeta, no se borra. `pulsepyme copias` enseña las que hay. Si se corta a mitad, repítela: hasta que acabe una, el CRM no arranca.

Si lo pusiste en marcha tú con Docker Compose, sin el instalador, hay que parar antes el CRM:

```bash
docker compose stop pulsepyme
docker compose run --rm pulsepyme restaurar pulsepyme-20260115-031500.tar.gz.age
docker compose up -d
```

## Si algo se estropea

**El disco se llena.** El CRM deja de guardar, lo dice en la pantalla y sigue enseñando lo que ya había. En cuanto haces sitio vuelve solo, en unos segundos, sin reiniciar nada. `pulsepyme estado` avisa cuando queda menos de medio giga.

**El archivo de los datos se daña**, por un corte de luz o un disco que falla. El CRM no arranca y te dice qué copia restaurar. Nunca empieza de cero por su cuenta si ve que ya había datos.

## Si has borrado a un contacto

Al borrarlo del CRM no se toca lo que ya estaba copiado: sigue en las copias hechas antes, hasta que caducan. Se guardan 30 días (se cambia con `PULSEPYME_COPIAS_DIAS`) y las tres últimas siempre. Las que te hayas llevado fuera las tienes que borrar tú. Y si restauras una de antes, el contacto vuelve: bórralo otra vez.

## Sin PulsePyme también se abren

El formato es [age](https://age-encryption.org), que tiene programas para todos los sistemas, y dentro hay un `tar.gz` normal con los datos en JSON. Tus datos son tuyos aunque un día este proyecto desaparezca:

```bash
age -d pulsepyme-20260115-031500.tar.gz.age | tar xz
```

El archivo `LEEME.txt` de dentro explica qué es cada cosa.
