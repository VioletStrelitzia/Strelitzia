"""Create the UI fallback from Violet's embedded OFL font using fontTools."""
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont

base = Path(__file__).resolve().parent.parent
fonts = base / "assets/fonts"
source = fonts / "VioletSansSC-Regular.otf"
font = TTFont(source, recalcTimestamp=False)
# GPUI rejects even fallback families without an 'm' for width measurement.
# ASCII is always shaped by the primary face. Only the label glyphs are
# selected from this subset, leaving punctuation and document fonts alone.
cmap = font.getBestCmap()
labels = {ord(c) for f in (base / "crates/violet-app/src").rglob("*.rs")
          for c in f.read_text(encoding="utf-8") if 0x4e00 <= ord(c) <= 0x9fff}
labels.update(map(ord, "m "))
options = subset.Options()
options.name_IDs = ["*"]
options.name_languages = ["*"]
options.hinting = True
builder = subset.Subsetter(options=options)
builder.populate(unicodes=labels & cmap.keys())
builder.subset(font)
family = "Violet UI SC"
ps_name = "VioletUISC-Regular"
for name in font["name"].names:
    value = {1:family, 3:ps_name, 4:family+" Regular", 6:ps_name, 16:family}.get(name.nameID)
    if value:
        name.string = value.encode(name.getEncoding())
cff = font["CFF "].cff
cff.fontNames = [ps_name]
top = cff.topDictIndex[0]
top.FamilyName = family
top.FullName = family + " Regular"
out = fonts / "VioletUISC-Regular.otf"
font.save(out)
check = TTFont(out)
assert set(check.getBestCmap()) == labels & cmap.keys()
assert ord("m") in check.getBestCmap()
print(out.name, len(check.getBestCmap()), "glyphs,", out.stat().st_size, "bytes")
