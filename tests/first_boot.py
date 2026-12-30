import sys, os, json, time, shutil; sys.path.insert(0, os.path.dirname(__file__)); from vm import *
from PIL import Image, ImageDraw, ImageFont
import random
def photos(root, n=12):
    shutil.rmtree(root, ignore_errors=True); os.makedirs(root + "/landscape/Holiday 2025 – Süd"); os.makedirs(root + "/portrait"); os.makedirs(root + "/landscape/@Recycle")
    f = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", 400); random.seed(3)
    for i in range(n):
        w, h = [(4000, 3000), (4032, 2268), (3000, 4000)][i % 3]
        im = Image.linear_gradient("L").resize((w, h)); im = Image.merge("RGB", [im.point(lambda v, a=random.randrange(60, 220), b=random.randrange(256): (v * a // 255 + b) % 256) for _ in "rgb"])
        ImageDraw.Draw(im).text((w // 2, h // 2), str(i), font=f, fill="white", anchor="mm", stroke_width=20, stroke_fill="black")
        im.save(f"{root}/landscape/{'Holiday 2025 – Süd/' if i % 2 else ''}photo {i}.jpg", quality=88)
    Image.new("RGB", (900, 1600), "red").save(root + "/portrait/must not appear.jpg")
    import pillow_heif; pillow_heif.register_heif_opener(); im.resize((2000, 1500)).save(root + "/landscape/IMG_0001.HEIC")
    im.save(root + "/landscape/@Recycle/deleted.jpg"); open(root + "/landscape/broken.jpg", "wb").write(b"\xff\xd8 nope")
SETUP = lambda **k: json.dumps({"name": "Kitchen", "fleet_key": KEY.hex(), "wifi": {"ssid": "Frames", "password": "frames-pass"},
    "nas": {"path": r"\\10.0.2.2\photoframe\landscape", "username": "frames", "password": 'p,a "ss\\1'}, "refresh_min": 8, "refresh_max": 12, **k}).encode()
if __name__ == "__main__":
    photos(W + "/nas"); n = nas(W + "/nas"); v = VM(sys.argv[1]); v.write(1, "frame-setup.json", b"\xef\xbb\xbf" + SETUP())
    v.start(); v.wait(r"sync finished.*"); time.sleep(20); print(v.text()); print(v.shot("photo"))
    c = v.client(); st = c.ok("status"); print(json.dumps(st, indent=1))
    assert st["photos"] == 13 and st["unreadable"] == 1 and "/" not in st["showing"].replace("Holiday 2025 – Süd/", ""), "wrong folder"
    print(c.ok("unreadable")); c.ok("identify"); time.sleep(2); print(v.shot("identify"))
    time.sleep(25); print(c.ok("log")[:900]); v.power_cut(); nas_off(n); print("REPORT ON CARD", len(v.read(1, "frame-report.txt"))); print(v.read(1, "frame-setup.json"), len(v.read(1, "frame-config.json")))
