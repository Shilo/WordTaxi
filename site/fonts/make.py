# /// script
# requires-python = ">=3.11"
# dependencies = ["fonttools==4.66.1", "brotli==1.2.0"]
# ///
"""Cut the site's fonts down to the letters it uses: uv run site/fonts/make.py [folder with the originals]

Run it after changing a text in Chinese, Japanese or Korean, or a line in src/cast.ts. A letter that is
missing shows in a font of the visitor's system until then. Without a folder it gets the originals from
Google Fonts. All are under the SIL Open Font License, see OFL.txt."""

import json
import re
import sys
from io import BytesIO
from pathlib import Path
from urllib.request import urlopen

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.ttLib.tables._g_l_y_f import Glyph, GlyphComponent
from fontTools.ttLib.tables.TupleVariation import TupleVariation
from fontTools.varLib.instancer import instantiateVariableFont

HERE = Path(__file__).resolve().parent
SITE = HERE.parent
SOURCE = "https://raw.githubusercontent.com/google/fonts/ba5b6e57f9ba58c967fbe54dafb5eaa12fcc77c9/ofl/"
# The Latin letters of all languages of the site, and the punctuation of the others.
LATIN = {chr(c) for c in [*range(0x20, 0x7F), *range(0xA0, 0x180), *range(0x2010, 0x2027), 0x202F, 0x2030, 0x2039, 0x203A, 0x20AC, 0x2192]}


def words(value):
    return "".join(map(words, value.values())) if isinstance(value, dict) else value


def texts(locale):
    file = SITE / "locales" / f"{locale}.json"
    return words(json.loads(file.read_text(encoding="utf-8"))) if file.exists() else ""


cast = (SITE / "src" / "cast.ts").read_text(encoding="utf-8")


def turkish(font):
    """Fredoka has no ş, ğ and İ, only what they are made of. Put them together, in every weight and width.
    A sign sits on its letter as it does on one that the font has: ç, ö and Ö."""
    made = {"ş": ("s", "uni0327", "ccedilla", "c"), "Ş": ("S", "uni0327", "Ccedilla", "C"),
            "ğ": ("g", "uni0306", "odieresis", "o"), "Ğ": ("G", "uni0306", "Odieresis", "O"), "İ": ("I", "uni0307", "Odieresis", "O")}
    ends = {(w, d): instantiateVariableFont(TTFont(BytesIO(font.data)), {"wght": 300 + 400 * w, "wdth": 100 + 25 * d}) for w in (0, 1) for d in (-1, 0, 1)}
    # The width comes from the points of each letter. The other table for it doesn't know the new ones.
    del font["HVAR"]
    font.ensureDecompiled()  # all of it, before there are more letters than it was saved with
    glyphs, order = font["glyf"], list(font.getGlyphOrder())

    def middle(end, name):
        glyph = end["glyf"][name]
        glyph.recalcBounds(end["glyf"])
        return (glyph.xMin + glyph.xMax) / 2

    for letter, (base, sign, like, bare) in made.items():
        name = f"uni{ord(letter):04X}"
        spots, widths = {}, {}
        for at, end in ends.items():
            old = end["glyf"][like].components[1]
            shift = old.x - (middle(end, bare) - middle(end, old.glyphName))
            spots[at] = (round(middle(end, base) - middle(end, sign) + shift), old.y)
            widths[at] = end["hmtx"][base][0]
        glyph = Glyph()
        glyph.numberOfContours = -1
        glyph.components = []
        for part, (x, y) in ((base, (0, 0)), (sign, spots[0, 0])):
            piece = GlyphComponent()
            piece.glyphName, piece.x, piece.y, piece.flags = part, x, y, 0x204 if part == base else 0x4
            glyph.components.append(piece)
        glyphs[name] = glyph
        font["hmtx"][name] = (widths[0, 0], font["hmtx"][base][1])

        def change(value):
            """How far a number moves toward each end of the two axes, as the font stores it."""
            rest, bold = value(0, 0), value(1, 0) - value(0, 0)
            yield {"wght": (0, 1, 1)}, bold
            for d, axis in ((-1, (-1, -1, 0)), (1, (0, 1, 1))):
                yield {"wdth": axis}, value(0, d) - rest
                yield {"wght": (0, 1, 1), "wdth": axis}, value(1, d) - value(0, d) - bold

        moves = zip(change(lambda *at: spots[at][0]), change(lambda *at: spots[at][1]), change(lambda *at: widths[at]))
        font["gvar"].variations[name] = [
            TupleVariation({tag: tuple(map(float, span)) for tag, span in axes.items()}, [(0, 0), (x, y), (0, 0), (wide, 0), (0, 0), (0, 0)])
            for (axes, x), (_, y), (_, wide) in moves
        ]
        for table in font["cmap"].tables:
            if table.isUnicode():
                table.cmap[ord(letter)] = name
    font.setGlyphOrder(list(dict.fromkeys([*order, *font.getGlyphOrder()])))
    glyphs.glyphOrder = font.getGlyphOrder()


def center(font):
    """Dela's signs for text from the top down, such as the comma, are as wide as on a line. A browser puts them
    into the middle of the column by that width, which moves them out of it. So they get the width of a column."""
    for feature in font["GSUB"].table.FeatureList.FeatureRecord:
        if feature.FeatureTag == "vert":
            for index in feature.Feature.LookupListIndex:
                for table in font["GSUB"].table.LookupList.Lookup[index].SubTable:
                    for name in getattr(table, "ExtSubTable", table).mapping.values():
                        font["hmtx"][name] = (font["head"].unitsPerEm, font["hmtx"][name][1])


def person(language):
    """What this person writes and hears, and the name."""
    return re.search(rf"language: '{language}',(.*?)\n  }},", cast, re.S)[1]


# File, where it is, its letters, and the weight to keep of a font that has many.
FONTS = [
    ("fredoka", "fredoka/Fredoka%5Bwdth,wght%5D.ttf", LATIN, None),
    ("dela", "delagothicone/DelaGothicOne-Regular.ttf", person("ja"), None),
    ("bagel", "bagelfatone/BagelFatOne-Regular.ttf", person("ko"), None),
    ("huangyou", "zcoolqingkehuangyou/ZCOOLQingKeHuangYou-Regular.ttf", person("zh-Hans"), None),
    ("mplus", "mplusrounded1c/MPLUSRounded1c-ExtraBold.ttf", texts("ja") + person("ja"), None),
    ("jua", "jua/Jua-Regular.ttf", texts("ko") + person("ko"), None),
    ("notosc", "notosanssc/NotoSansSC%5Bwght%5D.ttf", texts("zh-Hans") + person("zh-Hans"), {"wght": 800}),
]
owners = []
for name, path, letters, axes in FONTS:
    data = (Path(sys.argv[1]) / f"{name}.ttf").read_bytes() if len(sys.argv) > 1 else urlopen(SOURCE + path).read()
    font = TTFont(BytesIO(data))
    if name == "dela":
        center(font)
    if name == "fredoka":
        font.data = data
        turkish(font)
        # Through a file once, so that every table knows of the new letters.
        whole = BytesIO()
        font.save(whole)
        font = TTFont(BytesIO(whole.getvalue()))
    owners.append(f"{font['name'].getDebugName(4)}: {font['name'].getDebugName(0)}")
    options = subset.Options(flavor="woff2", layout_features=["*"], name_IDs=[0, 1, 2, 13, 14], notdef_outline=True)
    cutter = subset.Subsetter(options)
    cutter.populate(text="".join(sorted(set(letters) - {"\n"})))
    cutter.subset(font)
    if axes:
        font = instantiateVariableFont(font, axes)
    font.flavor = "woff2"
    out = HERE / f"{name}.woff2"
    font.save(out)
    print(f"{name}: {len(font.getBestCmap())} letters, {out.stat().st_size / 1024:.0f} KB")

licence = HERE / "OFL.txt"
body = licence.read_text(encoding="utf-8").split("-----------", 1)[1] if licence.exists() else ""
licence.write_text("These fonts are cut down to the letters that the site uses.\n\n" + "\n".join(owners) + "\n\nThis Font Software is licensed under the SIL Open Font License, Version 1.1.\n\n-----------" + body, encoding="utf-8", newline="\n")
