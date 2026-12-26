# La imagen de PulsePyme: un solo contenedor con todo.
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
    cargo build --locked --release && cp target/release/pulsepyme /pulsepyme

# Solo el programa, para descargarlo suelto: docker buildx build --target ejecutable --output dist .
FROM scratch AS ejecutable
COPY --from=compilar /pulsepyme /pulsepyme

FROM scratch AS hecho
ARG TARGETARCH
COPY dist/pulsepyme-linux-${TARGETARCH} /pulsepyme

FROM ${ORIGEN} AS programa

FROM alpine:3.23
RUN apk add --no-cache ca-certificates python3 py3-cryptography tzdata \
 && adduser -D -H -u 10001 pulsepyme \
 && install -d -o pulsepyme -g pulsepyme -m 700 /datos /run/pulsepyme
COPY --from=programa --chmod=755 /pulsepyme /usr/local/bin/pulsepyme
ENV PULSEPYME_DATOS=/datos \
    PULSEPYME_EN_MARCHA=/run/pulsepyme \
    PULSEPYME_ESCUCHA=[::]:8080 \
    PULSEPYME_ESCUCHA_HTTPS=[::]:8443 \
    TZ=Europe/Madrid
USER pulsepyme
WORKDIR /datos
VOLUME /datos
EXPOSE 8080 8443
HEALTHCHECK --interval=30s --timeout=8s --start-period=30s --start-interval=2s CMD ["pulsepyme", "salud"]
ENTRYPOINT ["pulsepyme"]
