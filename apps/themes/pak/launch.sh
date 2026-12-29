#!/bin/sh
# Themes (NX Redux RU): ready-made looks and light colours.
cd "$(dirname "$0")"
export SDL_NOMOUSE=1
./themes.elf > "$LOGS_PATH/themes.txt" 2>&1
