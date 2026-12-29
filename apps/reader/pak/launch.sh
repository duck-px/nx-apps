#!/bin/sh
# Reader (NX Redux RU): FB2/EPUB/TXT books from the Books folder.
cd "$(dirname "$0")"
export SDL_NOMOUSE=1
mkdir -p /mnt/SDCARD/Books
./reader.elf > "$LOGS_PATH/reader.txt" 2>&1
