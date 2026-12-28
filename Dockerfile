FROM node:24-trixie-slim@sha256:dba4ec110a0d6a2f5c030319586a231e634325e344b80577e25f9cbf303aa6f7 AS frontend
WORKDIR /build/web
COPY web/package.json web/package-lock.json ./
RUN --mount=type=cache,target=/root/.npm npm ci --no-audit --no-fund
COPY web/ ./
RUN npm run build

FROM rust:1.100.1-trixie@sha256:197e079cca950a0a98a9f397bc58ba4a2f5880904437a92cd43c02bf42245401 AS backend
RUN apt-get update -o APT::Update::Error-Mode=any \
    && apt-get install -y --no-install-recommends musl-tools \
    && rm -rf /var/lib/apt/lists/* \
    && rustup target add x86_64-unknown-linux-musl
ENV CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=musl-gcc
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY src/ src/
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/build/target \
    cargo build --locked --release --target x86_64-unknown-linux-musl --jobs 3 \
    && install -m 0555 target/x86_64-unknown-linux-musl/release/itoms /itoms \
    && readelf -l /itoms > /tmp/itoms-program-headers \
    && ! grep -q INTERP /tmp/itoms-program-headers

FROM gcr.io/distroless/static-debian13:nonroot@sha256:8ce6dd87e9823c5b48dcfb2c8604714ccb351ce59607327bcc4957448da279b5 AS runtime
WORKDIR /opt/itoms
COPY --from=backend /itoms /usr/local/bin/itoms
COPY --from=frontend /build/web/dist/ web/
COPY migrations/ migrations/
COPY src/reports/fonts/OFL-NotoSansCJK.txt /usr/share/doc/itoms/OFL-NotoSansCJK.txt
USER 10001:10001
ENV ITOMS_ENV=production
EXPOSE 38180
ENTRYPOINT ["/usr/local/bin/itoms"]
