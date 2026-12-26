/* Reloj de pruebas para la batería de «Equipo y permisos».
 *
 * Se carga con LD_PRELOAD únicamente en instancias aisladas de prueba y adelanta
 * los relojes del proceso sin tocar el del sistema. Sirve para comprobar, en
 * segundos, comportamientos que dependen del paso del tiempo: la caducidad de la
 * verificación reciente (10 minutos), de las invitaciones (7 días) y de las
 * solicitudes pendientes (24 horas).
 *
 * El desfase se lee de un archivo de 16 bytes cuya ruta llega en MOS_RELOJ:
 *   bytes 0-7   segundos que se suman al reloj monótono (sesiones, verificación)
 *   bytes 8-15  segundos que se suman al reloj de pared (fechas, códigos TOTP)
 * Si la variable no existe o el archivo no se puede abrir, no cambia nada.
 */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdlib.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>

static volatile int64_t *desfase;
static int (*real)(clockid_t, struct timespec *);

__attribute__((constructor)) static void preparar(void) {
    real = dlsym(RTLD_NEXT, "clock_gettime");
    const char *ruta = getenv("MOS_RELOJ");
    if (!ruta) return;
    int fd = open(ruta, O_RDONLY | O_CLOEXEC);
    if (fd < 0) return;
    void *m = mmap(NULL, 16, PROT_READ, MAP_SHARED, fd, 0);
    close(fd);
    if (m != MAP_FAILED) desfase = m;
}

int clock_gettime(clockid_t reloj, struct timespec *t) {
    if (!real) real = dlsym(RTLD_NEXT, "clock_gettime");
    int r = real(reloj, t);
    if (r == 0 && desfase) {
        if (reloj == CLOCK_REALTIME || reloj == CLOCK_REALTIME_COARSE)
            t->tv_sec += desfase[1];
        else if (reloj == CLOCK_MONOTONIC || reloj == CLOCK_MONOTONIC_COARSE || reloj == CLOCK_MONOTONIC_RAW || reloj == CLOCK_BOOTTIME)
            t->tv_sec += desfase[0];
    }
    return r;
}
