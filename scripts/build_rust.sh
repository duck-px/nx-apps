#!/bin/sh
# Duck Shop: builds the Rust apps (rust/) and puts <crate>.elf into apps/<id>/pak. Which crate an app is made of says
# "kit: <crate>" in its app.txt. Called by build_native.sh.
#
#   ONLY="files tv" scripts/build_rust.sh     some of the apps, by their id
#
# The screen, the sound and the buttons are the firmware's code: what of it is needed lies in rust/vendor.tar.gz, so a new
# firmware does not change the apps. rcheevos and the headers of libchdr are there too. Needs docker and rustup.
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
RUST_TARGET=aarch64-unknown-linux-gnu
. "$ROOT/scripts/native/sdk.env"

field() { sed -n "s/^$2:[[:space:]]*//p" "$ROOT/apps/$1/app.txt" | tr -d '\r' | head -n 1; }

IDS='' CRATES=''
for app in "$ROOT"/apps/*/app.txt; do
	id=$(basename "$(dirname "$app")")
	[ -z "${ONLY:-}" ] || case " $ONLY " in *" $id "*) ;; *) continue ;; esac
	crate=$(field "$id" kit)
	[ -n "$crate" ] || continue
	[ -f "$ROOT/rust/apps/$crate/Cargo.toml" ] || { echo "error: $id: no rust/apps/$crate" >&2; exit 1; }
	IDS="$IDS $id"
	CRATES="$CRATES $crate"
done
[ -n "$IDS" ] || exit 0

# What the versions in C left behind: deleting folders on github.com is slow, and an upload over them does not do it.
# These files must not get into the archives.
for old in cheatdb/pak/cheats.idx runames/pak/apply.awk runames/pak/apply.sh runames/pak/names.tsv; do
	rm -f "$ROOT/apps/$old"
done
rm -rf "$ROOT/apps/music/links/Онлайн-радио" "$ROOT/apps/video/links"

rustup toolchain install "$RUST" --profile minimal --target "$RUST_TARGET" --no-self-update
cd "$ROOT/rust"
# one archive instead of 190 files: github.com takes at most 100 in one upload
tar xzf vendor.tar.gz
if [ -z "${ONLY:-}" ]; then
	cargo "+$RUST" test --locked --workspace
fi
set --
for c in $CRATES; do set -- "$@" -p "$c"; done
# the paths of this machine stay out of the programs: the same sources give the same file everywhere
RUSTFLAGS="--remap-path-prefix=$PWD=/rust --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo" \
	cargo "+$RUST" build --release --locked --lib --target "$RUST_TARGET" "$@"

# the toolchain's settings (CROSS_COMPILE, PREFIX) come from its .bashrc, as in the firmware's build
docker run --rm -v "$ROOT/rust:/root/rust" "$TOOLCHAIN" /bin/bash -c "
	. ~/.bashrc
	make -C /root/rust/host APPS='${CRATES# }'"

for id in $IDS; do
	crate=$(field "$id" kit)
	mkdir -p "$ROOT/apps/$id/pak"
	cp "out/$crate.elf" "$ROOT/apps/$id/pak/$crate.elf"
	chmod 755 "$ROOT/apps/$id/pak/$crate.elf"
	# a program for the wrong processor must not reach the shop
	[ "$(od -An -tu2 -j18 -N2 "$ROOT/apps/$id/pak/$crate.elf" | tr -d ' ')" = 183 ] || { echo "error: $crate.elf is not an aarch64 program" >&2; exit 1; }
	sha256sum "$ROOT/apps/$id/pak/$crate.elf"
done
