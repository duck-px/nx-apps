#!/bin/sh
# Russian game titles (Duck Shop): adds titles to games copied to the card since the last run.
# Existing names (including your own) are kept. The result shows on its own screen (B closes);
# games still without a title are listed in Отчёты/Без русских названий.txt for the author.
cd "$(dirname "$0")" || exit 1
export SDL_NOMOUSE=1
./runames.elf > "$LOGS_PATH/ru-names.txt" 2>&1
