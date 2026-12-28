#!/bin/sh
# Cheat Sheets (Duck Shop): which games have a cheat sheet, and a request file
# (Отчёты/Шпаргалки для ИИ.txt) to hand to an AI for the rest. The program is in this folder.
cd "$(dirname "$0")" || exit 1
export SDL_NOMOUSE=1
./sheets.elf > "$LOGS_PATH/cheat-sheets.txt" 2>&1
