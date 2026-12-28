#!/usr/bin/env bash
# Build "Аудиокниги" for tg5040 into <out>, the app's pak folder:
#
#     src/audiobooks/build.sh apps/audiobooks/pak
#
# Needs rustup and docker. Both compilers are pinned, so the same sources give the same files and the
# shop does not offer an update when nothing has changed.
set -euo pipefail

RUST=1.100.1
TARGET=aarch64-unknown-linux-musl
# ghcr.io/loveretro/tg5040-toolchain:latest on 2026-12-28
IMAGE=ghcr.io/loveretro/tg5040-toolchain@sha256:f131c6af64029a8723d0ce8d3c2682642f5f091b04714f6beedda9bec18477ab

[ $# = 1 ] || { echo "usage: build.sh <out>" >&2; exit 2; }
mkdir -p "$1"
OUT=$(cd "$1" && pwd)
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)

# the core: finds the books, measures them, remembers the places
rustup toolchain install "$RUST" --profile minimal --target "$TARGET" --no-self-update
(
	cd "$HERE/core"
	cargo "+$RUST" test --release --locked
	export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
	RUSTFLAGS="--remap-path-prefix=$HERE=/abook" cargo "+$RUST" build --release --locked --target "$TARGET"
)

# the screen: in the firmware's own toolchain
docker run --rm -v "$HERE/..:/work" -w /work/audiobooks/ui "$IMAGE" /bin/bash -c '
	[ -n "${CROSS_COMPILE:-}" ] || . ~/.bashrc
	[ -n "${CROSS_COMPILE:-}" ] || . ~/setup-env.sh
	set -e
	make clean
	make
	chown -R '"$(id -u):$(id -g)"' build'

rm -rf "${OUT:?}"/*
cp "$HERE/core/target/$TARGET/release/abook" "$HERE/ui/build/abook_ui" "$HERE/launch.sh" "$OUT/"
cp -r "$HERE/res" "$OUT/res"
chmod 755 "$OUT/launch.sh" "$OUT/abook" "$OUT/abook_ui"
for f in abook abook_ui; do
	file "$OUT/$f" | grep -q "ARM aarch64" || { echo "$f is not for the device" >&2; exit 1; }
done
ls -la "$OUT"
