# ---- Peringkat 1: Bina Frontend (Leptos WASM) & Backend (Axum) ----
FROM rust:1-bookworm AS builder

WORKDIR /app

# 1. Pasang sasaran kompilasi WebAssembly dan alat Trunk (binari pra-bina)
ARG TRUNK_VERSION=v0.22.2
RUN rustup target add wasm32-unknown-unknown \
    && ARCH="$(uname -m)" \
    && case "$ARCH" in \
        x86_64)  TRUNK_ARCH="x86_64-unknown-linux-gnu" ;; \
        aarch64) TRUNK_ARCH="aarch64-unknown-linux-gnu" ;; \
        *) echo "Unsupported architecture: $ARCH" >&2; exit 1 ;; \
    esac \
    && curl -fsSL "https://github.com/trunk-rs/trunk/releases/download/${TRUNK_VERSION}/trunk-${TRUNK_ARCH}.tar.gz" \
        | tar -xz -C /usr/local/bin trunk

# 2. Salin semua fail projek ke dalam container
COPY . .

# 3. Bina frontend ke dalam folder crates/app/dist
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/app/target \
    --mount=type=cache,target=/root/.cache/trunk \
    cd crates/app && trunk build --release

# 4. Bina binari backend produksi (krafprd-server)
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/app/target \
    cargo build --release -p krafprd-server \
    && cp /app/target/release/krafprd-server /app/krafprd-server

# ---- Peringkat 2: Imej Runtime yang Ringan ----
FROM debian:bookworm-slim AS runtime

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    libssl3 \
    curl \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

# Salin binari pelayan dan aset statik frontend daripada peringkat builder
COPY --from=builder /app/krafprd-server /app/krafprd-server
COPY --from=builder /app/crates/app/dist /app/dist

# Cipta direktori untuk pangkalan data SQLite
RUN mkdir -p /app/data

# Tetapan lalai container
ENV PORT=8787 \
    DATA_DIR=/app/data \
    KRAFPRD_STATIC_DIR=/app/dist

EXPOSE 8787

CMD ["/app/krafprd-server"]
