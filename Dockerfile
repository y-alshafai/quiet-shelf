FROM debian:trixie-slim AS llvm
ARG TARGETARCH
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl xz-utils
RUN set -eu; \
    case "$TARGETARCH" in \
      arm64) host=aarch64; sha=b2cf20bc5e8ca2a1c9a15b4d060ab8de51cde47df4c98dd3eb4e7fab755bf4b7 ;; \
      amd64) host=x86_64; sha=a6e2251b0e80035795726afe6b8f5be7c095826ff28434188ce18c4b82f0802b ;; \
      *) exit 1 ;; \
    esac; \
    file="llvm-mingw-20261202-ucrt-ubuntu-22.04-$host.tar.xz"; \
    curl --fail --location --retry 3 "https://github.com/mstorsjo/llvm-mingw/releases/download/20261202/$file" -o /tmp/llvm.tar.xz; \
    printf '%s  /tmp/llvm.tar.xz\n' "$sha" | sha256sum --check; \
    mkdir /llvm; tar -xf /tmp/llvm.tar.xz --strip-components=1 -C /llvm

FROM rust:bookworm@sha256:e8e9a26557403bec5a37ba8b0c3f57ec0992f984ade7dee820071ab418a86b85 AS toolchain
COPY --from=llvm /llvm /opt/llvm-mingw
ENV PATH="/opt/llvm-mingw/bin:${PATH}"
RUN rustup target add aarch64-pc-windows-gnullvm x86_64-pc-windows-gnullvm i686-pc-windows-gnullvm aarch64-unknown-linux-musl
ENV CARGO_TARGET_AARCH64_PC_WINDOWS_GNULLVM_LINKER=aarch64-w64-mingw32-clang \
    CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER=x86_64-w64-mingw32-clang \
    CARGO_TARGET_I686_PC_WINDOWS_GNULLVM_LINKER=i686-w64-mingw32-clang
WORKDIR /app

FROM toolchain AS build
COPY Cargo.toml Cargo.lock build.rs build.sh ./
RUN cargo fetch --locked
COPY assets/ assets/
COPY src/ src/
RUN sh build.sh

FROM scratch AS release
COPY --from=build /release/ /
