# -------- Build stage --------
FROM rust:1.80 as builder
WORKDIR /app
RUN apt-get update && apt-get install -y pkg-config libssl-dev clang
COPY Cargo.toml Cargo.lock ./
# Create a dummy src to cache dependencies
RUN mkdir -p src && echo "fn main() {}" > src/main.rs
RUN cargo build --release || true
# Now copy real sources
COPY src ./src
COPY migrations ./migrations
RUN cargo build --release

# -------- Runtime stage --------
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y ca-certificates curl && update-ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /app/target/release/proxymanager /usr/local/bin/proxymanager
COPY migrations ./migrations
ENV RUST_LOG=info
EXPOSE 8080
CMD ["proxymanager"]
