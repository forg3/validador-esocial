# Uso: podman run -p 127.0.0.1:8000:8000 -v validador:/dados -e ESOCIAL_SENHA=... ghcr.io/forg3/validador-esocial
FROM debian:bookworm-slim
ARG TARGETARCH
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates tzdata && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --no-create-home --shell /usr/sbin/nologin esocial \
    && install -d -m 0700 -o 10001 -g 10001 /dados
COPY dist/${TARGETARCH}/validador-esocial /usr/bin/validador-esocial
ENV TZ=America/Sao_Paulo
USER 10001:10001
VOLUME /dados
EXPOSE 8000
# 0.0.0.0 só dentro do container; publique a porta em 127.0.0.1.
ENTRYPOINT ["/usr/bin/validador-esocial", "-porta", "8000", "-dados", "/dados", "-sem-navegador", "-host", "0.0.0.0"]
