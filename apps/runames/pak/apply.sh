#!/bin/sh
# NX Redux RU: add / remove Russian game titles in Roms/*/map.txt.
#   apply.sh apply   - add names for games that have none yet
#   apply.sh remove  - take back exactly the lines this tool added
# Every added line is recorded in the manifest, so removal never touches the
# names the user typed with Rename Rom. Busybox sh + awk. Prints a summary.
set -u
HERE="$(cd "$(dirname "$0")" && pwd)"
SD="${SDCARD_PATH:-/mnt/SDCARD}"
ROMS="$SD/Roms"
STATE="$SD/.userdata/shared/xtras"
MANIFEST="$STATE/ru-names.manifest"
mkdir -p "$STATE"
TAB="$(printf '\t')"

bust_caches() {
	for d in "$SD"/.userdata/*/; do
		rm -f "$d/emulist_cache.txt" "$d/romindex_cache.txt" 2>/dev/null
	done
}

if [ "${1:-apply}" = "remove" ]; then
	[ -f "$MANIFEST" ] || { echo "0"; exit 0; }
	removed=0
	for dir in $(cut -f1 "$MANIFEST" | sort -u | tr ' ' '\001'); do
		dir="$(echo "$dir" | tr '\001' ' ')"
		m="$dir/map.txt"
		[ -f "$m" ] || continue
		grep -F "$dir$TAB" "$MANIFEST" | while IFS= read -r l; do printf '%s\n' "${l#"$dir$TAB"}"; done > "$m.ru-del"
		cnt=$(wc -l < "$m.ru-del")
		grep -vxF -f "$m.ru-del" "$m" > "$m.ru-new"
		rm -f "$m.ru-del"
		if [ -s "$m.ru-new" ]; then mv -f "$m.ru-new" "$m"; else rm -f "$m.ru-new" "$m"; fi
		removed=$((removed + cnt))
	done
	rm -f "$MANIFEST"
	bust_caches
	sync
	echo "$removed"
	exit 0
fi

added=0
DICT="/tmp/ru-names-dict.tsv"
cp -f "$HERE/names.tsv" "$DICT" 2>/dev/null || DICT="$HERE/names.tsv"
# awk counts files by their first line, so an absent map.txt still needs a line
EMPTY="/tmp/ru-names-nomap.txt"; echo "#" > "$EMPTY"
LOG="${LOGS_PATH:-$STATE}/ru-names-scan.txt"
: > "$LOG"
# games with no Russian title yet: a list the user can send to the author
MISS_DIR="$SD/Отчёты"
MISS="$MISS_DIR/Без русских названий.txt"
rm -f "$SD/RuNames/untranslated.txt" 2>/dev/null; rmdir "$SD/RuNames" 2>/dev/null
mkdir -p "$MISS_DIR"
{
	echo "# Игры без русского названия (NX Redux · Русское издание+)"
	echo "# Отправьте этот файл автору: github.com/duck-px/nx-redux-ru (Issues)."
	echo "# В следующих версиях для этих игр появятся русские названия."
	echo "# Создан: $(date '+%d.%m.%Y %H:%M' 2>/dev/null)"
} > "$MISS"
for dir in "$ROMS"/*/; do
	[ -d "$dir" ] || continue
	dir="${dir%/}"
	m="$dir/map.txt"
	MAPIN="$EMPTY"; [ -s "$m" ] && MAPIN="$m"
	new="$(for f in "$dir"/*; do
		[ -e "$f" ] || continue
		f="${f%/}"; b="${f##*/}"
		if [ -d "$f" ]; then printf '%s/\n' "$b"; else printf '%s\n' "$b"; fi
	done | sort -u | awk -v missf="$MISS" -v sect="${dir##*/}" -f "$HERE/apply.awk" "$DICT" "$MAPIN" - 2>>"$LOG")"
	echo "$dir" >> "$LOG"
	[ -n "$new" ] || continue
	if [ -s "$m" ] && [ "$(tail -c1 "$m" | wc -l)" -eq 0 ]; then echo >> "$m"; fi
	printf '%s\n' "$new" >> "$m"
	printf '%s\n' "$new" | while IFS= read -r l; do printf '%s\t%s\n' "$dir" "$l"; done >> "$MANIFEST"
	added=$((added + $(printf '%s\n' "$new" | wc -l)))
done
sum() { sed -n "s/.* $1 \([0-9]*\).*/\1/p" "$LOG" | awk '{s+=$1} END {print s+0}'; }
scanned=$(sum scanned)
total=$(sum total)
named=$(sum named)
missed=$(sum missed)
bust_caches
sync
dictn=$(sed -n 's/.*dict \([0-9]*\).*/\1/p' "$LOG" | head -1)
# added, looked at (no name yet), dictionary size, all games, already named, still without a title
echo "$added $scanned ${dictn:-0} $total $named $missed"
