#!/bin/sh
# Duck Shop add-on: remove the Russian radio pack - only the stations it added.
set -u
: "${XTRAS_STATE_DIR:=$SDCARD_PATH/.userdata/shared/xtras}"
F="$SDCARD_PATH/.userdata/shared/music-player/radio/stations.txt"
ADDED="$XTRAS_STATE_DIR/ru-radio.added"
echo "@30 Убираю станции…"
if [ -f "$F" ] && [ -f "$ADDED" ]; then
	grep -vxF -f "$ADDED" "$F" > "$F.tmp"
	mv -f "$F.tmp" "$F"
fi
rm -f "$ADDED" "$XTRAS_STATE_DIR/ru-radio.version"
sync
echo "@100 Готово"
exit 0
