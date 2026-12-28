#!/usr/bin/env python3
"""Bake the layers in art/ (drawn at 2x) into res/ (1024x768 screen, 1x). Needs Pillow and Chrome.

    python3 art/make_res.py [chrome]

Run by hand after changing the art; the build only copies res/. What never moves is baked into the
three panels, so the program draws just the reels, the tape, the needles and the text.
"""
import math
import os
import subprocess
import sys
import tempfile

from PIL import Image, ImageChops, ImageEnhance, ImageFilter

HERE = os.path.dirname(os.path.abspath(__file__))
RES = os.path.join(os.path.dirname(HERE), "res")
CHROME = sys.argv[1] if len(sys.argv) > 1 else "google-chrome"
SLOT = "background:linear-gradient(180deg,#060607,#141416);box-shadow:inset 0 3px 6px rgba(0,0,0,.9),0 1px 0 rgba(255,255,255,.13)"
RING = "box-shadow:0 0 0 4px #F2B84B,0 0 18px rgba(242,184,75,.35)"


def art(name, w, h):
    im = Image.open(os.path.join(HERE, name))
    if im.mode == "RGB":
        return im.resize((w, h), Image.LANCZOS)
    return im.convert("RGBA").convert("RGBa").resize((w, h), Image.LANCZOS).convert("RGBA")


def drop(im, pad, dy, blur, op):
    """im on a transparent canvas grown by pad, with its shadow"""
    w, h = im.width + 2 * pad, im.height + 2 * pad
    a = Image.new("L", (w, h))
    a.paste(im.getchannel("A"), (pad, pad + dy))
    a = a.filter(ImageFilter.GaussianBlur(blur)).point(lambda v: int(v * op))
    out = Image.merge("RGBA", [Image.new("L", (w, h))] * 3 + [a])
    out.alpha_composite(im, (pad, pad))
    return out


def vu(x):
    cx, cy = x + 94, 562 + 111
    pt = lambda r, a: "%.2f %.2f" % (cx + r * math.sin(math.radians(a)), cy - r * math.cos(math.radians(a)))
    s = f'<path d="M{pt(74, -44)} A74 74 0 0 1 {pt(74, 20)}" stroke="#2A1A06" stroke-width="2.5"/>'
    s += f'<path d="M{pt(74, 20)} A74 74 0 0 1 {pt(74, 42)}" stroke="#B0170C" stroke-width="5"/>'
    for a in (-44, -27, -17, -8, 3, 20, 42):
        s += f'<path d="M{pt(74, a)} L{pt(85, a)}" stroke="{"#B0170C" if a >= 20 else "#2A1A06"}" stroke-width="2.5"/>'
    return s


def chrome(html, w, h):
    with tempfile.TemporaryDirectory() as t:
        with open(t + "/p.html", "w") as f:
            f.write("<!doctype html><style>body{margin:0}div{position:absolute;box-sizing:border-box}</style>" + html)
        subprocess.run([CHROME, "--headless", "--no-sandbox", "--hide-scrollbars", "--default-background-color=00000000",
                        f"--window-size={w},{h}", f"--screenshot={t}/p.png", f"file://{t}/p.html"],
                       check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        return Image.open(t + "/p.png").convert("RGBA")


def main():
    os.makedirs(RES, exist_ok=True)
    save = lambda im, n: im.save(os.path.join(RES, n + ".png"), optimize=True)

    box = lambda x, y, w, h, css: f'<div style="left:{x}px;top:{y}px;width:{w}px;height:{h}px;{css}"></div>'
    on_deck = chrome(
        box(440, 627, 276, 12, "border-radius:6px;" + SLOT)
        + box(736, 562, 256, 54, "border-radius:12px;" + SLOT) + box(736, 626, 256, 54, "border-radius:12px;" + SLOT)
        + f'<svg width="1024" height="768" fill="none" style="position:absolute;left:0;top:0">{vu(32)}{vu(232)}</svg>', 1024, 768)
    deck = art("deck.jpg", 1024, 768).convert("RGBA")
    deck.alpha_composite(on_deck)
    save(deck.convert("RGB"), "deck")
    empty = art("deck-empty.jpg", 1024, 768).convert("RGBA")
    empty.alpha_composite(chrome(box(32, 588, 960, 104, "border-radius:16px;" + SLOT), 1024, 768))
    save(empty.convert("RGB"), "deck-empty")
    save(ImageEnhance.Brightness(art("panel.jpg", 1024, 768)).enhance(0.8), "panel")

    save(art("reel.webp", 352, 352), "reel")
    save(art("reel-shadow.webp", 400, 400).getchannel("A"), "reel-shadow")
    save(drop(art("pack.webp", 316, 316), 0, 0, 1, 0), "pack")
    save(drop(art("pinch.webp", 46, 46), 16, 6, 5, 0.65), "pinch")

    # the boxes: their shape and shadow once, the six colours as they are
    boxes = [art(f"box{i}.webp", 960, 92) for i in range(1, 7)]
    for i, b in enumerate(boxes):
        save(drop(b, 16, 6, 6, 0.7), f"box{i + 1}")

    # small parts, cut from one page
    parts = {
        "ring": (0, 0, 1000, 140, box(24, 24, 954, 84, "border-radius:12px;" + RING)),
        "row": (0, 150, 940, 80, box(8, 158, 924, 64, "border-radius:14px;" + SLOT)),
        "row-on": (0, 240, 972, 112, box(24, 264, 924, 64, "border-radius:14px;background:linear-gradient(180deg,#3A3A41,#2A2A30);" + RING)),
        "key": (0, 360, 44, 44, box(5, 363, 34, 34, "border-radius:17px;background:linear-gradient(180deg,#FFFFFF,#C4C4CB);"
                "box-shadow:0 2px 4px rgba(0,0,0,.7),inset 0 -2px 2px rgba(0,0,0,.18)")),
        "lamp-on": (50, 360, 50, 50, box(68, 378, 14, 14, "border-radius:7px;background:#F2B84B;box-shadow:0 0 12px 3px rgba(242,184,75,.65)")),
        "lamp-off": (100, 360, 50, 50, box(118, 378, 14, 14, "border-radius:7px;background:#64646E;box-shadow:inset 0 1px 2px rgba(0,0,0,.6)")),
        "bar": (150, 360, 276, 12, box(150, 360, 276, 12, "border-radius:6px;background:linear-gradient(180deg,#FFD88A,#E09A2C)")),
        "scroll": (450, 360, 10, 40, box(450, 360, 10, 40, "border-radius:5px;background:linear-gradient(90deg,#C4C4CB,#85858F)")),
    }
    page = chrome("".join(p[4] for p in parts.values()), 1010, 420)
    for n, (x, y, w, h, _) in parts.items():
        save(page.crop((x, y, x + w, y + h)), n)


if __name__ == "__main__":
    main()
