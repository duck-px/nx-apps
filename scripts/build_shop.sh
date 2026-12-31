#!/bin/sh
# Duck Shop: builds the shop itself (its screen and its core) into shop/pak, so that it can be updated
# without a new firmware. Does nothing while shop/app.txt says "draft: yes".
#
#   scripts/build_shop.sh [work dir]
#
# The sources are the firmware's workspace/all/lavka at SHOP_RU_COMMIT; files in shop/src go over them.
# Run after build_native.sh. Needs git, curl, docker, rustup.
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
. "$ROOT/scripts/native/sdk.env"
field() { sed -n "s/^$1:[[:space:]]*//p" "$ROOT/shop/app.txt" | tr -d '\r' | head -n 1; }
[ -f "$ROOT/shop/app.txt" ] && [ -z "$(field draft)" ] || { echo "the shop itself: no update"; exit 0; }
[ -n "$SHOP_RU_COMMIT" ] || { echo "error: SHOP_RU_COMMIT in scripts/native/sdk.env is empty" >&2; exit 1; }
PLATFORM=$(field platform)
TARGET=aarch64-unknown-linux-musl
WORK=${1:-$(mktemp -d)}
mkdir -p "$WORK"
SDK="$(cd "$WORK" && pwd)/shop-sdk"
rm -rf "${SDK:?}"
git init -q "$SDK"
git -C "$SDK" fetch -q --depth 1 "$UPSTREAM_REPO" "$UPSTREAM_COMMIT"
git -C "$SDK" -c advice.detachedHead=false checkout -q FETCH_HEAD
curl -fsSL --retry 3 -o "$WORK/duckpx.patch" "https://raw.githubusercontent.com/${RU_REPO#https://github.com/}/$SHOP_RU_COMMIT/duckpx.patch"
echo "$SHOP_RU_PATCH_SHA256  $WORK/duckpx.patch" | sha256sum -c -
git -C "$SDK" apply --binary --whitespace=nowarn "$WORK/duckpx.patch"
SHOP="$SDK/workspace/all/lavka"
[ ! -d "$ROOT/shop/src" ] || cp -R "$ROOT/shop/src/." "$SHOP/"
# the WebP decoder, at the commit the firmware names; fetched here, so the toolchain needs no network
make -C "$SDK/workspace/all/minarch" libretro-common "PLATFORM=$PLATFORM" CROSS_COMPILE=none-
rustup toolchain install "$RUST" --profile minimal --target "$TARGET" --no-self-update
(
	cd "$SHOP"
	cargo "+$RUST" test --release --locked
	export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
	RUSTFLAGS="--remap-path-prefix=$PWD=/lavka" cargo "+$RUST" build --release --locked --target "$TARGET"
)
# shellcheck disable=SC2016
docker run --rm -v "$SDK/workspace:/root/workspace" -e "PLATFORM=$PLATFORM" "$TOOLCHAIN" /bin/bash -c '
	. ~/.bashrc
	set -e
	export PLATFORM
	cd /root/workspace/all
	make -C "../$PLATFORM/libmsettings"
	make -C lavka OPT="-O3 -Ofast -fomit-frame-pointer -frandom-seed=lavka"
	"${CROSS_COMPILE}strip" "lavka/build/$PLATFORM/lavka_ui.elf"'
rm -rf "$ROOT/shop/pak"
mkdir -p "$ROOT/shop/pak"
cp "$SHOP/target/$TARGET/release/lavka" "$SHOP/build/$PLATFORM/lavka_ui.elf" "$ROOT/shop/pak/"
printf '%s\n%s\n' "$(field version)" "$PLATFORM" > "$ROOT/shop/pak/version.txt"
for f in lavka lavka_ui.elf; do
	chmod 755 "$ROOT/shop/pak/$f"
	[ "$(od -An -tu2 -j18 -N2 "$ROOT/shop/pak/$f" | tr -d ' ')" = 183 ] || { echo "error: $f is not an aarch64 program" >&2; exit 1; }
	sha256sum "$ROOT/shop/pak/$f"
done
