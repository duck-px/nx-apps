#!/bin/sh
# Duck Shop: builds the apps whose sources are here (apps/<id>/src) for the device and puts each
# program into apps/<id>/pak/<id>.elf, where build_catalog.py ("from: repo") takes it.
#
#   scripts/build_native.sh [work dir]
#
# The screen code shared with the firmware comes from the firmware's sources at the versions in
# scripts/native/sdk.env. Nothing in the firmware's repository is changed. Needs git, curl, docker,
# and rustup for Audiobooks.
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
WORK=${1:-$(mktemp -d)}
PLATFORM=${PLATFORM:-tg5040}
. "$ROOT/scripts/native/sdk.env"

# Audiobooks has a core in Rust and builds itself: sources in src/audiobooks, the whole pak/ comes out
if [ -f "$ROOT/apps/audiobooks/app.txt" ]; then
	echo "== audiobooks"
	bash "$ROOT/src/audiobooks/build.sh" "$ROOT/apps/audiobooks/pak"
fi

mkdir -p "$WORK"
WORK=$(cd "$WORK" && pwd)
SDK="$WORK/sdk"
rm -rf "${SDK:?}"
git init -q "$SDK"
git -C "$SDK" fetch -q --depth 1 "$UPSTREAM_REPO" "$UPSTREAM_COMMIT"
git -C "$SDK" -c advice.detachedHead=false checkout -q FETCH_HEAD
curl -fsSL --retry 3 -o "$WORK/nx-redux-ru.patch" "https://raw.githubusercontent.com/${RU_REPO#https://github.com/}/$RU_COMMIT/nx-redux-ru.patch"
echo "$RU_PATCH_SHA256  $WORK/nx-redux-ru.patch" | sha256sum -c -
git -C "$SDK" apply --binary --whitespace=nowarn "$WORK/nx-redux-ru.patch"

IDS=""
for src in "$ROOT"/apps/*/src; do
	[ -d "$src" ] || continue
	id=$(basename "$(dirname "$src")")
	dir="$SDK/workspace/all/shop-$id"
	mkdir -p "$dir"
	cp -R "$src/." "$dir/"
	cp "$ROOT/scripts/native/app.mk" "$dir/Makefile"
	IDS="$IDS $id"
done
[ -n "$IDS" ] || { echo "no apps with sources"; exit 0; }

# the toolchain's settings (CROSS_COMPILE, PREFIX) come from its .bashrc, as in the firmware's build
# shellcheck disable=SC2016
docker run --rm -v "$SDK/workspace:/root/workspace" -e "PLATFORM=$PLATFORM" -e "IDS=$IDS" "$TOOLCHAIN" /bin/bash -c '
	. ~/.bashrc
	set -e
	export PLATFORM
	make -C "/root/workspace/$PLATFORM/libmsettings"
	for id in $IDS; do
		echo "== $id"
		make -C "/root/workspace/all/shop-$id" TARGET="$id"
	done'

for id in $IDS; do
	out="$ROOT/apps/$id/pak/$id.elf"
	cp "$SDK/workspace/all/shop-$id/build/$PLATFORM/$id.elf" "$out"
	chmod 755 "$out"
	# a program for the wrong processor must not reach the shop
	[ "$(od -An -tu2 -j18 -N2 "$out" | tr -d ' ')" = 183 ] || { echo "error: $id.elf is not an aarch64 program" >&2; exit 1; }
	sha256sum "$out"
done
