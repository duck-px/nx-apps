#!/bin/sh
# Duck Shop add-on: NextOS Universal Ports, a third-party PortMaster catalog.
# Drops the catalog's source file into PortMaster's config/, where
# harbourmaster loads every *.source.json; PortMaster then lists the ports
# and refreshes the catalog itself (hourly, when opened), so new ports need
# no update here. A version bump here only re-copies the source file (e.g.
# a moved catalog URL); the copy also resets harbourmaster's cache in it,
# which makes the next PortMaster open re-fetch the catalog.
# The shop runs it (see README, "Дополнения"). No network.
set -u

# The two languages of NX Redux RU: t "English" "Русский"
t() { if [ -f "$SDCARD_PATH/.userdata/shared/lang-en" ]; then printf '%s' "$1"; else printf '%s' "$2"; fi; }

PM_DIR="$SDCARD_PATH/Emus/shared/PortMaster"
SRC="040_nextos.source.json"

fail() { echo "ERROR: $1"; exit 1; }

[ -f "$CATALOG_DIR/$SRC" ] || fail "catalog payload missing ($SRC)"
[ -f "$PM_DIR/pugwash" ] || fail "$(t "Install PortMaster first: it is in the shop." "Сначала установи PortMaster: он есть в Лавке.")"

echo "@50 $(t "Adding the NextOS catalog to PortMaster…" "Добавляю каталог NextOS…")"
mkdir -p "$PM_DIR/config" || fail "cannot create PortMaster's config folder"
cp -f "$CATALOG_DIR/$SRC" "$PM_DIR/config/$SRC" || fail "could not add the catalog"

echo "@100 $(t "Done" "Готово")"
echo "DONE: $(t "Open PortMaster to browse the NextOS ports." "Открой PortMaster: порты NextOS уже в списке.")"
exit 0
