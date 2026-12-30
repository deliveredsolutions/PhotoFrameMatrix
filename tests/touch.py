#!/usr/bin/env python3
"""Do swipes and taps do what they should? Three live frames, long display times. Needs root."""
import sim, time, sys, json, os
from sim import *
sim.setup(60)
for i in range(3):
    f = f"{W}/f{i}/data/config.json"; c = json.load(open(f)); c.update(refresh_min=8, refresh_max=8, orientation="portrait" if i == 1 else "landscape", flip=i == 2); json.dump(c, open(f, "w")); start(i)
bad = 0
def check(w, ok, x=""):
    global bad; print("PASS" if ok else "FAIL", w, x); bad += not ok
def seen(i): return [] if not os.path.exists(f"{W}/f{i}/trace0") else [(float(l.split()[0]), l.split()[2]) for l in open(f"{W}/f{i}/trace0") if l.split()[1] == "on"]
# A photo that another frame shows at that moment, or is about to show, is left out on purpose. Whether that was so is judged
# at the end, from what the other frames noted down.
late = []
def expect(w, i, photo, x=""):
    now = seen(i)[-1][1]
    if now == photo: check(w, True, x)
    else: late.append((w, i, photo, now, time.time()))
def elsewhere(i, photo, t):
    for j in range(3):
        s = seen(j)
        for k, (on, p) in enumerate(s):
            if j != i and p == photo and on < t + 10 and (k + 1 == len(s) or s[k + 1][0] > t - 3): return True
    return False
def swipes(i, back):
    # Landscape: f0 as is, f2 upside down. f1 hangs upright: its picture is turned clockwise, so "right" is down the panel.
    if i == 0: swipe(i, not back)
    if i == 2: swipe(i, back)
    if i == 1: a, b = (600, 150), (590, 650); touch(i, [a, (600, 400), b] if back else [b, (600, 400), a])
while any(len(seen(i)) < 3 for i in range(3)): time.sleep(.2)
for i in range(3):
    n = len(seen(i))
    while len(seen(i)) == n: time.sleep(.05)
    a = seen(i); t = time.time(); swipes(i, True); time.sleep(.6); b = seen(i)
    check(f"f{i} back shows another photo", len(b) == len(a) + 1); expect(f"f{i} back shows the previous photo", i, a[-2][1], f"{(b[-1][0] - t) * 1000 - 300:.0f} ms after the finger left")
    swipes(i, True); time.sleep(.6); expect(f"f{i} back again goes further", i, a[-3][1])
    swipes(i, False); time.sleep(.6); expect(f"f{i} forward retraces", i, a[-2][1])
    swipes(i, False); time.sleep(.6); expect(f"f{i} and again", i, a[-1][1])
    k = len(seen(i)); swipes(i, False); time.sleep(.8); e = seen(i); check(f"f{i} next beyond the end is a new photo", len(e) == k + 1 and e[-1][1] not in [x[1] for x in a[-3:]])
    tap(i); time.sleep(20); check(f"f{i} tap pauses", len(seen(i)) == k + 1)
    tap(i); time.sleep(10); check(f"f{i} tap carries on", len(seen(i)) >= k + 2)
    tap(i); time.sleep(1); swipes(i, False); time.sleep(12); check(f"f{i} a swipe ends the pause", len(seen(i)) >= k + 4)
    k = len(seen(i)); touch(i, [(640, 100), (640, 400), (645, 700)] if i != 1 else [(200, 400), (600, 405), (1000, 400)]); time.sleep(.6); check(f"f{i} up or down does nothing", len(seen(i)) - k <= 1)
for w, i, photo, now, t in late: check(w, elsewhere(i, photo, t), f"{photo} was on another frame, {now} came instead" if elsewhere(i, photo, t) else f"{now} instead of {photo}")
# Swipe back until nothing changes any more. That is the first photo, unless another frame shows it right now: then it is
# left out, and the next one is as far as it goes. A photo that another frame is only about to show is left out as well, hence
# the second and third try.
def rewind():
    for _ in range(100):
        n = len(seen(0)); swipes(0, True); time.sleep(.3)
        if len(seen(0)) == n: break
    first = seen(0)[0][1]
    return seen(0)[-1][1] == first or first in (seen(1)[-1][1], seen(2)[-1][1])
for k in range(int(os.environ.get("REPEAT", 1))):
    check("back at the beginning stays there", rewind() or rewind() or rewind())
    if os.environ.get("REPEAT"): time.sleep(20)
print(open(f"{W}/f0/log0").read()[-300:]); sim.cleanup(); print("ALL PASSED" if not bad else f"{bad} FAILED"); sys.exit(bad)
