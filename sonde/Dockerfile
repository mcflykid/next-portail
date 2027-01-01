# Contexte limité à la sonde et à son contrat partagé.
# Base Alpine à fournir par empreinte et version apk à figer sur le banc.
ARG SONDE_ALPINE
FROM rust:1.101.0-alpine@sha256:8d4d01b8a90fa378730b35ca7a07c6dae02c95a3b4ca5e4905807206f26ae997 AS builder
WORKDIR /build
RUN apk add --no-cache musl-dev build-base
COPY sonde/Cargo.toml sonde/Cargo.lock sonde/main.rs sonde/disks.rs sonde/host.rs sonde/
COPY src/smart_wire.rs src/
COPY src/monitoring/physical.rs src/monitoring/
ENV RUSTFLAGS="-Cstrip=symbols --remap-path-prefix=/usr/local/cargo=/cargo"
RUN cargo build --release --locked --manifest-path sonde/Cargo.toml --bin next-portail-smart

FROM ${SONDE_ALPINE}
ARG SMARTMONTOOLS_VERSION
RUN test -n "$SMARTMONTOOLS_VERSION" && apk add --no-cache "smartmontools=${SMARTMONTOOLS_VERSION}" && test -x /usr/sbin/smartctl
COPY --from=builder --chmod=0555 /build/sonde/target/release/next-portail-smart /usr/local/bin/next-sonde
COPY --chmod=0444 LICENSE licenses/cargo.txt licenses/rust/rust-runtime.txt /usr/share/licenses/next-sonde/
USER 1000:1000
ENTRYPOINT ["/usr/local/bin/next-sonde"]
