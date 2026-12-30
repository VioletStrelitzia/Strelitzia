"""Compile the 24-unit Strelitzia UI drawings. Only artwork changes require Inkscape and FontTools."""

import argparse
from io import BytesIO
import os
from pathlib import Path
import re
import subprocess
import tempfile
from xml.etree import ElementTree

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.areaPen import AreaPen
from fontTools.pens.cu2quPen import Cu2QuPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.svgLib.path import parse_path
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "assets/brand/controls.svg"
BINARY = SOURCE.with_name("StrelitziaSymbols.ttf")
MAPPING = ROOT / "crates/violet-app/src/icons.rs"
FAMILY = "Strelitzia Symbols"
SVG = "{http://www.w3.org/2000/svg}"
UNITS = 1200
SCALE = UNITS // 24
FIRST = 0xE800


def outlines():
    """Ignore sheet placement, retaining each symbol's own origin and optical bearings."""
    groups = ElementTree.parse(SOURCE).getroot().findall(SVG + "g")
    names = [group.get("id", "") for group in groups]
    if len(names) != len(set(names)) or not all(re.fullmatch("[A-Z][a-zA-Z0-9]*", n) for n in names):
        raise ValueError("Expected unique Rust identifiers on the icon groups")
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp) / "outlines.svg"
        subprocess.run(
            ["inkscape", SOURCE, "--actions=select-all:no-groups;object-stroke-to-path",
             "--export-plain-svg", "-o", out],
            env=dict(os.environ, INKSCAPE_PROFILE_DIR=tmp, XDG_CACHE_HOME=tmp),
            check=True,
        )
        expanded = ElementTree.parse(out).getroot().findall(SVG + "g")
    if not names or names != [g.get("id") for g in expanded]:
        raise ValueError("Inkscape changed the icon groups")
    return expanded


def glyph(group):
    pen = TTGlyphPen(None)
    for path in group:
        if path.tag != SVG + "path" or "transform" in path.attrib:
            raise ValueError(f"Use paths in local coordinates for {group.get('id')}")
        d = path.attrib["d"]
        area = AreaPen()
        parse_path(d, area)
        # Convert all exterior contours to clockwise in the font's y-up system.
        # Reversing a whole path preserves the relative winding of its counters.
        curves = Cu2QuPen(pen, max_err=0.8, reverse_direction=area.value < 0)
        parse_path(d, TransformPen(curves, (SCALE, 0, 0, -SCALE, 0, UNITS)))
    result = pen.glyph()
    result.recalcBounds(None)
    if (
        not result.numberOfContours
        or min(result.xMin, result.yMin) < 0
        or max(result.xMax, result.yMax) > UNITS
    ):
        raise ValueError(f"Empty or clipped symbol {group.get('id')}")
    return result


def make_font(groups):
    # GPUI measures 'm' before admitting a primary face on Linux. Keep a real
    # em-wide metric glyph separate from the private-use command mapping.
    metric = TTGlyphPen(None)
    parse_path(
        "M2 18V6H4V7.5Q8.4 3.5 12 8Q20 2 22 10V18H20V10"
        "Q19 5 13 10V18H11V10Q9 5 4 10V18Z",
        TransformPen(metric, (SCALE, 0, 0, -SCALE, 0, UNITS)),
    )
    glyphs = {".notdef": TTGlyphPen(None).glyph(), "space": TTGlyphPen(None).glyph(),
              "m": metric.glyph()}
    cmap = {}
    for code, group in enumerate(groups, FIRST):
        name = group.attrib["id"]
        cmap[code] = name
        glyphs[name] = glyph(group)
    fb = FontBuilder(UNITS, isTTF=True)
    fb.setupGlyphOrder(list(glyphs))
    characters = {ord(" "): "space", ord("m"): "m", **cmap}
    fb.setupCharacterMap(characters)
    fb.setupGlyf(glyphs)
    fb.setupHorizontalMetrics({name: (UNITS, g.xMin) for name, g in glyphs.items()})
    fb.setupHorizontalHeader(ascent=UNITS, descent=0)
    fb.setupNameTable({
        "familyName": FAMILY, "styleName": "Regular", "fullName": FAMILY,
        "psName": "StrelitziaSymbols-Regular", "uniqueFontIdentifier": FAMILY + " 1.0",
        "version": "Version 1.0",
    })
    fb.setupOS2(sTypoAscender=UNITS, sTypoDescender=0, usWinAscent=UNITS, usWinDescent=0)
    fb.setupPost()
    fb.font["head"].created = fb.font["head"].modified = 3881433600
    fb.font.recalcTimestamp = False
    buf = BytesIO()
    fb.save(buf)
    if TTFont(buf).getBestCmap() != characters:
        raise ValueError("Invalid symbol map")
    return buf.getvalue(), cmap


def make_rust(cmap):
    head = f'''//! Generated from assets/brand/controls.svg by tools/compile-icons.py.
pub const FAMILY: &str = "{FAMILY}";
pub const FONT: &[u8] = include_bytes!("../../../assets/brand/{BINARY.name}");

macro_rules! symbols {{
    ($($name:ident => $code:literal,)*) => {{
        #[derive(Clone, Copy, PartialEq, Eq)]
        pub enum Icon {{ $($name,)* }}

        impl Icon {{
            pub const fn glyph(self) -> &'static str {{
                match self {{ $(Self::$name => $code,)* }}
            }}
        }}
    }};
}}

symbols! {{
'''
    rows = (f'    {name} => "\\u{{{code:x}}}",\n' for code, name in cmap.items())
    return (head + "".join(rows) + "}\n").encode()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Verify the committed font and mapping")
    args = parser.parse_args()
    font, cmap = make_font(outlines())
    for file, payload in ((BINARY, font), (MAPPING, make_rust(cmap))):
        if not file.is_file() or file.read_bytes() != payload:
            if args.check:
                raise ValueError(f"Stale icon asset {file.name}")
            file.write_bytes(payload)
    print(f"{len(cmap)} interface symbols in {len(font)} bytes")


if __name__ == "__main__":
    main()
