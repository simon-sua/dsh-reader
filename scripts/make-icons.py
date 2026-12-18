"""Render Reader's original open-book icon (matching icon.svg) to raster, ICO and ICNS.

Usage: python scripts/make-icons.py   (requires Pillow)
"""
from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "desktop" / "assets" / "icons"
ASSETS = ROOT / "assets"
OUT.mkdir(parents=True, exist_ok=True)
ASSETS.mkdir(parents=True, exist_ok=True)

S = 4096          # supersampled canvas
K = S / 64.0      # SVG viewBox units -> pixels


def px(v):
    return int(round(v * K))


def line(draw, pts, fill, width, round_caps=True):
    pts = [(px(x), px(y)) for x, y in pts]
    w = max(1, px(width))
    draw.line(pts, fill=fill, width=w, joint="curve")
    if round_caps:
        r = w / 2.0
        for x, y in (pts[0], pts[-1]):
            draw.ellipse((x - r, y - r, x + r, y + r), fill=fill)


# Rounded gradient tile (#2f6f6a -> #1d4a52).
mask = Image.new("L", (S, S), 0)
ImageDraw.Draw(mask).rounded_rectangle((px(6), px(10), px(58) - 1, px(54) - 1), radius=px(7), fill=255)
grad = Image.new("RGB", (S, S), "#2f6f6a")
gd = ImageDraw.Draw(grad)
a, b = (47, 111, 106), (29, 74, 82)
for y in range(S):
    t = y / (S - 1)
    # Diagonal feel: darker toward the lower right.
    gd.line([(0, y), (S, y)], fill=tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(3)))
img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
img.paste(grad, (0, 0), mask)
d = ImageDraw.Draw(img)

# Paper pages and spine.
d.rounded_rectangle((px(10), px(14), px(54) - 1, px(50) - 1), radius=px(4), fill="#f7f3e8")
line(d, [(33, 14), (33, 50)], "#cfc6b2", 2.0, False)
# Text lines (rounded strokes).
for x0, x1, y in [(16, 27, 22), (16, 27, 28), (16, 25, 34), (37, 48, 22), (37, 48, 28), (37, 46, 34)]:
    line(d, [(x0, y), (x1, y)], "#5d6b66", 2.2)
# Teal binding highlight.
line(d, [(33, 15), (33, 49)], "#2f6f6a", 2.4)
# Warm bookmark chevron, the one accent from the original SVG.
line(d, [(28, 44), (33, 38), (38, 44)], "#b45309", 2.6)

master = img.resize((1024, 1024), Image.Resampling.LANCZOS)
master.save(OUT / "icon.png")
master.resize((512, 512), Image.Resampling.LANCZOS).save(ASSETS / "icon-512.png")
master.resize((180, 180), Image.Resampling.LANCZOS).save(ASSETS / "icon-180.png")
master.resize((128, 128), Image.Resampling.LANCZOS).save(ASSETS / "icon-128.png")
master.save(ASSETS / "icon.ico", format="ICO", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
try:
    master.save(ASSETS / "icon.icns", format="ICNS")
except Exception as exc:  # pragma: no cover - only on Pillow builds without ICNS writer
    print("ICNS writer unavailable:", exc)
co = master.convert("RGBA")
master.resize((48, 48), Image.Resampling.LANCZOS).save(ASSETS / "icon-48.png")
print("icons written to", OUT, "and", ASSETS)
