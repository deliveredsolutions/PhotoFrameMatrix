#!/usr/bin/env python3
"""The Raspberry Pi's own kernel and drivers for the NAS, which the other emulator tests replace by generic ones. An older frame is
updated, and lives on with the new kernel. The emulator has no panel and no Wi-Fi chip, so those still need a real frame.
Usage: pi_kernel.py OLD.img NEW.pfu DL WORK - DL: the folder of fetch.sh, WORK: the work folder of build-image.py for NEW. Root, Samba."""
import atexit, glob, hashlib, os, shutil, subprocess, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from PIL import Image
import vm; from vm import *; from first_boot import photos, SETUP
OLD, NEW, DL, WORK = sys.argv[1:5]; GENERIC = vm.QK; PI = "/tmp/pfpikernel"

def prepare():
    """The kernel of the image, plus the few drivers the emulator needs, laid over the finished system."""
    shutil.rmtree(PI, ignore_errors=True); src, = glob.glob(DL + "/fw/modules/*-v8+"); k = os.path.basename(src); x = f"{PI}/x/lib/modules/{k}"
    shutil.copytree(f"{WORK}/root/lib/modules/{k}", x); deps = {a: b.split() for a, b in (l.split(":") for l in open(src + "/modules.dep"))}; want = set()
    def add(m):
        if m not in want: want.add(m); [add(d) for d in deps[m]]
    [add(m) for m in deps if m.rsplit("/", 1)[1].split(".")[0] in ("virtio_mmio", "virtio_net", "virtio_blk")]
    for m in want:
        os.makedirs(os.path.dirname(f"{x}/{m}"), exist_ok=True)
        open(f"{x}/{m[:-3]}", "wb").write(subprocess.run(["xz", "-dc", f"{src}/{m}"], check=True, capture_output=True).stdout)
    subprocess.run(["depmod", "-b", PI + "/x", k], check=True); os.makedirs(PI + "/x/etc")
    r = open(WORK + "/root/etc/run-frame").read().split("\n", 1); f = PI + "/x/etc/run-frame"
    open(f, "w").write(r[0] + "\nexport PF_HEADLESS=1280x800\n" + r[1]); os.chmod(f, 0o755)
    subprocess.run("find . | cpio -o -H newc --quiet | zstd -q > ../extra.cpio.zst", shell=True, cwd=PI + "/x", check=True)
    shutil.copy(DL + "/fw/boot/kernel8.img", PI + "/vmlinuz.gz"); open(PI + "/pi", "w").close(); return k
bad = 0
def step(w, ok, x=""):
    global bad; print("PASS" if ok else "FAIL", w, x, flush=True); bad += not ok
def status(until=lambda s: True, t=150, key=KEY):
    end = time.time() + t; s = {}
    while time.time() < end and v.p.poll() is None:
        try:
            s = v.client(key).ok("status")
            if until(s): return s
        except (OSError, EOFError): pass
        time.sleep(1)
    return s
k = prepare(); new = NEW.rsplit("-", 1)[1][:-4]; ROOT = W + "/nas"; photos(ROOT); n = nas(ROOT)
v = VM(OLD, "pi"); atexit.register(lambda: (v.p.kill(), subprocess.run(["pkill", "-9", "smbd"]))); v.write(1, "frame-setup.json", SETUP()); v.start(); s = status(lambda s: s["photos"] == 13 and not s["syncing"]); old = s["version"]
step("an older frame runs", s["photos"] == 13, old)
v.client().update(NEW); why = v.ended(); vm.QK = PI; v.start(); s = status(); step(f"the update starts on trial with the Pi's kernel {k}", (s.get("version"), s.get("on_trial")) == (new, True), why)
s = status(lambda s: not s["on_trial"], 200); step("and confirms itself", s["last_update"] == f"updated to {new}" and s["photos"] == 13, s["last_update"])
s = status(lambda s: s["nas_online"], 60); step("reaches the NAS", s["nas_online"], s["sync"])
for i in range(3):
    nas_off(n); v.client().ok("sync"); a = status(lambda s: s["nas_online"] is False, 90)
    Image.new("RGB", (1600, 1000), (40 * i, 90, 160)).save(f"{ROOT}/landscape/more{i}.jpg"); n = nas(ROOT); s = status(lambda s: s["nas_online"] and s["photos"] == 14 + i, 120)
    step(f"NAS off and on again ({i + 1})", a["nas_online"] is False and s["photos"] == 14 + i, s["sync"])
for i in range(3): v.power_cut(); v.start(); time.sleep(4 + 9 * i)
v.power_cut(); v.start(); s = status(lambda s: s["showing"] != ""); step("power pulled four times", s.get("photos") == 16 and s["version"] == new)
other = hashlib.sha256(b"other").digest(); v.client().ok("set_config", set={"fleet_key": other.hex()}); v.power_cut(); v.start(); s = status(key=other); step("a new fleet password survives a power cut", s.get("version") == new)
try: v.client().cmd("status"); step("and the old one is refused", False)
except (OSError, EOFError): step("and the old one is refused", True)
t = v.text(); step("no complaints from the kernel", not re.search(r"Oops|BUG:|WARNING:|Call trace|refcount_t", open(v.log, errors="replace").read() + t))
v.power_cut(); nas_off(n); print("=== ALL PASSED" if not bad else f"=== {bad} FAILED"); sys.exit(bad)
