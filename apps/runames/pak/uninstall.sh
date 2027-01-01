#!/bin/sh
# The shop runs this before it removes the app: takes back only the lines it added to Roms/*/map.txt.
# Each is recorded in the manifest as "folder<TAB>file<TAB>title", so the names you gave yourself stay.
SD="${SDCARD_PATH:-/mnt/SDCARD}"
MANIFEST="$SD/.userdata/shared/xtras/ru-names.manifest"
[ -f "$MANIFEST" ] || exit 0
cut -f1 "$MANIFEST" | sort -u | while IFS= read -r dir; do
	m="$dir/map.txt"
	[ -f "$m" ] || continue
	awk -v d="$dir" 'index($0, d "\t") == 1 { print substr($0, length(d) + 2) }' "$MANIFEST" > "$m.ru-del"
	grep -vxF -f "$m.ru-del" "$m" > "$m.ru-new"
	rm -f "$m.ru-del"
	if [ -s "$m.ru-new" ]; then mv -f "$m.ru-new" "$m"; else rm -f "$m.ru-new" "$m"; fi
done
rm -f "$MANIFEST" "$SD"/.userdata/*/emulist_cache.txt "$SD"/.userdata/*/romindex_cache.txt
exit 0
