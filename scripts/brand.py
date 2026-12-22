# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow==13.0.0", "resvg-py==0.5.0"]
# ///
"""Rebuild the WordTaxi brand files with uv run scripts/brand.py. No fonts needed. See docs/brand.md."""

import re
from io import BytesIO
from pathlib import Path
from struct import pack, unpack_from

from PIL import Image
from resvg_py import svg_to_bytes

ROOT = Path(__file__).resolve().parents[1]
MASTERS = ROOT / "scripts" / "brand"
ICONS = ROOT / "src-tauri" / "icons"
PUBLIC = ROOT / "public"
BRAND = PUBLIC / "brand"
NIGHT = "#171611"
# The name on dark and on light backgrounds.
IVORY, INK = "#f4f2ec", "#1f1b12"


def read(path):
    """The drawing inside an SVG and its box: x, y, width, height."""
    text = path.read_text(encoding="utf-8")
    box = [float(n) for n in re.search(r'viewBox="([^"]+)"', text)[1].split()]
    body = re.sub(r"<!--.*?-->|<title>.*?</title>", "", re.search(r"<svg[^>]*>(.*)</svg>", text, re.S)[1])
    return re.sub(r"\s*\n\s*", "", body), box


def place(art, width, x, y):
    """Put a drawing at x, y with this width. Returns the markup and the height."""
    body, (left, top, w, h) = art
    k = width / w
    return f'<g transform="translate({x - left * k:.2f} {y - top * k:.2f}) scale({k:.4f})">{body}</g>', h * k


def svg(width, height, *parts):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">'
            f"<title>WordTaxi</title>{''.join(parts)}</svg>\n")


def write(name, text):
    (BRAND / f"{name}.svg").write_text(text, encoding="utf-8", newline="\n")


def render(text, width):
    return Image.open(BytesIO(svg_to_bytes(svg_string=text, width=width))).convert("RGBA")


def frames(path):
    """The PNG drawings inside an ICO, by size."""
    data = path.read_bytes()
    found = {}
    for i in range(unpack_from("<H", data, 4)[0]):
        size, *_, length, offset = unpack_from("<BBBBHHII", data, 6 + 16 * i)
        found[size or 256] = data[offset:offset + length]
    return found


def ico(images):
    head, body = pack("<HHH", 0, 1, len(images)), b""
    for size, data in images.items():
        head += pack("<BBBBHHII", size, size, 0, 0, 1, 32, len(data), 6 + 16 * len(images) + len(body))
        body += data
    return head + body


BRAND.mkdir(parents=True, exist_ok=True)
taxi = read(ICONS / "icon.svg")
name = read(MASTERS / "wordmark.svg")

# The app icon is the symbol and the favicon. The tile is for places that show square pictures.
for file in ("mark", "favicon"):
    write(file, (ICONS / "icon.svg").read_text(encoding="utf-8").strip() + "\n")
tile = svg(512, 512, f'<rect width="512" height="512" fill="{NIGHT}"/>', place(taxi, 384, 64, 68)[0])
write("icon", tile)
render(tile, 1024).convert("RGB").save(BRAND / "icon.png", optimize=True)

# The app icon has its own drawing for small sizes, so the favicons use the same ones.
drawn = frames(ICONS / "icon.ico")
small = {size: drawn[size] for size in (16, 32, 48)}
for size, data in small.items():
    (BRAND / f"favicon-{size}.png").write_bytes(data)
(BRAND / "favicon.ico").write_bytes(ico(small))

horizontal = svg(680, 148, place(taxi, 148, 0, 0)[0], place(name, 510, 170, 18)[0])
below, name_height = place(name, 560, 0, 276)
stacked = svg(560, round(276 + name_height), place(taxi, 262, 149, 0)[0], below)
for file, art in (("horizontal", horizontal), ("stacked", stacked)):
    write(file, art)
    write(f"{file}-light", art.replace(IVORY, INK))

# Social preview: the logo and two lines in the middle, greetings around them.
logo, logo_height = place(read(BRAND / "horizontal.svg"), 700, 290, 180)
tagline, tagline_height = place(read(MASTERS / "og-tagline.svg"), 660, 310, 180 + logo_height + 36)
purpose, _ = place(read(MASTERS / "og-purpose.svg"), 590, 345, 180 + logo_height + 36 + tagline_height + 20)
preview = svg(1280, 640, f'<rect width="1280" height="640" fill="{NIGHT}"/>',
              read(MASTERS / "og-greetings.svg")[0], logo, tagline, purpose)
render(preview, 1280).convert("RGB").save(PUBLIC / "og.png", optimize=True)
if (PUBLIC / "og.png").stat().st_size >= 1_000_000:
    raise ValueError("GitHub takes a social preview only under 1 MB")
