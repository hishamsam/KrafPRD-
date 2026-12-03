# ---- Peringkat 1: Bina Frontend (Leptos WASM) & Backend (Axum) ----
FROM rust:1-bookworm AS builder

WORKDIR /app

# 1. Pasang sasaran kompilasi WebAssembly dan alat Trunk
RUN rustup target add wasm32-unknown-unknown \
    && cargo install --locked trunk

# 2. Salin semua fail projek ke dalam container
COPY . .

# 3. Bina frontend ke dalam folder crates/app/dist
RUN cd crates/app && trunk build --release

# 4. Bina binari backend produksi (krafprd-server)
RUN cargo build --release -p krafprd-server

# ---- Peringkat 2: Imej Runtime yang Ringan ----
FROM debian:bookworm-slim AS runtime

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    libssl3 \
    curl \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

# Salin binari pelayan dan aset statik frontend daripada peringkat builder
COPY --from=builder /app/target/release/krafprd-server /app/krafprd-server
COPY --from=builder /app/crates/app/dist /app/dist

# Cipta direktori untuk pangkalan data SQLite
RUN mkdir -p /app/data

# Tetapan lalai container
ENV PORT=8787 \
    DATA_DIR=/app/data \
    KRAFPRD_STATIC_DIR=/app/dist

EXPOSE 8787

CMD ["/app/krafprd-server"]
