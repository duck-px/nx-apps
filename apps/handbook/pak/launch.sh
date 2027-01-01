#!/bin/sh
# Handbook (Duck Shop): the program is in this folder, its sources are in rust/apps/handbook.
cd "$(dirname "$0")" || exit 1

# The CPU speeds up only while a screen is being drawn
echo schedutil > /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor 2>/dev/null
echo 408000 > /sys/devices/system/cpu/cpu0/cpufreq/scaling_min_freq 2>/dev/null
echo 2000000 > /sys/devices/system/cpu/cpu0/cpufreq/scaling_max_freq 2>/dev/null

export SDL_NOMOUSE=1
./handbook.elf > "$LOGS_PATH/handbook.txt" 2>&1
