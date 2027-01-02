# Contexte limité à la sonde et à son contrat partagé.
FROM rust:1.101.0-alpine@sha256:8d4d01b8a90fa378730b35ca7a07c6dae02c95a3b4ca5e4905807206f26ae997 AS builder
WORKDIR /build
RUN apk add --no-cache musl-dev build-base
COPY sonde/Cargo.toml sonde/Cargo.lock sonde/main.rs sonde/disks.rs sonde/host.rs sonde/system.rs sonde/storage.rs sonde/containers.rs sonde/pairing.rs sonde/diagnostic.rs sonde/
COPY src/context/probe_key.rs src/context/
COPY src/journal/limite.rs src/journal/
COPY src/smart_wire.rs src/
COPY src/smart_wire/storage.rs src/smart_wire/containers.rs src/smart_wire/
COPY src/monitoring/physical.rs src/monitoring/
ENV RUSTFLAGS="-Cstrip=symbols --remap-path-prefix=/usr/local/cargo=/cargo"
RUN cargo build --release --locked --manifest-path sonde/Cargo.toml --bin next-portail-smart
RUN mkdir -p /image/usr/local/bin /image/run \
 && mkdir -m 0700 /image/run/next-probe \
 && chown 1000:1000 /image/run/next-probe \
 && install -m 0555 /build/sonde/target/release/next-portail-smart /image/usr/local/bin/next-sonde

FROM alpine:3.24.4@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf AS base
FROM base AS tools
RUN apk add --no-cache smartmontools=7.5-r0 && test -x /usr/sbin/smartctl
# Garder la base APK pour la traçabilité, sans service smartd ni mise à jour.
# Même couche de lecture à provenance identique, quel que soit le jour du build.
RUN mkdir -p /suite/etc/apk /suite/lib/apk /suite/usr/lib /suite/usr/sbin /suite/usr/share/smartmontools \
 && cp /etc/apk/world /suite/etc/apk/ \
 && cp -a /lib/apk/db /suite/lib/apk/ \
 && cp -a /usr/lib/libgcc_s.so.1 /usr/lib/libstdc++.so.6* /suite/usr/lib/ \
 && cp /usr/sbin/smartctl /suite/usr/sbin/ \
 && cp /usr/share/smartmontools/drivedb.h /suite/usr/share/smartmontools/ \
 && find /suite -exec touch -h -t 200001010000 {} +

FROM base
COPY --link --from=tools /suite/ /
COPY --from=builder /image/ /
COPY --chmod=u=rwX,go=rX LICENSE licenses/cargo.txt licenses/rust/rust-runtime.txt \
    licenses/alpine-3.24.4-NOTICE.txt licenses/alpine-3.24.4-sonde-NOTICE.txt /usr/share/licenses/next-sonde/
LABEL org.opencontainers.image.title="Next Sonde" \
      org.opencontainers.image.source="https://github.com/mcflykid/next-portail" \
      org.opencontainers.image.licenses="Apache-2.0"
HEALTHCHECK --interval=15s --timeout=2s --start-period=20s --retries=3 CMD ["/usr/local/bin/next-sonde","--health"]
USER 1000:1000
ENTRYPOINT ["/usr/local/bin/next-sonde"]
