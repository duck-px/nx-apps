#!/usr/bin/env bash
# Host test: the add-ons verify TLS on every download whenever a CA bundle is on the
# card (the firmware's wget has certificate checks off by default).
set -u
cd "$(dirname "$0")/../.."
ROOT="$PWD"
FAILS=0
say()  { printf '%s\n' "$*"; }
pass() { say "PASS: $*"; }
fail() { say "FAIL: $*"; FAILS=$((FAILS+1)); }
# the firmware's sources (nx-handheld with the NX Redux RU patch): FW=/path/to/them
FW="${FW:-$ROOT/../nx-handheld}"
[ -d "$FW/skeleton" ] || { echo "SKIP: set FW to the firmware's sources" >&2; exit 0; }

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
CA_HELPER="$FW/skeleton/SYSTEM/shared/bin/nx_ca_bundle.sh"

# A fake card with (or without) the system CA bundle and the shared helper.
mkcard() { # $1 = dir, $2 = with|without
  rm -rf "$1"; mkdir -p "$1/.system/shared/bin" "$1/.system/shared/ssl"
  cp "$CA_HELPER" "$1/.system/shared/bin/nx_ca_bundle.sh"
  [ "$2" = with ] && echo 'bundle' > "$1/.system/shared/ssl/ca-certificates.crt"
  return 0
}

# Runs an installer's TLS block (from the helper path to the closing fi) and
# prints the resulting NX_WGET_TLS.
tls_of() { # $1 = installer, $2 = card dir
  local block
  block="$(awk '/^_nx_ca_helper=/{p=1} p{print} p && /^fi$/{exit}' "$1")"
  [ -n "$block" ] || { echo "NO-BLOCK"; return; }
  env -i PATH="$PATH" SDCARD_PATH="$2" bash -c "set -u; $block; printf '%s' \"\$NX_WGET_TLS\""
}

  for entry in portmaster gen1recomp; do
    f="$ROOT/apps/$entry/pak/install.sh"
    mkcard "$TMP/sd" with
    [ "$(tls_of "$f" "$TMP/sd")" = "--check-certificate=on --ca-certificate=$TMP/sd/.system/shared/ssl/ca-certificates.crt" ] \
      && pass "$entry: bundle on the card -> verified TLS" || fail "$entry: with a bundle got '$(tls_of "$f" "$TMP/sd")'"
    mkcard "$TMP/sd" without
    [ "$(tls_of "$f" "$TMP/sd")" = "--no-check-certificate" ] \
      && pass "$entry: no bundle -> legacy fallback" || fail "$entry: without a bundle got '$(tls_of "$f" "$TMP/sd")'"
    # Every wget call goes through $NX_WGET_TLS; none hard-codes the skip flag.
    bad="$(grep -n '^[^#]*wget ' "$f" | grep -v 'wget \$NX_WGET_TLS ')"
    [ -z "$bad" ] && pass "$entry: every wget call carries \$NX_WGET_TLS" || fail "$entry: wget without \$NX_WGET_TLS: $bad"
  done
  # RHH requires PortMaster, so it verifies against PortMaster's bundle and fails closed without it.
  f="$ROOT/apps/rhh/pak/install.sh"
  [ "$(grep -c '^[^#]*wget --check-certificate=on --ca-certificate="\$CA" ' "$f")" = 2 ] && ! grep -q '^[^#]*--no-check-certificate' "$f" \
    && pass "rhh: both wget calls verify TLS" || fail "rhh: unverified wget call"

[ "$FAILS" = 0 ] && say "ALL PASS" || say "$FAILS FAILURE(S)"
exit "$FAILS"
