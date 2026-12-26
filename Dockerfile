# La imagen de Mostrador: un solo contenedor con todo.
#
# «docker build .» compila desde el código. Las versiones publicadas llevan los mismos ejecutables que se
# pueden descargar sueltos (--build-arg ORIGEN=hecho, con ellos en dist/).
ARG ORIGEN=compilar

FROM rust:1-alpine AS compilar
RUN apk add --no-cache build-base cmake perl linux-headers
WORKDIR /obra
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/obra/target \
    cargo build --locked --release && cp target/release/mostrador /mostrador

# Solo el programa, para descargarlo suelto: docker buildx build --target ejecutable --output dist .
FROM scratch AS ejecutable
COPY --from=compilar /mostrador /mostrador

FROM scratch AS hecho
ARG TARGETARCH
COPY dist/mostrador-linux-${TARGETARCH} /mostrador

FROM ${ORIGEN} AS programa

FROM alpine:3.25
RUN apk add --no-cache ca-certificates python3 py3-cryptography tzdata \
 && adduser -D -H -u 10001 mostrador \
 && install -d -o mostrador -g mostrador -m 700 /datos /run/mostrador
COPY --from=programa --chmod=755 /mostrador /usr/local/bin/mostrador
ENV MOSTRADOR_DATOS=/datos \
    MOSTRADOR_EN_MARCHA=/run/mostrador \
    MOSTRADOR_ESCUCHA=[::]:8080 \
    MOSTRADOR_ESCUCHA_HTTPS=[::]:8443 \
    TZ=Europe/Madrid
USER mostrador
WORKDIR /datos
VOLUME /datos
EXPOSE 8080 8443
HEALTHCHECK --interval=30s --timeout=8s --start-period=30s --start-interval=2s CMD ["mostrador", "salud"]
ENTRYPOINT ["mostrador"]
