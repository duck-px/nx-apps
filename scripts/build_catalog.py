#!/usr/bin/env python3
"""Duck Shop (Утиная лавка): build the catalog and the app archives.

    build_catalog.py <firmware apps zip> <firmware tag> <releases.json> <out dir>

<firmware apps zip>  nx-apps-paks-tg5040.zip from the latest NX Redux RU release (Tools/<App>.pak/...)
<firmware tag>       that release's tag, e.g. v2.5.1-ru30 (an app without its own version gets "ru30")
<releases.json>      this repository's releases (gh api), for the download counts; "-" for none
<out dir>            gets catalog.tsv, <id>-<version>-<hash>.zip, <id>.png and site/index.html

Archives are deterministic (sorted entries, fixed dates), so an unchanged app keeps its checksum
and the device does not offer it as an update. Standard library only.
"""
import hashlib
import html
import io
import json
import os
import re
import shutil
import sys
import zipfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FIELDS = ["name_ru", "name_en", "pak", "from", "version", "min_fw", "desc_ru", "desc_en", "news_ru", "news_en"]
DATE = (2020, 1, 1, 0, 0, 0)


def die(msg):
    print("error: " + msg, file=sys.stderr)
    sys.exit(1)


def safe(name):
    return bool(name) and "/" not in name and "\\" not in name and not name.startswith(".") and ".." not in name and "\t" not in name


def read_app(d):
    meta = {k: "" for k in FIELDS}
    with open(os.path.join(d, "app.txt"), encoding="utf-8") as f:
        for line in f:
            line = line.rstrip("\n")
            if not line or line.startswith("#") or ":" not in line:
                continue
            k, v = line.split(":", 1)
            k = k.strip()
            if k in meta:
                meta[k] = v.strip()
    for k in ("name_ru", "pak", "from"):
        if not meta[k]:
            die(f"{d}: no {k}")
    if not safe(meta["pak"]) or not meta["pak"].endswith(".pak"):
        die(f"{d}: bad pak name")
    return meta


def tree_from_zip(z, prefix):
    """files under prefix in the firmware zip: {relative path: (bytes, executable)}"""
    out = {}
    for info in z.infolist():
        if info.is_dir() or not info.filename.startswith(prefix):
            continue
        rel = info.filename[len(prefix):]
        if not rel:
            continue
        mode = (info.external_attr >> 16) & 0o777
        out[rel] = (z.read(info), bool(mode & 0o111) or rel.endswith(".sh") or rel.endswith(".elf"))
    return out


def tree_from_dir(d):
    out = {}
    for base, _, files in os.walk(d):
        for n in files:
            p = os.path.join(base, n)
            rel = os.path.relpath(p, d).replace(os.sep, "/")
            with open(p, "rb") as f:
                out[rel] = (f.read(), os.access(p, os.X_OK) or n.endswith(".sh") or n.endswith(".elf"))
    return out


def make_zip(entries):
    """entries: {archive path: (bytes, executable)} -> deterministic zip bytes"""
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        dirs = set()
        for path in entries:
            parts = path.split("/")[:-1]
            for i in range(1, len(parts) + 1):
                dirs.add("/".join(parts[:i]) + "/")
        for d in sorted(dirs):
            zi = zipfile.ZipInfo(d, DATE)
            zi.external_attr = (0o40755 << 16) | 0x10
            z.writestr(zi, b"")
        for path in sorted(entries):
            data, ex = entries[path]
            zi = zipfile.ZipInfo(path, DATE)
            zi.external_attr = ((0o100755 if ex else 0o100644) << 16)
            zi.compress_type = zipfile.ZIP_DEFLATED
            z.writestr(zi, data)
    return buf.getvalue()


def esc(s):
    return s.replace("\t", " ").replace("\r", "").replace("\n", "\\n")


def downloads(releases_json):
    counts = {}
    if releases_json == "-" or not os.path.exists(releases_json):
        return counts
    with open(releases_json, encoding="utf-8") as f:
        text = f.read().strip()
    # gh api --paginate prints one JSON array per page
    rels = []
    for chunk in re.split(r"\]\s*\[", text.strip()[1:-1]) if text.startswith("[") else []:
        try:
            rels += json.loads("[" + chunk + "]")
        except ValueError:
            pass
    for r in rels:
        for a in r.get("assets", []):
            m = re.match(r"^([a-z0-9_-]+?)-.*\.zip$", a.get("name", ""))
            if m:
                counts[m.group(1)] = counts.get(m.group(1), 0) + int(a.get("download_count", 0))
    return counts


def build(fw_zip, fw_tag, releases_json, out):
    os.makedirs(out, exist_ok=True)
    fw_ver = re.sub(r"^.*-(ru\d+)$", r"\1", fw_tag) or fw_tag
    counts = downloads(releases_json)
    z = zipfile.ZipFile(fw_zip)
    rows, cards = [], []
    apps_dir = os.path.join(ROOT, "apps")
    for app_id in sorted(os.listdir(apps_dir)):
        d = os.path.join(apps_dir, app_id)
        if not os.path.isfile(os.path.join(d, "app.txt")):
            continue
        if not re.match(r"^[a-z0-9_]+$", app_id):
            die(f"app id {app_id!r}: only a-z, 0-9 and _")
        m = read_app(d)
        src = m["from"]
        if src == "firmware":
            files = tree_from_zip(z, f"Tools/{m['pak']}/")
        elif src.startswith("xtras:"):
            files = tree_from_zip(z, f"Tools/Xtras.pak/catalog/{src[6:]}/pak/")
        elif src == "repo":
            files = tree_from_dir(os.path.join(d, "pak"))
        else:
            die(f"{app_id}: from must be firmware, xtras:<id> or repo")
        if "launch.sh" not in files:
            die(f"{app_id}: {src} has no launch.sh for {m['pak']}")
        entries = {f"{m['pak']}/{k}": v for k, v in files.items()}
        links = os.path.join(d, "links")
        if os.path.isdir(links):
            for k, v in tree_from_dir(links).items():
                entries[f".lavka/links/{k}"] = (v[0], False)
        data = make_zip(entries)
        sha = hashlib.sha256(data).hexdigest()
        version = m["version"] or fw_ver
        fname = f"{app_id}-{re.sub(r'[^A-Za-z0-9._-]', '_', version)}-{sha[:8]}.zip"
        with open(os.path.join(out, fname), "wb") as f:
            f.write(data)
        size = sum(len(v[0]) for k, v in entries.items() if not k.startswith(".lavka/"))
        image = ""
        if os.path.isfile(os.path.join(d, "image.png")):
            with open(os.path.join(d, "image.png"), "rb") as f:
                img = f.read()
            image = f"{app_id}-{hashlib.sha256(img).hexdigest()[:8]}.png"  # a new picture gets a new name
            with open(os.path.join(out, image), "wb") as f:
                f.write(img)
        rows.append([app_id, m["name_ru"], m["name_en"], version, fname, sha, str(len(data)), str(size), m["pak"], m["min_fw"],
                     image, str(counts.get(app_id, 0)), esc(m["desc_ru"]), esc(m["desc_en"]), esc(m["news_ru"]), esc(m["news_en"])])
        cards.append(dict(id=app_id, m=m, version=version, zip=len(data), size=size, image=image, dl=counts.get(app_id, 0)))
        print(f"{app_id:12} {version:10} {len(data) / 1048576:6.2f} MB  {sha[:12]}  {m['pak']}")
    with open(os.path.join(out, "catalog.tsv"), "w", encoding="utf-8", newline="\n") as f:
        f.write(f"#lavka 1\t{fw_tag}\n")
        f.write("#id\tname_ru\tname_en\tversion\tfile\tsha256\tzip_bytes\tsize_bytes\tpak\tmin_fw\timage\tdownloads\tdesc_ru\tdesc_en\tnews_ru\tnews_en\n")
        for r in rows:
            f.write("\t".join(c.replace("\t", " ") for c in r) + "\n")
    site(out, cards, fw_tag)


def mb(b):
    return f"{b / 1048576:.1f} МБ" if b >= 1048576 else f"{(b + 1023) // 1024} КБ"


def site(out, cards, fw_tag):
    sd = os.path.join(out, "site")
    os.makedirs(sd, exist_ok=True)
    items = []
    for c in cards:
        m = c["m"]
        if c["image"]:
            shutil.copy(os.path.join(out, c["image"]), os.path.join(sd, c["image"]))
        img = f'<img src="{html.escape(c["image"])}" alt="">' if c["image"] else ""
        news = f'<div class="news"><b>Что нового</b><p>{html.escape(m["news_ru"])}</p></div>' if m["news_ru"] else ""
        items.append(
            f'<article><div class="pic">{img}</div><div class="body"><h2>{html.escape(m["name_ru"])}</h2>'
            f'<div class="meta">v{html.escape(c["version"])} · скачать {mb(c["zip"])} · на карте {mb(c["size"])}'
            f'{" · скачиваний: " + str(c["dl"]) if c["dl"] else ""}</div>'
            f'<p>{html.escape(m["desc_ru"])}</p>{news}</div></article>')
    page = f"""<!DOCTYPE html>
<html lang="ru"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Утиная лавка — приложения для NX Redux · Русское издание+</title>
<style>
:root{{--bg:#0a0a0c;--tile:#1c1c20;--tile2:#26262b;--text:#f5f5f7;--soft:#8c8c96;--acc:#3db2ff;--amber:#f2b84b}}
*{{box-sizing:border-box}}body{{margin:0;background:var(--bg);color:var(--text);font:16px/1.5 system-ui,-apple-system,"Segoe UI",Roboto,sans-serif}}
main{{max-width:1080px;margin:0 auto;padding:32px 20px 60px}}
header{{background:var(--tile);border-radius:26px;padding:28px 32px;margin-bottom:20px}}
h1{{margin:0;font-size:34px}}header p{{margin:6px 0 0;color:var(--soft)}}
.how{{display:grid;grid-template-columns:repeat(auto-fit,minmax(240px,1fr));gap:14px;margin-bottom:20px}}
.how div{{background:var(--tile);border-radius:20px;padding:18px 20px}}.how b{{color:var(--acc);display:block;margin-bottom:4px}}
.grid{{display:grid;grid-template-columns:repeat(auto-fill,minmax(320px,1fr));gap:16px}}
article{{background:var(--tile);border-radius:26px;overflow:hidden;display:flex;flex-direction:column}}
.pic{{background:var(--tile2);height:180px;display:flex;align-items:center;justify-content:center}}.pic img{{max-height:160px;max-width:90%}}
.body{{padding:18px 22px 22px}}h2{{margin:0 0 4px;font-size:22px}}.meta{{color:var(--soft);font-size:14px}}
.news{{background:var(--tile2);border-radius:16px;padding:10px 14px;margin-top:10px}}.news b{{color:var(--acc);font-size:12px;letter-spacing:.08em;text-transform:uppercase}}.news p{{margin:4px 0 0}}
footer{{color:var(--soft);margin-top:28px;font-size:14px}}a{{color:var(--acc)}}
</style></head><body><main>
<header><h1>🦆 Утиная лавка</h1><p>Приложения для прошивки NX Redux · Русское издание+ (TrimUI Brick / Brick Pro / Smart Pro). Каталог подписан, каждое приложение проверяется перед установкой.</p></header>
<section class="how">
<div><b>С приставки</b>Приложения → Утиная лавка. Нужен Wi-Fi. A — установить, X — удалить, Y — вернуть прошлую версию.</div>
<div><b>Без Wi-Fi</b>Скачай архив из <a href="https://github.com/duck-px/nx-apps/releases/latest">последнего выпуска</a>, положи в папку «Утиная лавка/Входящие» на карте и открой Лавку → «Входящие».</div>
<div><b>Куда ставится</b>В папку Tools на карте: обновление прошивки приложения не трогает.</div>
</section>
<section class="grid">
{chr(10).join(items)}
</section>
<footer>Каталог для прошивки {html.escape(fw_tag)} · <a href="https://github.com/duck-px/nx-redux-ru">прошивка</a> · <a href="https://github.com/duck-px/nx-apps">исходники Лавки</a> · @duck_px</footer>
</main></body></html>
"""
    with open(os.path.join(sd, "index.html"), "w", encoding="utf-8") as f:
        f.write(page)


if __name__ == "__main__":
    if len(sys.argv) != 5:
        die(__doc__)
    build(*sys.argv[1:])
