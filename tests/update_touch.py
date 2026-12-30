#!/usr/bin/env python3
"""A frame running an older version is updated: captions must appear for the photos it already has, and touch must work
through the kernel's own driver. update_touch.py OLD.img NEW.pfu"""
import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from vm import *; from first_boot import SETUP
from PIL import Image, ImageDraw, ImageFont
r = W + "/nas"; shutil.rmtree(r, ignore_errors=True); os.makedirs(r + "/landscape")
f = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", 500)
for i, (la, lo, d) in enumerate([((50, 32, 24), (4, 56, 24, "W"), "2019:08:14 10:00:00"), ((41, 8, 24), (8, 36, 54, "W"), "2022:05:01 10:00:00"), ((48, 51, 30), (2, 17, 40, "E"), "2024:12:24 10:00:00")] * 4):
    im = Image.linear_gradient("L").resize((4000, 2600)); im = Image.merge("RGB", [im.point(lambda v, a=a: 60 + (v * a + i * 40) % 190) for a in (1, 2, 1)])
    ImageDraw.Draw(im).text((2000, 1300), str(i), font=f, fill="white", anchor="mm", stroke_width=20, stroke_fill="black")
    e = Image.Exif(); e.get_ifd(0x8769)[0x9003] = d; e.get_ifd(0x8825).update({1: "N", 2: tuple(map(float, la)), 3: lo[3], 4: tuple(map(float, lo[:3]))})
    im.save(f"{r}/landscape/p{i}.jpg", quality=88, exif=e)
n = nas(r); v = VM(sys.argv[1], "touch"); v.write(1, "frame-setup.json", SETUP(refresh_min=60, refresh_max=60)); v.start(); v.wait("sync finished"); time.sleep(8)
print("before:", v.client().ok("status")["version"], v.shot("before"))
print("update:", v.client().update(sys.argv[2])); print(v.ended()); v.start(); v.wait("sync finished"); time.sleep(50)
st = v.client().ok("status"); print("after:", st["version"], st["last_update"], "|", st["sync"]); assert " 0 new" in st["sync"] and st["photos"] == 12
def finger(pts, hold=.02):
    ev = lambda *e: v.qmp({"execute": "input-send-event", "arguments": {"events": list(e)}})
    pos = lambda x, y: [{"type": "mtt", "data": {"type": "data", "slot": 0, "tracking-id": 0, "axis": a, "value": int(p * 32767)}} for a, p in (("x", x), ("y", y))]
    ev({"type": "mtt", "data": {"type": "begin", "slot": 0, "tracking-id": 0, "axis": "x", "value": 0}}, *pos(*pts[0]))
    for p in pts: r = ev({"type": "mtt", "data": {"type": "update", "slot": 0, "tracking-id": 0, "axis": "x", "value": 0}}, *pos(*p)); time.sleep(hold)
    ev({"type": "mtt", "data": {"type": "end", "slot": 0, "tracking-id": -1, "axis": "x", "value": 0}}); return r
show = lambda: v.client().ok("status")["showing"]
right = [(x / 10, .5) for x in range(2, 9)]
seen = [show()]; print("caption", v.shot("caption"))
for w, p in (("next", right[::-1]), ("next", right[::-1]), ("back", right), ("back", right), ("forward", right[::-1])):
    print(w, finger(p)[-1]); time.sleep(4); seen.append(show())
print(seen); print([l for l in v.text().split("\n") if "touch screen" in l or "swipe" in l])
finger([(.5, .5)] * 3); time.sleep(.7); print("paused", v.client().ok("status")["paused"], v.shot("paused"))
v.power_cut(); nas_off(n)
assert seen[3] == seen[1] and seen[4] == seen[0] and seen[5] == seen[1] and len(set(seen[:3])) == 3, "swipes"; print("ALL PASSED")
