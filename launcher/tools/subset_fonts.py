# Makes csr's bundled font and icon files (assets/fonts, assets/icons) from the
# official downloads, so anyone can check or redo them:
#
#   Inter 4.1            https://github.com/rsms/inter/releases/download/v4.1/Inter-4.1.zip
#                        sha256 9883fdd4a49d4fb66bd8177ba6625ef9a64aa45899767dde3d36aa425756b11e
#                        (extras/ttf/Inter-{Regular,Medium,SemiBold,Bold}.ttf, LICENSE.txt)
#   JetBrains Mono 2.304 https://github.com/JetBrains/JetBrainsMono/releases/download/v2.304/JetBrainsMono-2.304.zip
#                        sha256 6f6376c6ed2960ea8a963cd7387ec9d76e3f629125bc33d1fdcd7eb7012f7bbf
#                        (fonts/ttf/JetBrainsMono-Regular.ttf, OFL.txt)
#   Space Grotesk 2.0.0  https://github.com/floriankarsten/space-grotesk/releases/download/2.0.0/SpaceGrotesk-2.0.0.zip
#                        sha256 53b415577d4139248555300710bea0d268c7a5be67b93de53b716a9736cabffd
#                        (ttf/SpaceGrotesk[wght].ttf, OFL.txt)
#   Material Symbols     https://github.com/google/material-design-icons (master, variablefont/)
#     Rounded            MaterialSymbolsRounded[FILL,GRAD,opsz,wght].ttf
#                        sha256 7e74e36533ccee12c2b81e75bfcf3ccf123d3bb7e7e46d65d94445f23db0c97c
#                        and its .codepoints file, LICENSE (Apache-2.0)
#
# What it does: the text faces are cut to Latin (Basic, Latin-1, Extended-A, common
# punctuation) with their tabular digits made the default ("tnum" frozen into the
# character map for 0-9 only: egui applies no OpenType features on request, and csr wants every
# number tabular); Space Grotesk is fixed at weight 600; the icons are cut to the
# glyphs csr draws (assets/icons/material-symbols/icons.txt) and fixed at FILL 0 and
# 1, weight 400, optical size 24. Needs fontTools (pip install fonttools).
#
# usage: py -3 -I subset_fonts.py <extracted dir> <out dir> <codepoints file> <icons ttf> <icon,names>
#   <extracted dir> holds inter/, jbm/ and sg/ as unpacked from the zips above.
import sys, os
from fontTools.ttLib import TTFont
from fontTools import subset
from fontTools.varLib import instancer

src, out, cpfile, msr, names = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4], sys.argv[5].split(",")
os.makedirs(out, exist_ok=True)

TEXT = list(range(0x20, 0x7F)) + list(range(0xA0, 0x180)) + list(range(0x2010, 0x2028)) + \
    list(range(0x2030, 0x203B)) + [0x2009, 0x202F, 0x20AC, 0x2122, 0x2190, 0x2191, 0x2192, 0x2193,
                                   0x2212, 0x2264, 0x2265, 0x2248, 0x00D7]


DIGITS = set(range(0x30, 0x3A))


def freeze(font, feature, only=DIGITS):
    """Points the cmap of the characters in `only` at the glyphs `feature`
    substitutes (single substitutions only). Only the digits: Inter's "tnum"
    also covers the space and punctuation, whose tabular forms would change
    the spacing of ordinary text."""
    if "GSUB" not in font:
        return 0
    gsub = font["GSUB"].table
    idx = set()
    for fr in gsub.FeatureList.FeatureRecord:
        if fr.FeatureTag == feature:
            idx.update(fr.Feature.LookupListIndex)
    mapping = {}
    for i in sorted(idx):
        lk = gsub.LookupList.Lookup[i]
        for st in lk.SubTable:
            if lk.LookupType == 7:
                st = st.ExtSubTable
            if hasattr(st, "mapping"):
                mapping.update(st.mapping)
    n = 0
    for t in font["cmap"].tables:
        for cp, g in list(t.cmap.items()):
            if cp in only and g in mapping:
                t.cmap[cp] = mapping[g]
                n += 1
    return n


def do_subset(font, unicodes, features):
    o = subset.Options()
    o.layout_features = features
    o.name_IDs = ["*"]
    o.name_languages = ["*"]
    o.notdef_outline = True
    o.glyph_names = False
    o.hinting = True
    s = subset.Subsetter(o)
    s.populate(unicodes=unicodes)
    s.subset(font)


def text_face(path, name, tnum=True):
    f = TTFont(path)
    n = freeze(f, "tnum") if tnum else 0
    do_subset(f, TEXT, ["kern", "liga", "calt", "ccmp", "locl", "mark", "mkmk"])
    dst = os.path.join(out, name)
    f.save(dst)
    w = [f["hmtx"][f.getBestCmap()[ord(c)]][0] for c in "0123456789"]
    print(name, os.path.getsize(dst), "tnum frozen:", n, "digit widths:", sorted(set(w)))


inter = os.path.join(src, "inter", "extras", "ttf")
for w in ["Regular", "Medium", "SemiBold", "Bold"]:
    text_face(os.path.join(inter, f"Inter-{w}.ttf"), f"Inter-{w}.ttf")
jbm = os.path.join(src, "jbm", "fonts", "ttf")
text_face(os.path.join(jbm, "JetBrainsMono-Regular.ttf"), "JetBrainsMono-Regular.ttf", tnum=False)

sg = TTFont(os.path.join(src, "sg", "SpaceGrotesk-2.0.0", "ttf", "SpaceGrotesk[wght].ttf"))
sg = instancer.instantiateVariableFont(sg, {"wght": 600})
freeze(sg, "tnum")
do_subset(sg, list(range(0x20, 0x7F)) + [0xB7, 0x2013, 0x2026], ["kern"])
sg.save(os.path.join(out, "SpaceGrotesk-SemiBold.ttf"))
print("SpaceGrotesk-SemiBold.ttf", os.path.getsize(os.path.join(out, "SpaceGrotesk-SemiBold.ttf")))

cps = {}
for line in open(cpfile, encoding="utf-8"):
    k, v = line.split()
    cps.setdefault(k, int(v, 16))
uni = [cps[n] for n in names]
for fill, name in [(0, "MaterialSymbolsRounded-csr.ttf"), (1, "MaterialSymbolsRounded-csr-filled.ttf")]:
    f = TTFont(msr)
    do_subset(f, uni, [])
    f = instancer.instantiateVariableFont(f, {"FILL": fill, "GRAD": 0, "opsz": 24, "wght": 400})
    f.save(os.path.join(out, name))
    print(name, os.path.getsize(os.path.join(out, name)), len(uni), "icons")
with open(os.path.join(out, "icons.txt"), "w") as fh:
    for n in names:
        fh.write(f"{n} {cps[n]:04x}\n")
