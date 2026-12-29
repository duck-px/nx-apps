#!/usr/bin/env bash
# Host test: the Nintendo/Xbox controller layout of the PortMaster runner.
set -euo pipefail
cd "$(dirname "$0")/../.."
ROOT="$PWD"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
FAIL=0
fail() { echo "FAIL: $*" >&2; FAIL=1; }

# --- portmaster ports_launch.sh controller layout -------------------------
# set_controller_layout() copies the right gamecontrollerdb variant from the
# runtime's files/ dir over gamecontrollerdb.txt AND exports the TrimUI pad
# override (highest SDL priority) so a port shipping its own database still
# follows the chosen face layout.
PM="$ROOT/apps/portmaster/pak/pak/ports_launch.sh"
sh -n "$PM" || fail "ports_launch.sh fails sh -n"
PM_FN=$(sed -n '/^set_controller_layout() {/,/^}/p' "$PM")
[ -n "$PM_FN" ] || fail "pm: could not extract set_controller_layout"

# run set_controller_layout <layout> in a fresh sh with EMU_DIR=$PMDIR,
# printing the resulting SDL_GAMECONTROLLERCONFIG on stdout.
pm_run() { # $1 = layout
    EMU_DIR="$PMDIR" PM_FN="$PM_FN" LAYOUT="$1" sh -c '
        eval "$PM_FN"
        set_controller_layout "$LAYOUT"
        printf "%s" "$SDL_GAMECONTROLLERCONFIG"'
}

# variants shipped in files/ (the real on-device layout): two distinct files
PMDIR="$TMP/pm"; rm -rf "$PMDIR"; mkdir -p "$PMDIR/files"
printf 'XBOX-DB\n'     > "$PMDIR/files/gamecontrollerdb_xbox.txt"
printf 'NINTENDO-DB\n' > "$PMDIR/files/gamecontrollerdb_nintendo.txt"

CFG=$(pm_run xbox)
[ "$(cat "$PMDIR/gamecontrollerdb.txt" 2>/dev/null)" = "XBOX-DB" ] \
    || fail "pm: xbox layout should copy files/gamecontrollerdb_xbox.txt over gamecontrollerdb.txt"
case "$CFG" in *a:b0,b:b1*x:b2,y:b3*) : ;; *) fail "pm: xbox override must contain a:b0,b:b1 and x:b2,y:b3 ('$CFG')" ;; esac

CFG=$(pm_run nintendo)
[ "$(cat "$PMDIR/gamecontrollerdb.txt" 2>/dev/null)" = "NINTENDO-DB" ] \
    || fail "pm: nintendo layout should restore files/gamecontrollerdb_nintendo.txt"
case "$CFG" in *a:b1,b:b0*) : ;; *) fail "pm: nintendo override must contain a:b1,b:b0 ('$CFG')" ;; esac

# legacy runtime layout: variants at the runtime root, no files/ subdir
PMDIR="$TMP/pm_legacy"; rm -rf "$PMDIR"; mkdir -p "$PMDIR"
printf 'LEGACY-XBOX\n' > "$PMDIR/gamecontrollerdb_xbox.txt"
CFG=$(pm_run xbox)
[ "$(cat "$PMDIR/gamecontrollerdb.txt" 2>/dev/null)" = "LEGACY-XBOX" ] \
    || fail "pm: xbox layout should fall back to \$EMU_DIR/gamecontrollerdb_xbox.txt"
case "$CFG" in *a:b0,b:b1*) : ;; *) fail "pm: legacy xbox override must contain a:b0,b:b1 ('$CFG')" ;; esac

# neither variant present: prints the not-found line, still exits 0
PMDIR="$TMP/pm_none"; rm -rf "$PMDIR"; mkdir -p "$PMDIR"
OUT=$(EMU_DIR="$PMDIR" PM_FN="$PM_FN" sh -c 'eval "$PM_FN"; set_controller_layout xbox; echo "rc=$?"' 2>&1)
case "$OUT" in *"gamecontrollerdb_xbox.txt not found"*) : ;; *) fail "pm: missing db must print the not-found line ('$OUT')" ;; esac
case "$OUT" in *"rc=0"*) : ;; *) fail "pm: set_controller_layout must exit 0 when the db is missing ('$OUT')" ;; esac
[ ! -e "$PMDIR/gamecontrollerdb.txt" ] || fail "pm: gamecontrollerdb.txt must not be created when the source is missing"

[ "$FAIL" = 0 ] && echo "test-portmaster-button-layout: OK"
exit "$FAIL"
