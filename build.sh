#!/bin/sh
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
SOURCE="$ROOT/.source"
if [ ! -d "$SOURCE" ]; then
  git clone --no-checkout https://github.com/FrizzleM/siboot.git "$SOURCE"
  git -C "$SOURCE" checkout --detach 117cb3b993d07b63b64fd9fd6652ee36f1d85219
fi
git -C "$SOURCE" submodule update --init --depth 1 SideInstaller
if git -C "$SOURCE" apply --check "$ROOT/patches/managed-installs.patch" 2>/dev/null; then
  git -C "$SOURCE" apply "$ROOT/patches/managed-installs.patch"
elif ! git -C "$SOURCE" apply --reverse --check "$ROOT/patches/managed-installs.patch" 2>/dev/null; then
  echo 'Source differs from the supported patch' >&2; exit 1
fi
cp "$ROOT/Engine/harbor.rs" "$SOURCE/minis/src/harbor.rs"
cp "$ROOT/Engine/login_test.rs" "$SOURCE/minis/src/login_test.rs"
cp "$ROOT/Engine/apple_transport.rs" "$SOURCE/SideInstaller/rust-core/vendor/isideload/src/harbor_transport.rs"
cp "$ROOT/Engine/network_test.rs" "$SOURCE/minis/src/network_test.rs"
mkdir -p "$ROOT/.build" "$ROOT/releases"
docker build -t meloharbor-engine-builder "$ROOT"
docker run --rm --cpus=4 --memory=6g -v "$SOURCE:/source:ro" -v "$ROOT/.build:/output" meloharbor-engine-builder
cp "$ROOT/.build/target/aarch64-unknown-linux-musl/release/siboot" "$ROOT/releases/siboot-aarch64"
shasum -a 256 "$ROOT/releases/siboot-aarch64"
