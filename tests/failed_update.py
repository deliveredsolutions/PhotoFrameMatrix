#!/usr/bin/env python3
"""Updates that do not last must say why. failed_update.py OLD.img GOOD.pfu BROKEN.pfu   (BROKEN: build-image.py --app with a program that ends at once)"""
import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from vm import *; from first_boot import photos, SETUP
OLD, GOOD, BROKEN = sys.argv[1:4]; bad = 0
def check(w, ok, x=""):
    global bad; print("PASS" if ok else "FAIL", w, x, flush=True); bad += not ok
def status(v, want=lambda s: True, t=240):
    end = time.time() + t
    while time.time() < end:
        try:
            s = v.client().ok("status")
            if want(s): return s
        except (OSError, EOFError, AssertionError, struct.error): pass
        time.sleep(2)
    return {}
r = W + "/nas"; photos(r); n = nas(r)
v = VM(OLD, "fail"); v.write(1, "frame-setup.json", SETUP()); v.start(); v.wait("sync finished")
v.client().update(GOOD); v.ended(); v.start(); s = status(v, lambda s: not s["on_trial"]); new = s.get("version")
check("a good update is kept", (s.get("last_update") or "").startswith("updated"), s.get("last_update")); time.sleep(3)
log = v.client().ok("log"); check("no trial log is left", "did not last" not in log and "started as a trial: yes" in log); check("power is reported", s.get("power_dips") == 0 and "no low voltage" in log)

v.client().update(GOOD); v.ended(); v.tryboot = False; v.start(); s = status(v)
check("the Pi ignored the trial", "never started" in (s.get("last_update") or ""), s.get("last_update"))

v.client().update(GOOD); v.ended(); v.start(); status(v, lambda s: s["on_trial"]); time.sleep(6); v.power_cut(); v.start(); s = status(v); log = v.client().ok("log")
check("power cut during the trial", "did start" in (s.get("last_update") or ""), s.get("last_update")); part = log.split("The update that did not last")[-1].split("--- App log")[0] if "did not last" in log else ""
check("its log is there", f"system {new} started" in part and f"photo frame {new} starting" in part and "display:" in part, "\n   | " + "\n   | ".join(part.strip().splitlines()[:9]))

v.extra = "pf.guard=60"; v.client().update(BROKEN); v.ended(); v.start(); v.ended(); v.extra = ""; v.start(); s = status(v); log = v.client().ok("log")
check("app that cannot start", s.get("version") == new and "did start" in (s.get("last_update") or "") and "system 1.3.1 started" in log and f"photo frame {new} starting" not in log.split("did not last")[-1].split("--- App log")[0], s.get("last_update"))
v.client().update(GOOD); v.ended(); v.start(); s = status(v, lambda s: not s["on_trial"]); time.sleep(3); check("the next good update clears it", "failed" not in s.get("last_update", "failed") and "did not last" not in v.client().ok("log"), s.get("last_update"))
v.power_cut(); nas_off(n); print("ALL PASSED" if not bad else f"{bad} FAILED"); sys.exit(bad)
