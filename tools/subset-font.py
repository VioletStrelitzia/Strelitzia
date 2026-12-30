"""Rebuild the embedded face from Debian's fonts-noto-cjk (FontTools 4.60.1)."""

from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont


out = Path(__file__).resolve().parents[1] / 'assets/fonts'
out.mkdir(exist_ok=True)
source = Path('/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc')
font = TTFont(source, fontNumber=2, recalcTimestamp=False)
names = font['name']
assert names.getDebugName(1) == 'Noto Sans CJK SC'
assert names.getDebugName(5).startswith('Version 2.004;')
copyright_notice = names.getDebugName(0)

# Keep the SC outlines, including extension and compatibility ideographs. Other
# regions' alternate forms and Hangul syllables remain system fallbacks.
options = subset.Options()
options.name_IDs = ['*']
options.layout_features = ['kern', 'liga', 'mark', 'mkmk', 'ccmp']
options.drop_tables += ['BASE', 'vhea', 'vmtx', 'VORG']
subsetter = subset.Subsetter(options=options)
required = {cp for cp in font.getBestCmap() if not 0xac00 <= cp <= 0xd7a3}
subsetter.populate(unicodes=required)
subsetter.subset(font)
family = 'Violet Sans SC'
ps_name = 'VioletSansSC-Regular'
for record in names.names:
    if record.nameID in (1, 3, 4, 6, 16):
        value = {3: '2.004;Violet;' + ps_name, 6: ps_name}.get(record.nameID, family)
        record.string = value.encode(record.getEncoding())
cff = font['CFF '].cff
cff.fontNames[0] = ps_name
cff.topDictIndex[0].FamilyName = family
cff.topDictIndex[0].FullName = family

dest = out / (ps_name + '.otf')
font.save(dest)
actual = TTFont(dest)
assert required == set(actual.getBestCmap()) and actual['name'].getDebugName(1) == family
print(dest, dest.stat().st_size, 'bytes;', len(required), 'codepoints')

notice = Path('/usr/share/doc/fonts-noto-cjk/copyright').read_text()
license_text = notice.split('\nLicense: SIL-1.1\n')[-1].split('\n\n')[0]
assert 'SIL OPEN FONT LICENSE' in license_text and 'OTHER DEALINGS IN THE FONT SOFTWARE.' in license_text
lines = ['' if line == ' .' else line.removeprefix(' ') for line in license_text.splitlines()]
(out / 'OFL.txt').write_text('Noto Sans CJK SC 2.004, subset for Violet (Violet Sans SC)\n'
                             + copyright_notice + '\nCopyright 2010-2012 Google Corporation\n\n'
                             + '\n'.join(lines) + '\n')
