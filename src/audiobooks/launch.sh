#!/bin/sh
# NX Redux RU: "Аудиокниги" from the Duck Shop
cd "$(dirname "$0")" || exit 1
chmod +x ./abook ./abook_ui 2>/dev/null
exec ./abook_ui > "${LOGS_PATH:-/tmp}/audiobooks.txt" 2>&1
