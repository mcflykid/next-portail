# Contexte limité à la sonde et à son contrat partagé.
FROM rust:1.101.0-alpine@sha256:8d4d01b8a90fa378730b35ca7a07c6dae02c95a3b4ca5e4905807206f26ae997 AS builder
WORKDIR /build
RUN apk add --no-cache musl-dev build-base
COPY sonde/Cargo.toml sonde/Cargo.lock sonde/main.rs sonde/disks.rs sonde/host.rs sonde/
COPY src/smart_wire.rs src/
COPY src/monitoring/physical.rs src/monitoring/
ENV RUSTFLAGS="-Cstrip=symbols --remap-path-prefix=/usr/local/cargo=/cargo"
RUN cargo build --release --locked --manifest-path sonde/Cargo.toml --bin next-portail-smart

FROM alpine:3.24.4@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf
RUN apk add --no-cache smartmontools=7.5-r0 && test -x /usr/sbin/smartctl
COPY --from=builder --chmod=0555 /build/sonde/target/release/next-portail-smart /usr/local/bin/next-sonde
COPY --chmod=0444 LICENSE licenses/cargo.txt licenses/rust/rust-runtime.txt \
    licenses/alpine-3.24.4-NOTICE.txt licenses/alpine-3.24.4-sonde-NOTICE.txt /usr/share/licenses/next-sonde/
USER 1000:1000
ENTRYPOINT ["/usr/local/bin/next-sonde"]
