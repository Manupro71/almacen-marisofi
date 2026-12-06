# Etapa 1: Compilación optimizada en Rust
FROM rust:1-bookworm AS builder

WORKDIR /app

# Copiar manifiestos primero para aprovechar caché de dependencias
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo "fn main() {}" > src/main.rs && cargo build --release && rm -rf src

# Copiar código fuente real y compilar
COPY src ./src
RUN touch src/main.rs && cargo build --release

# Etapa 2: Imagen final ultra ligera
FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

COPY --from=builder /app/target/release/marisofi-inventario /app/marisofi-inventario
COPY static ./static

ENV PORT=8080
ENV STATIC_DIR=/app/static
EXPOSE 8080

CMD ["/app/marisofi-inventario"]
