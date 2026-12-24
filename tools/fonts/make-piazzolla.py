#!/usr/bin/env python3
"""Makes the Piazzolla files the apps ship, from the project's own release. Anyone can repeat it.

    python3 -m venv /tmp/v && /tmp/v/bin/pip install fonttools==4.60.2
    /tmp/v/bin/python tools/fonts/make-piazzolla.py [Piazzolla.zip]

Without an argument it downloads the release (7.5 MB). The download is checked against the sha256 below.
Each file is the variable font held still at one weight and at optical size 14 (the size the apps set most
text at), cut down to the characters in KEEP. The same input and fonttools version give the same bytes.
The licence (SIL Open Font License 1.1, no Reserved Font Name) is copied beside each set.
"""
import hashlib
import io
import pathlib
import sys
import urllib.request
import zipfile

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

URL = "https://github.com/huertatipografica/piazzolla/releases/download/v2.005/Piazzolla.zip"
SHA256 = "a45561a595c9511f380548e3f7e35e1a6c5cb79d2c9939803161c5d95d5b0cd9"
MEMBER = "Piazzolla/variable/ttf/Piazzolla[opsz,wght].ttf"
OPSZ = 14
WEIGHTS = {"Regular": 400, "SemiBold": 600}
# Latin with every extension, combining marks, Greek and Cyrillic (drive, network and language names),
# punctuation, currency, letterlike signs, arrows, maths and shapes.
KEEP = [(0x20, 0x7E), (0xA0, 0x24F), (0x250, 0x36F), (0x370, 0x4FF), (0x1E00, 0x1EFF), (0x2000, 0x206F),
        (0x20A0, 0x20CF), (0x2100, 0x214F), (0x2190, 0x22FF), (0x25A0, 0x25FF), (0xFB00, 0xFB04), (0xFEFF, 0xFEFF),
        (0xFFFD, 0xFFFD)]

ROOT = pathlib.Path(__file__).resolve().parents[2]
TARGETS = [
    ROOT / "installers/linux/fonts",  # the graphical installer builds these in as well
    ROOT / "installers/macos/Sources/AnathemaUI/Resources/Fonts",  # the companion app uses this folder too
    ROOT / "installers/windows/App/Assets/Fonts",
]


def rename(font, style):
    """Gives the cut the names Windows, macOS and fontconfig look for."""
    name = font["name"]
    for n in (1, 2, 3, 4, 6, 16, 17, 25):
        name.removeNames(nameID=n)
    regular = style == "Regular"
    for n, text in [
        (1, "Piazzolla" if regular else f"Piazzolla {style}"),
        (2, "Regular"),
        (3, f"Piazzolla-{style}; Anathema cut of 2.005"),
        (4, "Piazzolla" if regular else f"Piazzolla {style}"),
        (6, f"Piazzolla-{style}"),
    ] + ([] if regular else [(16, "Piazzolla"), (17, style)]):
        name.setName(text, n, 3, 1, 0x409)


def cut(source, style, weight):
    font = TTFont(io.BytesIO(source), recalcTimestamp=False)
    font = instancer.instantiateVariableFont(font, {"wght": weight, "opsz": OPSZ})
    options = subset.Options()
    options.layout_features = ["*"]
    options.name_IDs = ["*"]
    options.notdef_outline = True
    options.recalc_timestamp = False
    s = subset.Subsetter(options)
    s.populate(unicodes=[c for first, last in KEEP for c in range(first, last + 1)])
    s.subset(font)
    font["OS/2"].usWeightClass = weight
    rename(font, style)
    out = io.BytesIO()
    font.save(out)
    return out.getvalue()


def main():
    data = pathlib.Path(sys.argv[1]).read_bytes() if len(sys.argv) > 1 else urllib.request.urlopen(URL).read()
    got = hashlib.sha256(data).hexdigest()
    if got != SHA256:
        sys.exit(f"sha256 mismatch for the release: got {got}, want {SHA256}")
    release = zipfile.ZipFile(io.BytesIO(data))
    source = release.read(MEMBER)
    licence = release.read("Piazzolla/OFL.txt").replace(b"\r\n", b"\n")
    files = {f"Piazzolla-{style}.ttf": cut(source, style, w) for style, w in WEIGHTS.items()}
    for folder in TARGETS:
        for file, body in files.items():
            (folder / file).write_bytes(body)
        (folder / "OFL-piazzolla.txt").write_bytes(licence)
    for file, body in files.items():
        print(hashlib.sha256(body).hexdigest(), file, len(body))


if __name__ == "__main__":
    main()
