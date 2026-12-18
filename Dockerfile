FROM node:24-trixie-slim@sha256:dba4ec110a0d6a2f5c030319586a231e634325e344b80577e25f9cbf303aa6f7 AS frontend
WORKDIR /build/web
COPY web/package.json web/package-lock.json ./
RUN --mount=type=cache,target=/root/.npm npm ci --no-audit --no-fund
COPY web/ ./
RUN npm run build

FROM rust:1.100.1-trixie@sha256:197e079cca950a0a98a9f397bc58ba4a2f5880904437a92cd43c02bf42245401 AS backend
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY src/ src/
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/build/target \
    cargo build --locked --release --jobs 3 && install -m 0555 target/release/itoms /itoms

FROM debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0 AS runtime
RUN apt-get update -o APT::Update::Error-Mode=any \
    && apt-get install -y --no-install-recommends --only-upgrade \
        libc-bin libc6 libssl3t64 libzstd1 login.defs openssl-provider-legacy passwd \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /opt/itoms
COPY --from=backend /itoms /usr/local/bin/itoms
COPY --from=frontend /build/web/dist/ web/
COPY migrations/ migrations/
COPY src/reports/fonts/OFL-NotoSansCJK.txt /usr/share/doc/itoms/OFL-NotoSansCJK.txt
USER 10001:10001
ENV ITOMS_ENV=production
EXPOSE 38180
ENTRYPOINT ["/usr/local/bin/itoms"]
