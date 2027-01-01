#!/usr/bin/env python3
"""mksheets.py <Guides folder> <sheets.txt>: all cheat sheets in one file, "=MD/Aladdin" before each."""
import os
import sys

src, out = sys.argv[1:]
with open(out, "w", encoding="utf-8", newline="\n") as f:
    for tag in sorted(os.listdir(src)):
        for n in sorted(os.listdir(os.path.join(src, tag))):
            t = open(os.path.join(src, tag, n), encoding="utf-8").read().strip()
            if any(l.startswith("=") for l in t.split("\n")):
                sys.exit(f"{n}: a line starts with =")
            f.write(f"={tag}/{n[:-4]}\n{t}\n")
