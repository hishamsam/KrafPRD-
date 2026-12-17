# ---- Peringkat 1: Bina Frontend (Leptos WASM) & Backend (Axum) ----
FROM rust:1-bookworm AS builder

WORKDIR /app

# 1. Pasang sasaran kompilasi WebAssembly dan alat Trunk (binari statik musl — bebas isu GLIBC)
ARG TRUNK_VERSION=v0.22.2
RUN rustup target add wasm32-unknown-unknown \
    && ARCH="$(uname -m)" \
    && case "$ARCH" in \
        x86_64)  TRUNK_ARCH="x86_64-unknown-linux-musl" ;; \
        aarch64) TRUNK_ARCH="aarch64-unknown-linux-musl" ;; \
        *) echo "Unsupported architecture: $ARCH" >&2; exit 1 ;; \
    esac \
    && curl -fsSL "https://github.com/trunk-rs/trunk/releases/download/${TRUNK_VERSION}/trunk-${TRUNK_ARCH}.tar.gz" \
        | tar -xz -C /usr/local/bin trunk

# 2. Salin semua fail projek ke dalam container
COPY . .

# 3. Jalankan ujian unit pelayan & markdown sebelum membina artifak produksi
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/app/target \
    cargo test -p krafprd-server --bins && cargo test -p krafprd-markdown

# 4. Bina frontend ke dalam folder crates/app/dist
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/app/target \
    --mount=type=cache,target=/root/.cache/trunk \
    cd crates/app && trunk build --release

# 5. Bina binari backend produksi (krafprd-server), strip simbol, dan salin ke laluan luar cache-mount
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/app/target \
    cargo build --release -p krafprd-server \
    && cp /app/target/release/krafprd-server /tmp/krafprd-server \
    && strip /tmp/krafprd-server

# ---- Peringkat 2: Imej Runtime yang Ringan ----
FROM debian:bookworm-slim AS runtime

ARG GIT_SHA=unknown
LABEL org.opencontainers.image.title="KrafPRD" \
      org.opencontainers.image.description="Open-source BYOM specification & PRD studio in Bahasa Melayu and English" \
      org.opencontainers.image.licenses="MIT" \
      org.opencontainers.image.revision="${GIT_SHA}" \
      org.opencontainers.image.source="https://github.com/hishamsam/KrafPRD-"

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    libssl3 \
    curl \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

# Salin binari pelayan dan aset statik frontend daripada peringkat builder
COPY --from=builder /tmp/krafprd-server /app/krafprd-server
COPY --from=builder /app/crates/app/dist /app/dist

# Cipta direktori untuk pangkalan data SQLite
RUN mkdir -p /app/data

# Tetapan lalai container
ENV PORT=8787 \
    DATA_DIR=/app/data \
    KRAFPRD_STATIC_DIR=/app/dist

EXPOSE 8787

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD curl -fsS "http://127.0.0.1:${PORT}/api/health" || exit 1

CMD ["/app/krafprd-server"]
