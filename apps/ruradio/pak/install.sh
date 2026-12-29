#!/bin/sh
# Duck Shop add-on: Russian radio pack (NX Redux RU). Merges stations into the
# music player's stations.txt: keeps every station already there, skips URLs
# that are already listed, stops at the player's limit of 32. No network.
set -u
: "${XTRAS_STATE_DIR:=$SDCARD_PATH/.userdata/shared/xtras}"
DIR="$SDCARD_PATH/.userdata/shared/music-player/radio"
F="$DIR/stations.txt"
ADDED="$XTRAS_STATE_DIR/ru-radio.added"
MAX=32
CARD_MARK=shop
# Added before, by the firmware's Xtras: a station the user deleted since then stays deleted.
[ "${NX_SETUP:-}" = adopt ] && exit 0
mkdir -p "$DIR" "$XTRAS_STATE_DIR" || { echo "ERROR: cannot create $DIR"; exit 1; }
echo "@20 Добавляю станции…"
# No file yet = the player shows its single built-in station; keep it.
[ -f "$F" ] || printf '%s\n' "Hitz FM|https://stream.rcs.revma.com/488kt4sbv4uvv|Pop|More the Hitz, One the Time" > "$F"
if [ -s "$F" ] && [ "$(tail -c1 "$F" | wc -l)" -eq 0 ]; then echo >> "$F"; fi
n=0
while IFS= read -r line; do
	[ -n "$line" ] || continue
	cnt=$(grep -c . "$F")
	[ "$cnt" -lt "$MAX" ] || break
	url="$(echo "$line" | cut -d'|' -f2)"
	grep -qF "|$url|" "$F" && continue
	printf '%s\n' "$line" >> "$F"
	printf '%s\n' "$line" >> "$ADDED"
	n=$((n + 1))
done < "$CATALOG_DIR/stations-ru.txt"
sync
echo "@100 Готово"
echo "$CARD_MARK" > "$XTRAS_STATE_DIR/ru-radio.version"
if [ "$n" -gt 0 ]; then
	echo "DONE: Станций добавлено: $n. Открой Музыку → Радио."
else
	echo "DONE: Новых станций нет: в списке Музыки может быть не больше $MAX."
fi
exit 0
