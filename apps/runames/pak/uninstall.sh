#!/bin/sh
# The shop runs this before it removes the app: takes back only the lines this app added.
cd "$(dirname "$0")" || exit 0
sh ./apply.sh remove > /dev/null
