# ---- build ---------------------------------------------------------------
FROM rust:1-bookworm AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY server ./server
COPY tools ./tools
ARG ASSET_VERSION=dev
ENV ASSET_VERSION=$ASSET_VERSION
RUN cargo build --release -p server -p asset-strip
# Users get the client without comments and indentation (docs/023).
COPY web ./web
RUN ./target/release/asset-strip web web-min

# ---- runtime -------------------------------------------------------------
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=build /app/target/release/server /usr/local/bin/server
COPY --from=build /app/web-min ./web
COPY packages ./packages
ENV BIND=0.0.0.0:8080 \
    STATIC_DIR=/app/web \
    PACKAGES_DIR=/app/packages \
    DATABASE_PATH=/app/data/crm.db
VOLUME /app/data
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --start-period=5s --retries=3 CMD curl -fsS -o /dev/null http://127.0.0.1:8080/healthz || exit 1
CMD ["server"]
