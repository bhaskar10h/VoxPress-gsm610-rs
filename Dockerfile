# Reproducible build/test image for gsm610 (also used by the GitLab pipeline).
#   docker build -t gsm610-ci .
#   docker run --rm -v "$PWD":/src -w /src gsm610-ci cargo test
FROM rust:1-bookworm

RUN apt-get update \
 && apt-get install -y --no-install-recommends clang ffmpeg python3 \
 && rm -rf /var/lib/apt/lists/*

RUN rustup component add clippy rustfmt \
 && rustup target add thumbv7em-none-eabihf

# Build the C reference with clang.
ENV CC=clang
