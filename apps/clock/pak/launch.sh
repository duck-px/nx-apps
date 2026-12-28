#!/bin/sh
# Clock (Duck Shop): a big desk clock. The program is in this folder.
cd "$(dirname "$0")" || exit 1
export SDL_NOMOUSE=1
./clock.elf > "$LOGS_PATH/clock.txt" 2>&1
