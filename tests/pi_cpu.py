#!/usr/bin/env python3
"""The Pi 4's processor has no crypto instructions, the emulator's Cortex-A72 has. Here they are made illegal in the frame program and
hidden from it, as on the Pi. Then the frame installs an update - up to 1.4.1 that ended with "Illegal instruction".
Usage: pi_cpu.py IMAGE UPDATE.pfu. Needs root, Samba, aarch64-linux-gnu-gcc and -objdump."""
import os, re, shutil, subprocess, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import vm; from vm import *; from first_boot import photos, SETUP
IMG, NEW = sys.argv[1:3]; X = "/tmp/pfpicpu"; APP = X + "/x/usr/bin/photoframe"
run = lambda *c, **k: subprocess.run(c, check=True, capture_output=True, **k).stdout
shutil.rmtree(X, ignore_errors=True); os.makedirs(X + "/x/etc"); os.makedirs(X + "/x/usr/lib"); shutil.copy(vm.QK + "/vmlinuz.gz", X)
rd = run("mtype", "-i", f"{IMG}@@{OFF[2] * MB}", "::/initramfs8")
subprocess.run("zstdcat | cpio -idm --quiet usr/bin/photoframe", shell=True, input=rd, cwd=X + "/x", check=True)
b = bytearray(open(APP, "rb").read()); t = next(l.split() for l in run("aarch64-linux-gnu-objdump", "-h", APP, text=True).splitlines() if " .text " in l)
n = 0
for m in re.finditer(r"^\s*([0-9a-f]+):\s+([0-9a-f]{8})\s+(?:pmull2?\s+v\d+\.1q|aes\w+|sha1\w+|sha256\w+)", run("aarch64-linux-gnu-objdump", "-d", APP, text=True), re.M):
    o = int(m[1], 16) - int(t[3], 16) + int(t[5], 16); assert b[o:o + 4] == bytes.fromhex(m[2])[::-1]; b[o:o + 4] = bytes(4); n += 1
open(APP, "wb").write(b); print(n, "crypto instructions made illegal")
open(X + "/cpu.c", "w").write("""#include <fcntl.h>
#include <unistd.h>
unsigned long getauxval(unsigned long t) {  /* HWCAP without AES, PMULL, SHA1 and SHA2 */
  unsigned long v[2], r = 0; int f = open("/proc/self/auxv", O_RDONLY | O_CLOEXEC);
  while (read(f, v, sizeof v) == sizeof v && v[0]) if (v[0] == t) r = v[1];
  close(f); return t == 16 ? r & ~0x78ul : r; }""")
run("aarch64-linux-gnu-gcc", "-O2", "-shared", "-fPIC", "-o", X + "/x/usr/lib/cpu.so", X + "/cpu.c"); open(X + "/x/etc/ld.so.preload", "w").write("/usr/lib/cpu.so\n")
more = subprocess.run("find . | cpio -o -H newc --quiet | zstd -q", shell=True, cwd=X + "/x", check=True, capture_output=True).stdout
e = open(vm.QK + "/extra.cpio.zst", "rb").read(); open(X + "/extra.cpio.zst", "wb").write(e + bytes(-len(e) % 4) + more)
generic, vm.QK = vm.QK, X; ROOT = W + "/nas"; photos(ROOT); s = nas(ROOT); v = VM(IMG, "picpu"); bad = 0
def step(w, ok, x=""):
    global bad; print("PASS" if ok else "FAIL", w, x, flush=True); bad += not ok
def status(until, t=150):
    end = time.time() + t; a = {}
    while time.time() < end and v.p.poll() is None:
        try:
            a = v.client().ok("status")
            if until(a): return a
        except (OSError, EOFError): pass
        time.sleep(1)
    return a
try:
    v.write(1, "frame-setup.json", SETUP()); v.start(); a = status(lambda a: a["photos"] == 13 and not a["syncing"]); step("runs and reads all photos", a.get("photos") == 13 and a["unreadable"] == 1, a.get("sync"))
    try: r = v.client().update(NEW)
    except (OSError, EOFError) as x: r = {"error": f"connection lost: {x}"}
    time.sleep(3); step("takes the update", "ok" in r, r); step("no illegal instruction", "llegal instruction" not in v.text())
    if "ok" in r: v.ended(); vm.QK = generic; v.start(); a = status(lambda a: "updated" in str(a["last_update"])); step("and keeps it", a.get("version") == r["ok"], a.get("last_update"))
finally: v.p.kill(); nas_off(s)
print("=== ALL PASSED" if not bad else f"=== {bad} FAILED"); sys.exit(bad)
