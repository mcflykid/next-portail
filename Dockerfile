FROM rust:1.101.0-alpine@sha256:8d4d01b8a90fa378730b35ca7a07c6dae02c95a3b4ca5e4905807206f26ae997 AS builder
WORKDIR /build
RUN apk add --no-cache musl-dev build-base
COPY Cargo.toml Cargo.lock build.rs config.example.yaml ./
COPY site/modules/ site/modules/
COPY src/ src/
ENV RUSTFLAGS="-Cstrip=symbols --remap-path-prefix=/usr/local/cargo=/cargo"
RUN cargo build --locked --release
# BuildKit 0.20.2 peut retirer la traversée des sous-répertoires avec COPY --chmod et X.
COPY site/ /public/
RUN find /public -type d -exec chmod 0755 {} + \
    && find /public -type f -exec chmod 0644 {} +
RUN mkdir /layout && mkdir -m 0700 /layout/appdata /layout/out

FROM caddy:2.11.9-alpine@sha256:003a97808e781aa9f7e75cc2f43d34d461099031faf5e20faefb9f61126836f0
LABEL org.opencontainers.image.source="https://github.com/mcflykid/next-portail" \
      org.opencontainers.image.licenses="Apache-2.0" \
      org.opencontainers.image.title="Next Portail"
COPY --from=builder --chmod=0555 /build/target/release/next-portal /usr/local/bin/next-portal
COPY --from=builder --chown=1000:1000 /layout/ /
COPY --chmod=0555 portal-start /usr/local/bin/portal-start
COPY --chmod=0444 Caddyfile /etc/caddy/Caddyfile
COPY --from=builder --chown=1000:1000 /public/ /site/
COPY --chmod=u=rwX,go=rX LICENSE ICONS.md THIRD_PARTY.md licenses/cargo.txt licenses/alpine-3.24.4-NOTICE.txt licenses/caddy-go.txt licenses/rust/rust-runtime.txt /usr/share/licenses/next-portail/
USER 1000:1000
ENV PORTAL_APPDATA=/appdata
EXPOSE 8080
HEALTHCHECK --interval=15s --timeout=6s --start-period=20s --retries=3 CMD ["/usr/local/bin/portal-start","--health"]
ENTRYPOINT ["/usr/local/bin/portal-start"]
CMD ["--network"]
