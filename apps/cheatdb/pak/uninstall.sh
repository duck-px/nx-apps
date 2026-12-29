#!/bin/sh
# The shop runs this before it removes the app: the downloaded cheats go too (by the list of
# downloaded files, so hand-made .cht files stay). No network.
SD="${SDCARD_PATH:-/mnt/SDCARD}"
STATE="$SD/.userdata/shared/xtras"
MANIFEST="$STATE/cheatdb.manifest"
if [ -f "$MANIFEST" ]; then
	while IFS= read -r p; do
		case "$p" in "$SD/Cheats/"*) rm -f "$p" ;; esac
	done < "$MANIFEST"
	for d in "$SD/Cheats"/*/; do
		rmdir "$d" 2> /dev/null
	done
fi
rm -f "$MANIFEST" "$STATE/cheatdb.db_lastmod" "$STATE/cheatdb.version"
exit 0
