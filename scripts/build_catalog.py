#!/usr/bin/env python3
"""Duck Shop (Утиная лавка): build the catalog and the app archives.

    build_catalog.py <firmware tag> <releases.json> <out dir>
    build_catalog.py --app <id> <out dir>      only the archive of one app, to try on a device

<firmware tag>       the latest release of the firmware, e.g. v2.5.1-ru45 (an app without its own version gets "ru45")
<releases.json>      this repository's releases (gh api), for the download counts; "-" for none
<out dir>            gets catalog.tsv, <id>-<version>-<hash>.zip, the pictures and site/index.html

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
import struct
import sys
import zipfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FIELDS = ["draft", "name_ru", "name_en", "pak", "from", "build", "rust", "kit", "version", "size_mb", "min_fw", "section", "line_ru", "line_en", "desc_ru", "desc_en", "news_ru", "news_en"]
SECTIONS = ("play", "media", "games", "look")
# the shop's pictures: the app's icon 480x360 on a clear ground, a piece of its own screen 572x472 (it takes the ground's
# colour from its top left corner); no icon-light: icon-dark serves both themes, no shot-light: the icon is shown
PICTURES = ("icon-dark", "icon-light", "shot-dark", "shot-light")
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
    if not safe(meta["pak"]) or not meta["pak"].endswith((".pak", ".addon")):
        die(f"{d}: bad pak name")
    if meta["section"] and meta["section"] not in SECTIONS:
        die(f"{d}: section must be one of {', '.join(SECTIONS)}")
    return meta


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


def app_entries(app_id, d, m):
    """{archive path: (bytes, executable)} of one app"""
    if m["from"] != "repo":
        die(f"{app_id}: from must be repo")
    files = tree_from_dir(os.path.join(d, "pak"))
    # an app built here is nothing without its programs (scripts/build_native.sh puts them there)
    need = [m["rust"]] if m["rust"] else []
    if m["kit"]:
        need.append(f"{m['kit']}.elf")
    elif m["build"]:
        need.append(m["build"].split("/")[-1])
    elif os.path.isdir(os.path.join(d, "src")):
        need.append(f"{app_id}.elf")
    for n in need:
        if n not in files:
            die(f"{app_id}: no {n} in pak/: run scripts/build_native.sh first")
    main = "install.sh" if m["pak"].endswith(".addon") else "launch.sh"
    if main not in files:
        die(f"{app_id}: no {main} in pak/")
    entries = {f"{m['pak']}/{k}": v for k, v in files.items()}
    links = os.path.join(d, "links")
    if os.path.isdir(links):
        for k, v in tree_from_dir(links).items():
            entries[f".lavka/links/{k}"] = (v[0], False)
    return entries


def one(app_id, out):
    d = os.path.join(ROOT, "apps", app_id)
    m = read_app(d)
    os.makedirs(out, exist_ok=True)
    path = os.path.join(out, f"{app_id}-{m['version'] or 'test'}.zip")
    with open(path, "wb") as f:
        f.write(make_zip(app_entries(app_id, d, m)))
    print(path)


def picture(d, app_id, name, ext, out):
    """copies apps/<id>/<name>.<ext> to the release; a new picture gets a new name. "" when there is none"""
    p = os.path.join(d, f"{name}.{ext}")
    if not os.path.isfile(p):
        return ""
    with open(p, "rb") as f:
        data = f.read()
    kind = "" if name == "image" else f"{name}-"
    new = f"{app_id}-{kind}{hashlib.sha256(data).hexdigest()[:8]}.{ext}"
    with open(os.path.join(out, new), "wb") as f:
        f.write(data)
    return new


def shop_line(out):
    """The shop's own update (shop/, scripts/build_shop.sh): a comment line, which older shops skip. "" when there is none"""
    p = os.path.join(ROOT, "shop", "app.txt")
    if not os.path.isfile(p):
        return ""
    with open(p, encoding="utf-8") as f:
        m = dict((k.strip(), v.strip()) for k, v in (l.split(":", 1) for l in f if ":" in l and not l.startswith("#")))
    if m.get("draft"):
        return ""
    if not re.fullmatch(r"\d+(\.\d+)*", m.get("version", "")) or not m.get("min_fw") or not m.get("platform"):
        die("shop/app.txt: version (like 1.2), min_fw and platform are needed")
    files = tree_from_dir(os.path.join(ROOT, "shop", "pak"))
    if sorted(files) != ["lavka", "lavka_ui.elf", "version.txt"]:
        die("shop/pak is not complete: run scripts/build_shop.sh first")
    data = make_zip({f"Duck Shop.pak/{k}": (v[0], k != "version.txt") for k, v in files.items()})
    sha = hashlib.sha256(data).hexdigest()
    name = f"duckshop-{m['version']}-{sha[:8]}.zip"
    with open(os.path.join(out, name), "wb") as f:
        f.write(data)
    cells = [m["version"], name, sha, str(len(data)), m["min_fw"], m["platform"], esc(m.get("news_ru", "")), esc(m.get("news_en", ""))]
    print(f"{'the shop':12} {m['version']:10} {len(data) / 1048576:6.2f} MB  {sha[:12]}")
    return "#shop\t" + "\t".join(c.replace("\t", " ") for c in cells) + "\n"


def build(fw_tag, releases_json, out):
    os.makedirs(out, exist_ok=True)
    fw_ver = re.sub(r"^.*-(ru\d+)$", r"\1", fw_tag) or fw_tag
    counts = downloads(releases_json)
    rows, cards = [], []
    apps_dir = os.path.join(ROOT, "apps")
    # in the order of their Russian names, as the shop and the showcase list them
    ids = [i for i in os.listdir(apps_dir) if os.path.isfile(os.path.join(apps_dir, i, "app.txt"))]
    ids.sort(key=lambda i: read_app(os.path.join(apps_dir, i))["name_ru"].lower().replace("ё", "е"))
    for app_id in ids:
        d = os.path.join(apps_dir, app_id)
        if not re.match(r"^[a-z0-9_]+$", app_id):
            die(f"app id {app_id!r}: only a-z, 0-9 and _")
        m = read_app(d)
        if m["draft"]:
            print(f"{app_id:12} draft, not in the shop yet")
            continue
        entries = app_entries(app_id, d, m)
        data = make_zip(entries)
        sha = hashlib.sha256(data).hexdigest()
        version = m["version"] or fw_ver
        fname = f"{app_id}-{re.sub(r'[^A-Za-z0-9._-]', '_', version)}-{sha[:8]}.zip"
        with open(os.path.join(out, fname), "wb") as f:
            f.write(data)
        size = sum(len(v[0]) for k, v in entries.items() if not k.startswith(".lavka/"))
        if m["size_mb"]:
            size = int(m["size_mb"]) * 1048576  # an add-on: what it takes once it is set up
        image = picture(d, app_id, "image", "png", out)  # firmware up to ru44 and the showcase
        dark, light, shot_dark, shot_light = (picture(d, app_id, n, "webp", out) for n in PICTURES)
        rows.append([app_id, m["name_ru"], m["name_en"], version, fname, sha, str(len(data)), str(size), m["pak"], m["min_fw"],
                     image, str(counts.get(app_id, 0)), esc(m["desc_ru"]), esc(m["desc_en"]), esc(m["news_ru"]), esc(m["news_en"]),
                     # only at the end of a line: older firmware reads the first 16 columns
                     m["section"], esc(m["line_ru"]), esc(m["line_en"]), dark, light or dark, shot_dark, shot_light])
        cards.append(dict(id=app_id, file=fname, m=m, version=version, zip=len(data), size=size, image=image, dl=counts.get(app_id, 0)))
        print(f"{app_id:12} {version:10} {len(data) / 1048576:6.2f} MB  {sha[:12]}  {m['pak']}")
    with open(os.path.join(out, "catalog.tsv"), "w", encoding="utf-8", newline="\n") as f:
        f.write(f"#lavka 1\t{fw_tag}\n")
        f.write("#id\tname_ru\tname_en\tversion\tfile\tsha256\tzip_bytes\tsize_bytes\tpak\tmin_fw\timage\tdownloads\tdesc_ru\tdesc_en\tnews_ru\tnews_en"
                "\tsection\tline_ru\tline_en\ticon_dark\ticon_light\tshot_dark\tshot_light\n")
        f.write(shop_line(out))
        for r in rows:
            f.write("\t".join(c.replace("\t", " ") for c in r) + "\n")
    site(out, cards, fw_tag)


def mb(b):
    """1,5 МБ: a decimal comma and a non-breaking space, as Russian text wants"""
    t = f"{b / 1048576:.1f}\u00a0МБ" if b >= 1048576 else f"{(b + 1023) // 1024}\u00a0КБ"
    return t.replace(".", ",")


def ver(v):
    return ("v" + v) if v[:1].isdigit() else v


def png_size(path):
    with open(path, "rb") as f:
        head = f.read(24)
    if head[:8] != b"\x89PNG\r\n\x1a\n":
        return 640, 360
    return struct.unpack(">II", head[16:24])


def site(out, cards, fw_tag):
    sd = os.path.join(out, "site")
    os.makedirs(sd, exist_ok=True)
    banner = os.path.join(ROOT, "docs", "banner.jpg")
    has_banner = os.path.isfile(banner)
    if has_banner:
        shutil.copy(banner, os.path.join(sd, "banner.jpg"))
    dl_base = "https://github.com/duck-px/nx-apps/releases/latest/download/"
    items = []
    for c in cards:
        m = c["m"]
        name = html.escape(m["name_ru"])
        img = ""
        if c["image"]:
            shutil.copy(os.path.join(out, c["image"]), os.path.join(sd, c["image"]))
            w, h = png_size(os.path.join(out, c["image"]))
            img = f'<img src="{html.escape(c["image"])}" alt="{name}" width="{w}" height="{h}" loading="lazy" decoding="async">'
        news = f'<div class="news"><b>Что нового</b><p>{html.escape(m["news_ru"])}</p></div>' if m["news_ru"] else ""
        dl = f' · скачиваний: {c["dl"]}' if c["dl"] else ""
        items.append(
            f'<article><div class="pic">{img}</div><div class="body"><h2>{name}</h2>'
            f'<p class="meta">{html.escape(ver(c["version"]))} · на карте {mb(c["size"])}{dl}</p>'
            f'<p>{html.escape(m["desc_ru"])}</p>{news}'
            f'<a class="btn" href="{dl_base}{html.escape(c["file"])}">Скачать архив · {mb(c["zip"])}</a></div></article>')
    banner_html = ('<img class="banner" src="banner.jpg" alt="Утиная лавка — магазин приложений для DuckPX" '
                   'width="2400" height="1200" fetchpriority="high">') if has_banner else ""
    page = f"""<!DOCTYPE html>
<html lang="ru"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Утиная лавка — приложения для DuckPX</title>
<meta name="description" content="Магазин приложений для прошивки DuckPX: каждое приложение отдельно, с подписанным каталогом, обновлениями и откатом версий.">
<meta name="color-scheme" content="dark"><meta name="theme-color" content="#0a0a0c">
<meta property="og:title" content="Утиная лавка"><meta property="og:description" content="Магазин приложений для DuckPX">
<meta property="og:image" content="https://duck-px.github.io/nx-apps/banner.jpg"><meta property="og:type" content="website">
<style>
:root{{--bg:#0a0a0c;--tile:#1c1c20;--tile2:#26262b;--line:#34343c;--text:#f5f5f7;--soft:#8c8c96;--acc:#3db2ff;--duck:#ffce33;
--ease-out:cubic-bezier(0.23,1,0.32,1);color-scheme:dark}}
*{{box-sizing:border-box}}
body{{margin:0;background:var(--bg);color:var(--text);font:16px/1.55 system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;-webkit-tap-highlight-color:transparent}}
main{{max-width:1080px;margin:0 auto;padding:24px 20px 60px}}
.skip{{position:absolute;left:-9999px}}.skip:focus-visible{{left:20px;top:12px;background:var(--tile);padding:8px 14px;border-radius:12px}}
.banner{{display:block;width:100%;height:auto;border-radius:26px;margin-bottom:20px}}
h1,h2{{text-wrap:balance}}
h1{{margin:0;font-size:34px}}
.sr{{position:absolute;width:1px;height:1px;overflow:hidden;clip-path:inset(50%);white-space:nowrap}}
.how{{display:grid;grid-template-columns:repeat(auto-fit,minmax(240px,1fr));gap:14px;margin-bottom:20px}}
.how div{{background:var(--tile);border-radius:20px;padding:18px 20px;text-wrap:pretty}}.how b{{color:var(--acc);display:block;margin-bottom:4px}}
.grid{{display:grid;grid-template-columns:repeat(auto-fill,minmax(300px,1fr));gap:16px}}
article{{background:var(--tile);border-radius:26px;overflow:hidden;display:flex;flex-direction:column;min-width:0}}
.pic{{position:relative;background:var(--tile);aspect-ratio:16/9;border-bottom:1px solid var(--line)}}
.pic img{{position:absolute;inset:6% 0;width:100%;height:88%;object-fit:contain}}
.body{{padding:18px 22px 22px;display:flex;flex-direction:column;flex:1;overflow-wrap:anywhere}}
h2{{margin:0 0 2px;font-size:22px}}.meta{{margin:0;color:var(--soft);font-size:14px;font-variant-numeric:tabular-nums}}
.body>p{{text-wrap:pretty}}
.news{{background:var(--tile2);border-radius:16px;padding:10px 14px;margin:0 0 16px}}
.news b{{color:var(--acc);font-size:12px;letter-spacing:.08em;text-transform:uppercase}}.news p{{margin:4px 0 0}}
.btn{{margin-top:auto;align-self:flex-start;display:inline-block;padding:10px 18px;border-radius:999px;background:var(--tile2);border:1px solid var(--line);
color:var(--text);text-decoration:none;font-weight:600;font-variant-numeric:tabular-nums;touch-action:manipulation;
transition:background-color 150ms ease,border-color 150ms ease,transform 160ms var(--ease-out)}}
.btn:active{{transform:scale(0.97)}}
@media (hover:hover) and (pointer:fine){{.btn:hover{{background:#30303a;border-color:var(--acc)}}}}
@media (prefers-reduced-motion:reduce){{.btn{{transition:background-color 150ms ease,border-color 150ms ease}}.btn:active{{transform:none}}}}
a{{color:var(--acc)}}a:focus-visible{{outline:2px solid var(--acc);outline-offset:3px;border-radius:6px}}.btn:focus-visible{{border-radius:999px}}
footer{{color:var(--soft);margin-top:28px;font-size:14px}}
</style></head><body>
<a class="skip" href="#apps">К приложениям</a>
<main>
{banner_html}
<h1 class="sr">Утиная лавка — приложения для <span translate="no">DuckPX</span></h1>
<section class="how">
<div><b>С приставки</b>Приложения → Утиная лавка. Выберите приложение и нажмите A: там «Установить», «Обновить» и «Удалить».</div>
<div><b>Без Wi-Fi</b>Нажмите «Скачать архив» у приложения, положите файл в папку «Утиная лавка/Входящие» на карте. Он появится в Лавке, в разделе «Мои».</div>
<div><b>Куда ставится</b>В папку Tools на карте: обновление прошивки её не трогает.</div>
</section>
<section class="grid" id="apps">
{chr(10).join(items)}
</section>
<footer>Каталог для прошивки <span translate="no">{html.escape(fw_tag)}</span> · <a href="https://github.com/duck-px/duckpx">прошивка</a> · <a href="https://github.com/duck-px/nx-apps">исходники Лавки</a> · <a href="https://t.me/duck_px" translate="no">@duck_px</a></footer>
</main></body></html>
"""
    with open(os.path.join(sd, "index.html"), "w", encoding="utf-8") as f:
        f.write(page)


if __name__ == "__main__":
    if len(sys.argv) == 4 and sys.argv[1] == "--app":
        one(sys.argv[2], sys.argv[3])
        sys.exit(0)
    if len(sys.argv) != 4:
        die(__doc__)
    build(*sys.argv[1:])
