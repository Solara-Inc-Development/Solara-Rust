FROM rust:1.85-bookworm AS builder
WORKDIR /build
COPY . .
RUN cargo build --release --bin solara-server

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /data
COPY --from=builder /build/target/release/solara-server /usr/local/bin/solara-server
EXPOSE 25565/tcp
ENTRYPOINT ["/usr/local/bin/solara-server", "--config-dir", "/data"]
