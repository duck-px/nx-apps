#!/bin/sh
# Duck Shop: builds the apps for the device and puts their programs into apps/<id>/pak, where
# build_catalog.py ("from: repo") takes them.
#
#   scripts/build_native.sh [work dir]
#   ONLY="music clock" scripts/build_native.sh       some of the apps
#
# Three kinds of apps:
#   apps/<id>/src with C files        the sources are here; becomes pak/<id>.elf
#   "build: <dir>/<program>" in app.txt   a big app of NX Redux: its sources are the firmware's
#                                     workspace/all/<dir>; files in apps/<id>/src go over them
#   audiobooks                        has a build script of its own, src/audiobooks/build.sh
#   "kit: <crate>" in app.txt         a Rust app of rust/apps: scripts/build_rust.sh, called from here
# "rust: <dir>" in app.txt adds a Rust program from the firmware's workspace/all/<dir>.
#
# The firmware's sources come at the version in scripts/native/sdk.env. Nothing in the firmware's
# repository is changed, and a new firmware does not change the apps. Needs git, curl, docker, rustup.
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
WORK=${1:-$(mktemp -d)}
PLATFORM=${PLATFORM:-tg5040}
RUST_TARGET=aarch64-unknown-linux-musl
. "$ROOT/scripts/native/sdk.env"

field() { sed -n "s/^$2:[[:space:]]*//p" "$ROOT/apps/$1/app.txt" | tr -d '\r' | head -n 1; }

wanted() { [ -z "${ONLY:-}" ] || case " $ONLY " in *" $1 "*) ;; *) return 1 ;; esac; }

# a program for the wrong processor must not reach the shop
place() {
	cp "$1" "$2"
	chmod 755 "$2"
	[ "$(od -An -tu2 -j18 -N2 "$2" | tr -d ' ')" = 183 ] || { echo "error: $2 is not an aarch64 program" >&2; exit 1; }
	sha256sum "$2"
}

if [ -f "$ROOT/apps/audiobooks/app.txt" ] && wanted audiobooks; then
	echo "== audiobooks"
	bash "$ROOT/src/audiobooks/build.sh" "$ROOT/apps/audiobooks/pak"
fi

sh "$ROOT/scripts/build_rust.sh"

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

# what to build, one line per app: <id> <folder in workspace/all> <program>
LIST="$SDK/workspace/shop-apps.txt"
: > "$LIST"
for app in "$ROOT"/apps/*/app.txt; do
	id=$(basename "$(dirname "$app")")
	wanted "$id" || continue
	[ -z "$(field "$id" kit)" ] || continue # a leftover src/ from before is not built
	src="$ROOT/apps/$id/src"
	build=$(field "$id" build)
	if [ -n "$build" ]; then
		dir=${build%/*}
		prog=${build##*/}
		[ -f "$SDK/workspace/all/$dir/Makefile" ] || { echo "error: $id: the firmware has no $dir" >&2; exit 1; }
	elif [ -d "$src" ]; then
		dir="shop-$id"
		prog="$id.elf"
		mkdir -p "$SDK/workspace/all/$dir"
		cp "$ROOT/scripts/native/app.mk" "$SDK/workspace/all/$dir/Makefile"
		cp -R "$ROOT/scripts/native/caps" "$SDK/workspace/all/$dir/"
	else
		continue
	fi
	[ ! -d "$src" ] || cp -R "$src/." "$SDK/workspace/all/$dir/"
	echo "$id $dir $prog" >> "$LIST"
done

# the toolchain's settings (CROSS_COMPILE, PREFIX) come from its .bashrc, as in the firmware's build;
# the fixed seed and strip keep a program identical from build to build, so an unchanged app keeps
# its checksum and is not offered as an update every day
# shellcheck disable=SC2016
docker run --rm -v "$SDK/workspace:/root/workspace" -e "PLATFORM=$PLATFORM" "$TOOLCHAIN" /bin/bash -c '
	. ~/.bashrc
	set -e
	export PLATFORM
	cd /root/workspace/all
	make -C "../$PLATFORM/libmsettings"
	while read -r id dir prog; do
		echo "== $id"
		if [ "$dir" = "shop-$id" ]; then
			make -C "$dir" TARGET="$id"
		else
			# shop.mk: how to build it here, when the app'"'"'s own Makefile is not enough
			set -- all
			[ ! -f "$dir/shop.mk" ] || set -- -f shop.mk shop
			make -C "$dir" OPT="-O3 -Ofast -fomit-frame-pointer -frandom-seed=$id" "$@"
		fi
		"${CROSS_COMPILE}strip" "$dir/build/$PLATFORM/$prog"
	done < ../shop-apps.txt'

while read -r id dir prog; do
	mkdir -p "$ROOT/apps/$id/pak"
	place "$SDK/workspace/all/$dir/build/$PLATFORM/$prog" "$ROOT/apps/$id/pak/$prog"
done < "$LIST"

for app in "$ROOT"/apps/*/app.txt; do
	id=$(basename "$(dirname "$app")")
	wanted "$id" || continue
	crate=$(field "$id" rust)
	[ -n "$crate" ] || continue
	echo "== $id: $crate"
	rustup toolchain install "$RUST" --profile minimal --target "$RUST_TARGET" --no-self-update
	(
		cd "$SDK/workspace/all/$crate"
		cargo "+$RUST" test --release --locked
		export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
		RUSTFLAGS="--remap-path-prefix=$PWD=/$crate" cargo "+$RUST" build --release --locked --target "$RUST_TARGET"
	)
	place "$SDK/workspace/all/$crate/target/$RUST_TARGET/release/$crate" "$ROOT/apps/$id/pak/$crate"
done
