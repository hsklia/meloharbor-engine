FROM rust:alpine@sha256:8d0e82abfdf9a38071e07cabc5afba4ddbe077631a80e4e742a760c38beadc33
RUN apk add --no-cache build-base cmake perl clang linux-headers git
WORKDIR /source/minis
ENV CARGO_TARGET_DIR=/output/target
ENV RUSTFLAGS="-C target-feature=+crt-static -C relocation-model=static"
CMD ["cargo", "build", "--release", "--locked", "--jobs", "4", "--target", "aarch64-unknown-linux-musl"]
