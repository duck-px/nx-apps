#!/usr/bin/env python3
"""Cheat Database: the lists and the archive the app works with, from libretro-database (CC BY-SA 4.0).

    cheats.py index <libretro-database.zip>              writes apps/cheatdb/pak/cheats.idx
    cheats.py zip <libretro-database.zip> <cheats.zip>   the whole database for the consoles the app knows

<libretro-database.zip>  https://codeload.github.com/libretro/libretro-database/zip/<commit>

The index names the commit it was made from, so the app finds a game's cheats without asking GitHub's
API (60 requests an hour for one address) and takes every file from that very commit. To renew the
cheats: "index" with a new archive and a higher version in apps/cheatdb/app.txt. Standard library only.
"""
import os
import re
import sys
import zipfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
APP = os.path.join(ROOT, "apps", "cheatdb")
DATE = (2020, 1, 1, 0, 0, 0)


def folders():
    """the folders the app knows: CHEATDB_MAP in cheatdb_data.c"""
    with open(os.path.join(APP, "src", "cheatdb_data.c"), encoding="utf-8") as f:
        table = f.read().split("CHEATDB_MAP[] = {", 1)[1].split("};", 1)[0]
    return sorted(set(re.findall(r'\{"[^"]+", "([^"]+)"\}', table)))


def cheats(z):
    """{folder: {file name: entry}}"""
    out = {f: {} for f in folders()}
    for i in z.infolist():
        p = i.filename.split("/")
        if len(p) == 4 and p[1] == "cht" and p[2] in out and p[3].endswith(".cht"):
            out[p[2]][p[3]] = i
    for f, files in out.items():
        if not files:
            sys.exit(f"error: no cheats in {f}")
    return out


def main():
    if len(sys.argv) < 3 or sys.argv[1] not in ("index", "zip") or len(sys.argv) != (3 if sys.argv[1] == "index" else 4):
        sys.exit(__doc__)
    with zipfile.ZipFile(sys.argv[2]) as z:
        commit = z.comment.decode("ascii", "replace")
        if not re.fullmatch(r"[0-9a-f]{40}", commit):
            sys.exit("error: not an archive from codeload.github.com: it does not name its commit")
        found = cheats(z)
        if sys.argv[1] == "index":
            with open(os.path.join(APP, "pak", "cheats.idx"), "w", encoding="utf-8", newline="\n") as f:
                f.write(f"#cheats 1\t{commit}\n")
                for folder in sorted(found):
                    f.write(f"={folder}\n")
                    f.writelines(n + "\n" for n in sorted(found[folder]))
        else:
            with zipfile.ZipFile(sys.argv[3], "w", zipfile.ZIP_DEFLATED, compresslevel=9) as o:
                for folder in sorted(found):
                    for n in sorted(found[folder]):
                        zi = zipfile.ZipInfo(f"{folder}/{n}", DATE)
                        zi.external_attr = 0o100644 << 16
                        zi.compress_type = zipfile.ZIP_DEFLATED
                        o.writestr(zi, z.read(found[folder][n]))
    print(commit, sum(len(v) for v in found.values()))


if __name__ == "__main__":
    main()
