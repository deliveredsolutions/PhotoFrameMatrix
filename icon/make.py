#!/usr/bin/env python3
"""Makes the Windows icon and the front of the Android icon from icon.svg. Needs rsvg-convert and Pillow. Only to be run when the drawing changes."""
import io, os, re, struct, subprocess
from PIL import Image
here = os.path.dirname(os.path.abspath(__file__)); svg = open(here + "/icon.svg").read()

def draw(s, n):
    s = s.replace('width="512" height="512"', f'width="{n * 4}" height="{n * 4}"')
    return Image.open(io.BytesIO(subprocess.run(["rsvg-convert"], input=s.encode(), stdout=subprocess.PIPE, check=True).stdout)).convert("RGBA").resize((n, n), Image.LANCZOS)

# Android: only the frames, on the whole field, a little smaller so that no phone's outline cuts them.
s = re.sub(r'<rect id="back".*?/>', "", svg).replace('viewBox="18 18 72 72"', 'viewBox="0 0 108 108"').replace('<g id="frames">', '<g id="frames" transform="translate(54 54) scale(.94) translate(-54 -53)">')
draw(s, 432).save(here + "/../android/app/src/main/res/drawable-xxxhdpi/icon_front.png", optimize=True)

files = []
for n in (16, 20, 24, 32, 40, 48, 64, 128, 256):
    s = svg
    if n <= 32: # Less room around the frames, so that those are as large as possible.
        s = s.replace('viewBox="18 18 72 72"', 'viewBox="24 22 60 60"').replace('id="back" x="18" y="18" width="72" height="72" rx="17"', 'id="back" x="24" y="22" width="60" height="60" rx="12"')
    i = draw(s, n); b = io.BytesIO()
    if n == 256: i.save(b, "PNG")
    else: # The older format, which every part of Windows can read.
        o = io.BytesIO(); i.save(o, "ICO", sizes=[(n, n)], bitmap_format="bmp"); b.write(o.getvalue()[22:][:40 + 4 * n * n])
        # After the colours comes a mask, one bit per pixel, bottom row first: Pillow leaves it out, .NET insists on it.
        for y in reversed(range(n)):
            bits = sum((i.getpixel((x, y))[3] == 0) << (31 - x % 32 + 32 * ((n + 31) // 32 - 1 - x // 32)) for x in range(n))
            b.write(bits.to_bytes((n + 31) // 32 * 4, "big"))
    files.append((n, b.getvalue()))
at = 6 + 16 * len(files)
with open(here + "/../manager/icon.ico", "wb") as f:
    f.write(struct.pack("<3H", 0, 1, len(files)))
    for n, b in files: f.write(struct.pack("<4B2H2I", n % 256, n % 256, 0, 0, 1, 32, len(b), at)); at += len(b)
    for n, b in files: f.write(b)
