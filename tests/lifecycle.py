"""Life of one frame in the emulator, on the real image: python3 lifecycle.py IMG GOOD.pfu BROKEN.pfu"""
import random, sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from vm import *; from first_boot import photos, SETUP
from PIL import Image
IMG, GOOD, BROKEN = sys.argv[1:4]
T0 = time.time(); fails = []
def step(name, cond, info=""):
    print(f"[{time.time()-T0:5.0f}s] {'PASS' if cond else 'FAIL'}  {name}  {info}", flush=True)
    if not cond: fails.append(name)
def status(v, until=lambda s: True, t=150, key=KEY):
    end = time.time() + t; s = None
    while time.time() < end:
        try:
            s = v.client(key).ok("status")
            if until(s): return s
        except (OSError, EOFError): pass
        time.sleep(1)
    return s or {}
ROOT = W + "/nas"; photos(ROOT); n = nas(ROOT); v = VM(IMG, "life"); v.write(1, "frame-setup.json", SETUP()); v.start()
s = status(v, lambda s: s["photos"] == 13 and not s["syncing"])
step("first boot: card imported, partition made, 13 photos copied, junk ignored", s.get("photos") == 13 and s["unreadable"] == 1 and "landscape" not in s["showing"], s.get("sync"))

v.client().ok("set_config", set={"refresh_min": 40, "refresh_max": 60}); time.sleep(16); p0 = Image.open(v.shot("before")).convert("L")
T = lambda k, *e: v.qmp({"execute": "input-send-event", "arguments": {"events": [{"type": "mtt", "data": dict(type=k, slot=0, axis="x", value=16000, **{"tracking-id": 1})}, *e]}})
print(T("begin"), T("update")); time.sleep(8); p1 = Image.open(v.shot("held")).convert("L"); T("end")
mid = lambda i: sum(i.crop((0, 380, 200, 420)).getdata()) / 8000
step("finger held for 5 s: info screen appears", mid(p1) < mid(p0) * .5, (round(mid(p0)), round(mid(p1))))
v.client().ok("set_config", set={"refresh_min": 8, "refresh_max": 12})
nas_off(n); v.client().ok("sync"); s = status(v, lambda s: s["nas_online"] is False); a = s["showing"]
s2 = status(v, lambda s: s["showing"] != a, 40)
step("NAS switched off: slideshow carries on from the cache", s["photos"] == 13 and s2["showing"] != a, s["sync"])
Image.new("RGB", (1600, 1000), "navy").save(ROOT + "/landscape/new.jpg"); os.remove(ROOT + "/landscape/photo 0.jpg"); os.remove(ROOT + "/landscape/photo 2.jpg")
n = nas(ROOT); s = status(v, lambda s: s["nas_online"] and s["photos"] == 12, 120)
step("NAS back on: noticed by itself, additions and deletions followed", s["photos"] == 12, s["sync"])

c = v.client(); r = c.cmd("set_config", set={"refresh_min": 30, "refresh_max": 5}); step("nonsense settings are refused", "error" in r, r.get("error"))
r = c.ok("set_config", set={"name": "Hall", "refresh_min": 3, "refresh_max": 4}); step("settings changed over the network", r["name"] == "Hall" and "password" not in r["wifi"] and "fleet_key" not in r)
try: v.client(b"x" * 32).cmd("status"); step("wrong fleet password is refused", False)
except EOFError: step("wrong fleet password is refused", True)
bad = bytearray(open(GOOD, "rb").read()); bad[len(bad) // 2] ^= 1; open(W + "/bad.pfu", "wb").write(bad)
r = v.client().update(W + "/bad.pfu"); step("damaged update file is refused, frame keeps running", "error" in r and status(v)["version"] == "1.0.0", r.get("error"))

for i in range(5):
    d = random.uniform(2, 45); time.sleep(0); v.power_cut(); v.start()
    if i % 2: status(v); [v.client().ok("set_config", set={"refresh_max": 4 + k}) for k in range(3)]; v.power_cut(); v.start()
    time.sleep(d)
v.power_cut(); v.start(); s = status(v, lambda s: s["showing"] != "")
step("power pulled 7 times at random moments: boots, keeps settings and photos", s.get("photos") == 12 and s["name"] == "Hall" and s["slot"] == "A")

t = v.client(); d = open(GOOD, "rb").read(); t.cmd("update", size=len(d)); [(t.send(b"\1" + d[i:i+500000]), t.recv()) for i in range(0, 15_000_000, 500000)]
v.power_cut(); v.start(); s = status(v); step("power pulled while an update is being received: old system runs", s.get("version") == "1.0.0")

r = v.client().update(GOOD); why = v.ended(); v.start(); s = status(v); was = (s["version"], s["slot"], s["on_trial"])
step("update 1.1.0 starts on trial in the other slot", why == "0 tryboot" and was == ("1.1.0", "B", True), was)
v.power_cut(); v.start(); s = status(v)
step("power pulled during the trial: back to the old version", s["version"] == "1.0.0" and "went back" in (s["last_update"] or ""), s["last_update"])
v.client().update(GOOD); v.ended(); v.start(); s = status(v, lambda s: not s["on_trial"], 200)
step("update 1.1.0 confirms itself", s["version"] == "1.1.0" and s["last_update"] == "updated to 1.1.0" and s["photos"] == 12, s["last_update"])
v.power_cut(); v.start(); s = status(v); step("power pulled after that: stays on 1.1.0", (s["version"], s["slot"]) == ("1.1.0", "B"))

v.extra = "pf.guard=60"; v.client().update(BROKEN); v.ended(); v.start(); why = v.ended(); v.extra = ""; v.start(); s = status(v)
step("broken update (app cannot start): returns to 1.1.0 on its own", s.get("version") == "1.1.0" and "failed" in (s["last_update"] or ""), s.get("last_update"))
v.eeprom = 1600000000; v.power_cut(); v.start(); status(v); r = v.client().update(GOOD); step("Pi bootloader too old: update refused, not attempted", "error" in r, r.get("error"))
v.eeprom = 1779045198; v.power_cut()
with open(v.disk, "r+b") as f: f.seek(772 * MB); f.write(os.urandom(64 * MB))
v.start(); s = status(v, lambda s: s["photos"] == 12, 150)
step("photo partition destroyed: rebuilt, settings restored from backup, photos copied again", s.get("name") == "Hall" and s["photos"] == 12, s.get("sync"))
v.power_cut(); nas_off(n)
print("FAILED: " + ", ".join(fails) if fails else "ALL PASSED"); sys.exit(bool(fails))
