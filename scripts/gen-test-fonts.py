#!/usr/bin/env python3
"""Writes the fonts the `@font-face` tests use: the probe's into bench/harness/fonts (a font is a file of the app
that uses it), Chrome's stand-ins (NucSlot-*) into conformance/css/fonts.

    .tools/fonttools/bin/python scripts/gen-test-fonts.py

The faces differ in ADVANCE WIDTH, so the measured width of a text says which face (and which value of a variable
axis) drew it, the same in Chrome, on iOS and on Android, with no pixels compared. Every glyph is a rectangle;
1000 units per em; ascent 800, descent 200, no line gap, so a line is exactly 1em high. A glyph spans the line from
the descent to the ascent: the font's bounding box is then its line box, which Android's text reads for a line's
top and bottom.

| File                     | Glyphs                 | Advance, units                              |
|--------------------------|------------------------|---------------------------------------------|
| NucTest-Regular.ttf      | A-Z a-z 0-9 space      | 500                                         |
| NucTest-Bold.ttf         | the same               | 600 (weight 700)                            |
| NucTest-Italic.ttf       | the same               | 550 (italic)                                |
| NucTest-Condensed.ttf    | the same               | 400 (width 75%)                             |
| NucTest-Variable.ttf     | the same               | 400 + wght / 2 for wght 100-900 (450-850)   |
| NucTest-Features.otf     | the same               | 500; with `ss01` the letter `a` is 900 (TrueType outlines under the `.otf` name) |
| NucIcons.ttf             | U+E001, U+E002         | 1000, 800; no letters                       |
| NucSlot-0.ttf … -3.ttf   | A-Z a-z 0-9 space      | 300, 500, 700, 900: stand-ins for the faces of a matching case (conformance/css/fonts.ts) |

It also writes showcase/src/docs/fonts/Shapes.ttf, the icon font of the showcase's Fonts page: four shapes (plus,
play, pause, stop) at U+E001-E004, drawn here.

The files are made by this script alone (no outside font is read), so they are this repository's own and under its
licence. Needs fontTools (`pip install fonttools` into a virtual environment; the project's is .tools/fonttools).
The output is deterministic: running it again changes no byte.
"""
import os

from fontTools.designspaceLib import AxisDescriptor, DesignSpaceDocument, SourceDescriptor
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools import varLib

UPM, ASCENT, DESCENT = 1000, 800, 200
LETTERS = [chr(c) for c in range(ord("A"), ord("Z") + 1)] + [chr(c) for c in range(ord("a"), ord("z") + 1)]
DIGITS = [str(d) for d in range(10)]
# A fixed time for the tables that carry one: the same bytes on every run.
os.environ["SOURCE_DATE_EPOCH"] = "1764547200"


def box(advance):
    pen = TTGlyphPen(None)
    if advance > 100:
        pen.moveTo((50, -DESCENT))
        pen.lineTo((50, ASCENT))
        pen.lineTo((advance - 50, ASCENT))
        pen.lineTo((advance - 50, -DESCENT))
        pen.closePath()
    return pen.glyph()


def build(family, style, chars, advance, weight=400, italic=False, width_class=5, extra=None, features=None):
    """A static font: `chars` maps a character to its glyph name; `advance` a glyph name to its width (or one width)."""
    names = [".notdef"] + list(dict.fromkeys(chars.values())) + list((extra or {}).keys())
    widths = {n: (advance if isinstance(advance, int) else advance.get(n, 500)) for n in names}
    widths.update(extra or {})
    fb = FontBuilder(UPM, isTTF=True)
    fb.setupGlyphOrder(names)
    fb.setupCharacterMap({ord(c): g for c, g in chars.items()})
    fb.setupGlyf({n: box(0 if n == "space" else widths[n]) for n in names})
    fb.setupHorizontalMetrics({n: (widths[n], 50) for n in names})
    fb.setupHorizontalHeader(ascent=ASCENT, descent=-DESCENT, lineGap=0)
    ps = f"{family}-{style}".replace(" ", "")
    fb.setupNameTable({"familyName": family, "styleName": style, "uniqueFontIdentifier": f"nucss:{ps}", "fullName": f"{family} {style}", "psName": ps, "version": "Version 1.000"})
    selection = (0x01 if italic else 0) | (0x20 if weight >= 700 else 0) or 0x40
    fb.setupOS2(
        version=4, sTypoAscender=ASCENT, sTypoDescender=-DESCENT, sTypoLineGap=0, usWinAscent=ASCENT, usWinDescent=DESCENT,
        usWeightClass=weight, usWidthClass=width_class, fsSelection=selection | 0x80, sxHeight=700, sCapHeight=700,
    )
    fb.setupPost(italicAngle=-12 if italic else 0)
    fb.setupHead(macStyle=(0x01 if weight >= 700 else 0) | (0x02 if italic else 0))
    if features:
        fb.addOpenTypeFeatures(features)
    return fb.font


def shapes_font():
    """The showcase's icon font: plus, play, pause, stop at U+E001-E004, each 1000 wide in a 1000 em."""
    def glyph(contours):
        pen = TTGlyphPen(None)
        for points in contours:
            pen.moveTo(points[0])
            for point in points[1:]:
                pen.lineTo(point)
            pen.closePath()
        return pen.glyph()

    def rect(x0, y0, x1, y1):
        return [(x0, y0), (x0, y1), (x1, y1), (x1, y0)]

    glyphs = {
        ".notdef": glyph([]),
        "plus": glyph([[(420, -50), (420, 220), (150, 220), (150, 380), (420, 380), (420, 650), (580, 650), (580, 380), (850, 380), (850, 220), (580, 220), (580, -50)]]),
        "play": glyph([[(230, -60), (230, 660), (850, 300)]]),
        "pause": glyph([rect(220, -50, 420, 650), rect(580, -50, 780, 650)]),
        "stop": glyph([rect(180, -50, 820, 590)]),
    }
    fb = FontBuilder(UPM, isTTF=True)
    fb.setupGlyphOrder(list(glyphs))
    fb.setupCharacterMap({0xE001: "plus", 0xE002: "play", 0xE003: "pause", 0xE004: "stop"})
    fb.setupGlyf(glyphs)
    fb.setupHorizontalMetrics({name: (1000, 0) for name in glyphs})
    fb.setupHorizontalHeader(ascent=ASCENT, descent=-DESCENT, lineGap=0)
    fb.setupNameTable({"familyName": "Shapes", "styleName": "Regular", "uniqueFontIdentifier": "nucss:Shapes-Regular", "fullName": "Shapes Regular", "psName": "Shapes-Regular", "version": "Version 1.000"})
    fb.setupOS2(version=4, sTypoAscender=ASCENT, sTypoDescender=-DESCENT, sTypoLineGap=0, usWinAscent=ASCENT, usWinDescent=DESCENT, usWeightClass=400, fsSelection=0xC0)
    fb.setupPost()
    return fb.font


def text_chars():
    chars = {c: f"u{ord(c):04X}" for c in LETTERS + DIGITS}
    chars[" "] = "space"
    return chars


def main(probe, slots, showcase):
    os.makedirs(probe, exist_ok=True)
    os.makedirs(slots, exist_ok=True)
    os.makedirs(showcase, exist_ok=True)
    shapes = os.path.join(showcase, "Shapes.ttf")
    shapes_font().save(shapes)
    print(f"Shapes.ttf: {os.path.getsize(shapes)} bytes")
    chars = text_chars()
    made = {
        "NucTest-Regular.ttf": build("NucTest", "Regular", chars, 500),
        "NucTest-Bold.ttf": build("NucTest", "Bold", chars, 600, weight=700),
        "NucTest-Italic.ttf": build("NucTest", "Italic", chars, 550, italic=True),
        "NucTest-Condensed.ttf": build("NucTest", "Condensed", chars, 400, width_class=3),
        "NucTest-Features.otf": build(
            "NucTest Features", "Regular", chars, 500, extra={"a.ss01": 900},
            features="languagesystem DFLT dflt; languagesystem latn dflt; feature ss01 { sub u0061 by a.ss01; } ss01;",
        ),
        "NucIcons.ttf": build("NucIcons", "Regular", {"": "icon1", "": "icon2"}, {"icon1": 1000, "icon2": 800}),
    }
    for slot, advance in enumerate((300, 500, 700, 900)):
        made[f"NucSlot-{slot}.ttf"] = build(f"NucSlot{slot}", "Regular", chars, advance)
    # The variable face: two masters, wght 100 (advance 450) and 900 (advance 850), interpolated.
    doc = DesignSpaceDocument()
    axis = AxisDescriptor()
    axis.name, axis.tag, axis.minimum, axis.default, axis.maximum = "Weight", "wght", 100, 100, 900
    doc.addAxis(axis)
    for weight, advance in ((100, 450), (900, 850)):
        source = SourceDescriptor()
        source.font = build("NucTest Variable", "Regular", chars, advance, weight=weight)
        source.location = {"Weight": weight}
        doc.addSource(source)
    made["NucTest-Variable.ttf"], _, _ = varLib.build(doc)
    for name, font in sorted(made.items()):
        path = os.path.join(slots if name.startswith("NucSlot") else probe, name)
        font.save(path)
        print(f"{name}: {os.path.getsize(path)} bytes")


if __name__ == "__main__":
    root = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
    main(
        os.path.join(root, "bench", "harness", "fonts"),
        os.path.join(root, "conformance", "css", "fonts"),
        os.path.join(root, "showcase", "src", "docs", "fonts"),
    )
