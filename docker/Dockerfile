# Build environment: Rust + Zig + cargo-zigbuild for PocketBook (armv7, glibc 2.23).
FROM rust:1.89-bookworm

RUN apt-get update \
    && apt-get install -y --no-install-recommends python3-pip \
    && rm -rf /var/lib/apt/lists/* \
    && pip3 install --break-system-packages --no-cache-dir ziglang==0.13.0

RUN rustup target add armv7-unknown-linux-gnueabi \
    && cargo install cargo-zigbuild --version 0.20.1 --locked

WORKDIR /src
