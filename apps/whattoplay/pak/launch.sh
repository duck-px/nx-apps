#!/bin/sh
# What to Play (Duck Shop): a random game; A starts it. The program is in this folder.
cd "$(dirname "$0")" || exit 1
export SDL_NOMOUSE=1
./whattoplay.elf > "$LOGS_PATH/what-to-play.txt" 2>&1
