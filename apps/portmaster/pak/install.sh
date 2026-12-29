#!/bin/sh
# Duck Shop add-on: PortMaster (ports GUI + runtime).
# Contract: idempotent; installs the LATEST upstream release (resolved from
# the GitHub API at install time, sha256-digest-verified - fail closed);
# progress on stdout ("@NN status text" hints - see gen1recomp/install.sh's
# header for the full contract text); exit code is the verdict; every
# network command must carry a timeout (the caller streams our stdout via a
# blocking popen()/fgets() read loop with no watchdog of its own).
#
# What lands where:
#   - PortMaster.zip (pugwash GUI)  -> Emus/shared/PortMaster/ (upstream's
#     own PortMaster/ zip root, extracted into Emus/shared/)
#   - runtime deps (bin/lib/pylibs zips, 93 MB): downloaded at a pinned
#     commit of NX Redux and checked against the sha256 below, or taken from
#     Emus/shared/PortMaster/files/ when an older firmware left them there.
#     Extracted into the runtime tree and deleted: nothing reads them later.
#   - files/ of this add-on (certificates, patch helper, pad maps)
#     -> Emus/shared/PortMaster/files/
#   - Emus/PORTS.pak (the Ports console runner, its Launch Options and
#     port_fixes/) <- pak/
#   - Tools/PortMaster.pak (the GUI tool pak: just launch.sh) <- pak/ - the
#     FLAT location, where the firmware's Xtras put it before, so pins and
#     the place in Apps stay.
# NX_SETUP (from the shop): "adopt" and "update" refresh only the copies of
# pak/ and files/ while the runtime is in place - PortMaster updates itself;
# "new" installs or repairs everything.
# The NxRedux patches (control.txt, device_info.txt, platform.py,
# hardware.py, mod_TrimUI.txt) are NOT applied here: the pak's launch.sh
# re-applies all of them before/after every pugwash run, so first launch
# patches a fresh install by itself.
#
# Reinstall/update over an existing install is safe: config/config.json,
# the layout marker, installed ports and their saves all live outside the
# paths this overwrites (-aoa extraction only refreshes runtime files).
set -u

# The two languages of NX Redux RU: t "English" "Русский"
t() { if [ -f "$SDCARD_PATH/.userdata/shared/lang-en" ]; then printf '%s' "$1"; else printf '%s' "$2"; fi; }

# Latest-install model (2026-08-10 spec): the release to install is resolved
# from the GitHub latest-release API at install time - no pinned tag/URL/sha
# constants. Integrity comes from the per-asset sha256 digest the same API
# response carries, which verified TLS (below) makes trustworthy - trust
# rests on GitHub's TLS and the upstream project's account.
PM_REPO="PortsMaster/PortMaster-GUI"
PM_ASSET="PortMaster.zip"

# The SYSTEM-shipped 7zzs (skeleton/SYSTEM/shared/bin - the same binary
# settings_updater.c extracts system updates with). PortMaster's own
# vendored copy can't be used: it is part of what this script installs.
: "${NX_EXTRAS_UNZIP:=$SDCARD_PATH/.system/shared/bin/7zzs.aarch64}"

# TLS: verify against the CA bundle NX Redux ships in SYSTEM (resolved by the
# shared helper, same as gen1recomp/install.sh); only a card without any
# bundle falls back to the system updater's --no-check-certificate
# convention (common/wget_fetch.c). Verified TLS is what makes the sha256
# digest mean something: it arrives in the same API response as the URL.
# --check-certificate=on is required: the vendored wget is built with
# certificate checks OFF by default, and --ca-certificate alone doesn't turn
# them on. Unquoted where used so it splits into its flags (the bundle paths
# have no spaces).
_nx_ca_helper="$SDCARD_PATH/.system/shared/bin/nx_ca_bundle.sh"
[ -f "$_nx_ca_helper" ] && . "$_nx_ca_helper"
if [ -n "${NX_CA_BUNDLE:-}" ]; then
    NX_WGET_TLS="--check-certificate=on --ca-certificate=$NX_CA_BUNDLE"
else
    NX_WGET_TLS="--no-check-certificate"
fi

# The runtime deps: name, bytes, sha256.
DEPS_URL="https://raw.githubusercontent.com/nx-redux/nx-handheld/4a5bf02911e9fa30c96546e6e22fa8d4c6e4eb4f/skeleton/BASE/Emus/shared/PortMaster/files"
dep_sha() {
    case "$1" in
        bin) echo 4dcd6c0c46a8079a973614eeab00f67da888e7f0aad47e248f6cf33bd3e5e2d0 ;;
        lib) echo b8f5e69eaea6d057c9283352ba7d7ab72fc7af50b953f17d926a8fbc2cbae5dc ;;
        pylibs) echo 87e7eacbd6922cdde2080b4ddb1d42dbfb0bd65ad8a76d96345f2fde08759b11 ;;
    esac
}
# Free space for the unpacked runtime next to the downloads, in MB.
NEED_MB=600

TMPDIR_NX="$SDCARD_PATH/.extras_tmp"
SHARED_EMUS="$SDCARD_PATH/Emus/shared"
PM_DIR="$SHARED_EMUS/PortMaster"
PM_FILES="$PM_DIR/files"
PORTS_PAK="$SDCARD_PATH/Emus/PORTS.pak"
TOOLS_PAK="$SDCARD_PATH/Tools/PortMaster.pak"
# Earlier revisions of this entry installed to the platform subfolder;
# absorbed into the flat location on install (see the migration block below).
OLD_TOOLS_PAK="$SDCARD_PATH/Tools/$PLATFORM/PortMaster.pak"
# Installed-version record (read by the shop's update check). The caller
# passes XTRAS_STATE_DIR; the fallback mirrors its device value for a bare
# environment.
: "${XTRAS_STATE_DIR:=$SDCARD_PATH/.userdata/shared/xtras}"
USERDATA_DIR="$SDCARD_PATH/.userdata/$PLATFORM"

# Set true once extraction starts writing into $PM_DIR. Before that point a
# failure leaves any prior successful install fully untouched. From then on
# a failure may leave the runtime half-written - a truncated pugwash must
# not stay launchable - so fail() strips the runtime back to the BASE-
# shipped files/ and pulls both launchers (ports/saves in Roms are never
# touched). Unlike uninstall.sh it keeps config/ (the player's settings and
# added sources), libs/ (runtimes PortMaster downloaded) and themes/: a
# failed update must not cost those, and re-running install overwrites
# every file it extracts, so it recovers cleanly over them.
TARGET_DIRTY=0

cleanup_runtime() {
    for entry in "$PM_DIR"/* "$PM_DIR"/.[!.]*; do
        [ -e "$entry" ] || continue
        case "$(basename "$entry")" in
            files|config|libs|themes) ;;
            *) rm -rf "$entry" ;;
        esac
    done
    rm -rf "$PORTS_PAK" "$TOOLS_PAK" "$OLD_TOOLS_PAK"
}

fail() {
    echo "ERROR: $1"
    if [ "$TARGET_DIRTY" = "1" ]; then
        cleanup_runtime
        echo "install broken, runtime removed - re-run install"
    fi
    rm -rf "$TMPDIR_NX"
    exit 1
}

extract() { # zip dest
    case "$NX_EXTRAS_UNZIP" in
        *7zzs*) "$NX_EXTRAS_UNZIP" x -y -o"$2" "$1" >/dev/null || return 1 ;;
        *)      "$NX_EXTRAS_UNZIP" -q -o "$1" -d "$2" || return 1 ;;
    esac
}

# Download with progress: "@NN" lines go from $5 to $6 while the file grows to $7 bytes.
fetch() { # url dest sha256(""=skip) label from to bytes
    _f_text="$(t "Downloading: $4…" "Скачиваю: $4…")"
    echo "@$5 $_f_text"
    # --timeout=30 bounds dns/connect/read all at once (GNU wget); --tries=2
    # caps retries, so a stalled connection gives up in ~60s instead of
    # hanging the shop, which waits for this script. $NX_WGET_TLS: see its
    # definition. The digest check fails closed on a corrupted download. An
    # empty sha (an asset the API ships no digest for) skips it - TLS only.
    # shellcheck disable=SC2086  # $NX_WGET_TLS splits into its flags
    wget $NX_WGET_TLS -q --timeout=30 --tries=2 -O "$2" "$1" &
    _f_pid=$!
    _f_last=$5
    while kill -0 "$_f_pid" 2>/dev/null; do
        sleep 1
        _f_have="$(wc -c <"$2" 2>/dev/null || echo 0)"
        _f_now=$(($5 + (_f_have / 1024) * ($6 - $5) / ($7 / 1024)))
        [ "$_f_now" -gt "$6" ] && _f_now=$6
        [ "$_f_now" -gt "$_f_last" ] && _f_last=$_f_now && echo "@$_f_now $_f_text"
    done
    wait "$_f_pid" || fail "$(t "Download failed: $4. Check Wi-Fi." "Не скачалось: $4. Проверь Wi-Fi и попробуй ещё раз.")"
    if [ -n "$3" ]; then
        got="$(sha256sum "$2" | cut -d' ' -f1)"
        [ "$got" = "$3" ] || fail "$(t "The download is damaged: $4." "Файл скачался с ошибкой: $4. Попробуй ещё раз.")"
    fi
}

# One runtime dep into $TMPDIR_NX: the copy an older firmware left, or a download.
get_dep() { # name label from to bytes
    _d_old="$PM_FILES/$1.zip"
    if [ -f "$_d_old" ] && [ "$(sha256sum "$_d_old" | cut -d' ' -f1)" = "$(dep_sha "$1")" ]; then
        echo "@$4 $(t "Already on the card: $2" "Уже на карте: $2")"
        mv -f "$_d_old" "$TMPDIR_NX/$1.zip" && return 0
    fi
    fetch "$DEPS_URL/$1.zip" "$TMPDIR_NX/$1.zip" "$(dep_sha "$1")" "$2" "$3" "$4" "$5"
}

# resolve_latest <owner/repo> <asset-glob>: queries the GitHub latest-release
# API and sets RL_TAG, RL_URL (the asset matching the glob) and RL_SHA (that
# asset's sha256 digest, "" when the API ships none). The JSON is scanned as
# a token stream - within each asset object the API emits "name" before
# "digest" before "browser_download_url", so tracking the last-seen name/
# digest pairs each URL with its own asset (same scraping approach
# settings_updater.c uses). Fails closed when unreachable or unparseable.
resolve_latest() {
    _rl_json="$TMPDIR_NX/release.json"
    # shellcheck disable=SC2086  # $NX_WGET_TLS splits into its flags
    wget $NX_WGET_TLS -q --timeout=30 --tries=2 -O "$_rl_json" \
        "https://api.github.com/repos/$1/releases/latest" \
        || fail "$(t "Could not check the latest version (check WiFi)" "Не удалось узнать свежую версию. Проверь Wi-Fi.")"
    RL_TAG="$(sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p' "$_rl_json" | head -1)"
    [ -n "$RL_TAG" ] || fail "$(t "Could not read the latest version info" "GitHub ответил непонятно. Попробуй позже.")"
    RL_URL=""
    RL_SHA=""
    _rl_name=""
    _rl_digest=""
    while IFS= read -r _rl_tok; do
        case "$_rl_tok" in
            '"name":'*)   _rl_name="$(printf '%s' "$_rl_tok" | cut -d'"' -f4)"; _rl_digest="" ;;
            '"digest":'*) _rl_digest="$(printf '%s' "$_rl_tok" | cut -d'"' -f4 | sed 's/^sha256://')" ;;
            '"browser_download_url":'*)
                # shellcheck disable=SC2254  # $2 is deliberately an unquoted glob
                case "$_rl_name" in
                    $2) RL_URL="$(printf '%s' "$_rl_tok" | cut -d'"' -f4)"; RL_SHA="$_rl_digest"; break ;;
                esac ;;
        esac
    done <<EOF
$(grep -o '"name": *"[^"]*"\|"digest": *"[^"]*"\|"browser_download_url": *"[^"]*"' "$_rl_json")
EOF
    [ -n "$RL_URL" ] || fail "$(t "Latest release has no matching download" "В свежем выпуске нет нужного файла. Попробуй позже.")"
}

install_files() {
    mkdir -p "$PM_FILES" "$PM_DIR/ssl/certs" || fail "cannot create install dirs"
    cp -f "$CATALOG_DIR/files/"* "$PM_FILES/" || fail "could not install the support files"
    cp -f "$PM_FILES/ca-certificates.crt" "$PM_DIR/ssl/certs/ca-certificates.crt" || fail "could not install SSL certificates"
    cp -f "$PM_FILES/disable_python_function.py" "$PM_DIR/disable_python_function.py" || fail "could not install patch helper"
}

install_launchers() {
    echo "@95 $(t "Installing launchers…" "Добавляю в меню…")"

    # The Ports console runner: Emus/PORTS.pak/launch.sh is a copy of
    # ports_launch.sh (what the old elf's create_ports_pak() did).
    mkdir -p "$PORTS_PAK" || fail "cannot create PORTS.pak"
    cp -f "$CATALOG_DIR/pak/ports_launch.sh" "$PORTS_PAK/launch.sh" || fail "could not create the Ports console launcher"
    chmod +x "$PORTS_PAK/launch.sh" 2>/dev/null || true
    rm -rf "$PORTS_PAK/port_fixes"
    cp -R "$CATALOG_DIR/pak/port_fixes" "$PORTS_PAK/port_fixes" || fail "could not install the port fixes"
    # Launch Options (per-game cores / CPU / GPU): the editor, whose presence is
    # nextui's "Launch Options" context-menu marker, and its schema.
    cp -f "$CATALOG_DIR/pak/launch_options.sh" "$CATALOG_DIR/pak/launch_options.json" "$PORTS_PAK/" \
        || fail "could not install the Ports Launch Options"
    chmod +x "$PORTS_PAK/launch_options.sh" 2>/dev/null || true

    # The GUI tool pak, at the flat Tools location (see header). launch.sh IS
    # the launcher (no elf since 2026-09-16). Earlier generations also left a
    # portmaster.elf and an unused copy of ports_launch.sh here (the elf built
    # PORTS.pak from it); both must go so nothing stale sits next to the script.
    mkdir -p "$TOOLS_PAK" || fail "cannot create the PortMaster tool pak"
    cp -f "$CATALOG_DIR/pak/launch.sh" "$TOOLS_PAK/" \
        || fail "could not install the PortMaster tool pak"
    chmod +x "$TOOLS_PAK/launch.sh" 2>/dev/null || true
    rm -f "$TOOLS_PAK/portmaster.elf" "$TOOLS_PAK/ports_launch.sh"

    # Migration: drop any platform-subfolder copy an earlier revision installed,
    # then rmdir (not rm -rf) the platform dir so unrelated user paks survive.
    rm -rf "$OLD_TOOLS_PAK"
    rmdir "$SDCARD_PATH/Tools/$PLATFORM" 2>/dev/null || true

    # Where installed ports land. The console only appears in
    # the menu once at least one port is installed.
    mkdir -p "$SDCARD_PATH/Roms/Ports (PORTS)"

    # The Ports console and the new Tools pak must show up without a reboot.
    rm -f "$USERDATA_DIR/emulist_cache.txt" "$USERDATA_DIR/romindex_cache.txt"
}

# Preflights, all before touching the network.
if ! command -v "$NX_EXTRAS_UNZIP" >/dev/null 2>&1; then
    fail "$(t "System unzip tool missing - update or reinstall NX Redux, then retry" "Нет системного распаковщика. Обнови прошивку и попробуй ещё раз.")"
fi
for f in files/ca-certificates.crt files/disable_python_function.py pak/launch.sh pak/ports_launch.sh pak/launch_options.sh \
    pak/launch_options.json; do
    [ -f "$CATALOG_DIR/$f" ] || fail "add-on payload missing ($f)"
done

case "${NX_SETUP:-new}" in
adopt | update)
    if [ -f "$PM_DIR/pugwash" ] && [ -f "$PM_DIR/bin/python3" ] && [ -d "$PM_DIR/lib" ]; then
        install_files
        install_launchers
        rm -f "$PM_FILES/bin.zip" "$PM_FILES/lib.zip" "$PM_FILES/pylibs.zip"
        echo "DONE: $(t "Games and settings are in place." "Игры и настройки на месте.")"
        exit 0
    fi
    ;;
esac

free_kb="$(df -Pk "$SDCARD_PATH" 2>/dev/null | awk 'NR == 2 { print $4 }')"
if [ -n "$free_kb" ] && [ "$free_kb" -lt $((NEED_MB * 1024)) ]; then
    fail "$(t "Not enough space on the card: $NEED_MB MB are needed." "Мало места на карте: нужно $NEED_MB МБ.")"
fi

rm -rf "$TMPDIR_NX"
mkdir -p "$TMPDIR_NX" || fail "cannot create install dirs"
echo "@1 $(t "Checking latest version…" "Узнаю свежую версию…")"

resolve_latest "$PM_REPO" "$PM_ASSET"
echo "Latest release: $RL_TAG"

# Everything is downloaded before the first file is touched: a broken
# connection leaves an earlier install as it was.
fetch "$RL_URL" "$TMPDIR_NX/PortMaster.zip" "$RL_SHA" "PortMaster" 2 12 25000000
get_dep bin "$(t "programs" "программы")" 12 22 22760351
get_dep lib "$(t "libraries" "библиотеки")" 22 50 59366363
get_dep pylibs "$(t "Python libraries" "библиотеки Python")" 50 56 11262076

echo "@58 $(t "Extracting PortMaster…" "Распаковываю PortMaster…")"
mkdir -p "$SHARED_EMUS"
TARGET_DIRTY=1
# The zip root is PortMaster/ (verified against upstream releases; the old
# elf extracted it into Emus/shared/ the same way).
extract "$TMPDIR_NX/PortMaster.zip" "$SHARED_EMUS" || fail "could not extract PortMaster.zip"
rm -f "$TMPDIR_NX/PortMaster.zip"
[ -f "$PM_DIR/pugwash" ] || fail "unexpected PortMaster.zip layout (no pugwash)"

echo "@64 $(t "Extracting binaries…" "Распаковываю программы…")"
echo "Extracting binaries..."
mkdir -p "$PM_DIR/bin"
extract "$TMPDIR_NX/bin.zip" "$PM_DIR/bin" || fail "could not extract bundled binaries"
rm -f "$TMPDIR_NX/bin.zip"

echo "@70 $(t "Extracting libraries…" "Распаковываю библиотеки…")"
echo "Extracting libraries..."
mkdir -p "$PM_DIR/lib"
extract "$TMPDIR_NX/lib.zip" "$PM_DIR/lib" || fail "could not extract bundled libraries"
rm -f "$TMPDIR_NX/lib.zip"

# Runtimes (Weston, Java, Godot, Mono...) go to libs/: PortMaster downloads
# each one when a port that needs it is installed, and a port's launcher
# fetches it at launch if it is missing. None is bundled.
mkdir -p "$PM_DIR/libs"

echo "@82 $(t "Extracting Python libraries…" "Распаковываю библиотеки Python…")"
echo "Extracting Python libraries..."
# pylibs.zip carries exlibs/ and pylibs/ at its root
extract "$TMPDIR_NX/pylibs.zip" "$PM_DIR" || fail "could not extract Python libraries"

install_files

echo "@90 $(t "Configuring PortMaster…" "Настраиваю PortMaster…")"
echo "Configuring PortMaster..."

# The bundle's lib/libEGL.so.1 is gl4es's EGL shim: it only works next to a
# gl4es libGL, and lib/ is on every port's LD_LIBRARY_PATH, so Xwayland in
# PortMaster's Weston runtime loaded it and aborted (undefined symbol hardext).
# gl4es finds the system EGL itself, so drop the shim.
rm -f "$PM_DIR/lib/libEGL.so.1"

# Quarantine compat libs (newer glib, fontconfig, freetype, brotli) into
# lib/compat/. These override system libs and break pugwash's SDL2 stack, so
# they must only be in the LD_LIBRARY_PATH for port launches (set in
# ports_launch.sh), not pugwash.
mkdir -p "$PM_DIR/lib/compat"
(cd "$PM_DIR/lib" && \
    for f in libglib-2.0.so* libfontconfig.so* libfreetype.so* libbrotlidec.so* libbrotlicommon.so*; do
        [ -f "$f" ] && mv -f "$f" compat/
    done) 2>/dev/null || true

# Create unversioned .so copies for libs that only have versioned names
# (FAT32/exFAT don't support symlinks, and some ports link against
# unversioned .so names).
# In lib/: skip GL/EGL/DRM libs - unversioned copies override system GPU
# drivers and crash gl4es.
# In lib/compat/: create all unversioned copies (ports need them and compat
# isn't in pugwash's path).
(cd "$PM_DIR/lib" && for f in *.so.*; do
    case "$f" in libEGL*|libGL*|libdrm*|libOpenGL*) continue ;; esac # libGL* covers GLU/GLX/GLd too
    base="$(echo "$f" | sed 's/\.so\..*/.so/')"
    [ ! -e "$base" ] && cp -f "$f" "$base"
done) 2>/dev/null || true
(cd "$PM_DIR/lib/compat" && for f in *.so.*; do
    base="$(echo "$f" | sed 's/\.so\..*/.so/')"
    [ ! -e "$base" ] && cp -f "$f" "$base"
done) 2>/dev/null || true

# 7zzs doesn't reliably carry zip exec bits (same blanket chmod the old
# elf's PATCHING step ran over the whole runtime tree)
chmod -R +x "$PM_DIR" 2>/dev/null || true

# Busybox applet wrappers: ports expect standalone coreutils on PATH, the
# bundle ships one busybox. A wrapper is (re)written when the name is free
# or already holds an earlier generation of itself; real binaries are never
# clobbered. sh is skipped - the wrapper would exec through busybox sh and
# ports need the system shell.
BB="$PM_DIR/bin/busybox"
if [ -f "$BB" ]; then
    (cd "$PM_DIR/bin" && created='' && \
    for cmd in $("$BB" --list); do
        case "$cmd" in sh) continue ;; esac
        if [ ! -e "$cmd" ] || grep -q 'exec .*/busybox .*\$@' "$cmd" 2>/dev/null; then
            printf '#!/bin/sh\nexec %s %s "$@"\n' "$BB" "$cmd" > "$cmd"
            created="$created $cmd"
        fi
    done
    # shellcheck disable=SC2086  # word-splitting the collected names is the point
    [ -n "$created" ] && chmod +x $created
    touch busybox_wrappers.done) 2>/dev/null || true
fi

# Default pugwash config: skip the disclaimer/theme first-run prompts. Only
# on a fresh install - reinstall/update keeps the user's live config.
if [ ! -f "$PM_DIR/config/config.json" ]; then
    mkdir -p "$PM_DIR/config"
    cat > "$PM_DIR/config/config.json" <<'EOF'
{
    "disclaimer": true,
    "show_experimental": false,
    "theme": "default_theme",
    "theme-scheme": "Darkest Mode"
}
EOF
fi

install_launchers

rm -rf "$TMPDIR_NX"
echo "@100 $(t "Done" "Готово")"
echo "DONE: $(t "Open PortMaster in Apps to choose games." "Открой PortMaster в «Приложениях» и выбирай игры.")"
exit 0
