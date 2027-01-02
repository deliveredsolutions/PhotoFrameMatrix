#!/usr/bin/env python3
"""Builds the photo frame system for the Raspberry Pi 4.

Input (see fetch.sh):  kernel, firmware, arm64 packages, and the compiled frame app
Output:                photoframe-<version>.img.xz   for the SD cards (first install)
                       photoframe-<version>.pfu      for updates over the network
                       photoframe-<version>-card.zip for an update on a PC

The whole system is one compressed RAM disk next to the kernel. Nothing on the SD card is
mounted read-write except the photo cache, so pulling the plug cannot damage the system.
"""
import argparse, glob, gzip, hashlib, io, json, os, re, shutil, stat, struct, subprocess, sys, zipfile

ap = argparse.ArgumentParser()
ap.add_argument("--version", required=True)
ap.add_argument("--dl", required=True, help="folder filled by fetch.sh")
ap.add_argument("--app", required=True, help="aarch64 build of the frame app")
ap.add_argument("--out", required=True)
ap.add_argument("--work", default="/tmp/pf-image")
ap.add_argument("--no-img", action="store_true", help="only build the update file")
a = ap.parse_args()
HERE = os.path.dirname(os.path.abspath(__file__))
R = a.work + "/root"
SRC = a.dl + "/root"
LIB = "usr/lib/aarch64-linux-gnu"
MB = 1 << 20
run = lambda *c, **k: subprocess.run(c, check=True, **k)

shutil.rmtree(a.work, ignore_errors=True)
for d in ["bin", "sbin", "etc", "dev", "proc", "sys", "run", "tmp", "data", "root", LIB, "usr/bin", "usr/sbin",
          "lib/firmware/brcm", "lib/modules", "usr/share/bootloader", LIB + "/libheif/plugins"]:
    os.makedirs(f"{R}/{d}", exist_ok=True)

# ---- programs and exactly the libraries they need
def find(name):
    for d in ("usr/bin", "usr/sbin", "bin", "sbin"):
        p = f"{SRC}/{d}/{name}"
        if os.path.exists(p): return p
    sys.exit(f"missing program {name}")

def needed(p):
    o = subprocess.run(["aarch64-linux-gnu-readelf", "-d", p], capture_output=True, text=True).stdout
    return re.findall(r"\(NEEDED\).*\[(.+?)\]", o)

def lib(name, seen={}):
    if name in seen: return
    seen[name] = 1
    hits = [p for d in (LIB, "lib/aarch64-linux-gnu", LIB + "/systemd") for p in glob.glob(f"{SRC}/{d}/{name}")]
    if not hits: sys.exit(f"missing library {name}")
    shutil.copy(os.path.realpath(hits[0]), f"{R}/{LIB}/{name}")
    for n in needed(hits[0]): lib(n)

def prog(src, dst):
    shutil.copy(os.path.realpath(src), f"{R}/{dst}"); os.chmod(f"{R}/{dst}", 0o755)
    for n in needed(src): lib(n)

prog(find("busybox"), "bin/busybox")
for p in ["wpa_supplicant", "wpa_cli", "iw", "e2fsck", "mke2fs", "sfdisk"]: prog(find(p), f"usr/sbin/{p}")
os.symlink("mke2fs", f"{R}/usr/sbin/mkfs.ext4")
prog(a.app, "usr/bin/photoframe")
lib("libheif.so.1")                       # loaded on demand for HEIC photos
for p in glob.glob(f"{SRC}/{LIB}/libheif/plugins/*libde265.so"):
    shutil.copy(p, f"{R}/{LIB}/libheif/plugins/"); [lib(n) for n in needed(p)]
lib("libnss_dns.so.2"); lib("libnss_files.so.2"); lib("libresolv.so.2")
os.symlink("usr/lib/aarch64-linux-gnu/ld-linux-aarch64.so.1", f"{R}/ld.tmp"); os.remove(f"{R}/ld.tmp")
lib("ld-linux-aarch64.so.1")
os.symlink("../usr/lib/aarch64-linux-gnu/ld-linux-aarch64.so.1", f"{R}/lib/ld-linux-aarch64.so.1")
applets = subprocess.run(["qemu-aarch64-static", f"{R}/bin/busybox", "--list-full"], capture_output=True, text=True, check=True).stdout.split()
for x in applets:
    n = os.path.basename(x); d = "sbin" if "sbin" in x else "bin"
    if n != "busybox" and not os.path.lexists(f"{R}/{d}/{n}") and not os.path.exists(f"{R}/usr/sbin/{n}"):
        os.symlink("/bin/busybox", f"{R}/{d}/{n}")
os.symlink("/bin/busybox", f"{R}/init")

# ---- our own files
for f in ["inittab", "rc", "run-frame", "udhcpc.sh", "mdev.conf", "hotplug"]:
    shutil.copy(f"{HERE}/rootfs/{f}", f"{R}/etc/{f}")
    if not f.endswith(("tab", ".conf")): os.chmod(f"{R}/etc/{f}", 0o755)
w = lambda p, s: open(f"{R}/{p}", "w").write(s)
w("etc/passwd", "root:x:0:0:root:/root:/bin/sh\n"); w("etc/group", "root:x:0:\n")
w("etc/nsswitch.conf", "hosts: files dns\n"); w("etc/hosts", "127.0.0.1 localhost\n")
w("etc/version", a.version + "\n"); w("etc/mke2fs.conf", open(f"{SRC}/etc/mke2fs.conf").read())
os.symlink("/run/resolv.conf", f"{R}/etc/resolv.conf"); os.symlink("/proc/mounts", f"{R}/etc/mtab")

# ---- firmware: Wi-Fi chip, radio rules, bootloader for boards older than late 2022
for f in os.listdir(a.dl + "/wifi"): shutil.copy(f"{a.dl}/wifi/{f}", f"{R}/lib/firmware/brcm/{f}")
for s in ("", ".p7s"):
    c = [p for p in (f"{SRC}/lib/firmware/regulatory.db{s}-upstream", f"{SRC}/lib/firmware/regulatory.db{s}") if os.path.exists(p)]
    shutil.copy(c[0], f"{R}/lib/firmware/regulatory.db{s}")
for f in ("pieeprom.upd", "recovery.bin"): shutil.copy(f"{a.dl}/eeprom/{f}", f"{R}/usr/share/bootloader/{f}")
stamp = int(re.search(rb"BUILD_TIMESTAMP=(\d+)", open(f"{a.dl}/eeprom/pieeprom.upd", "rb").read())[1])
w("usr/share/bootloader/pieeprom.sig", hashlib.sha256(open(f"{a.dl}/eeprom/pieeprom.upd", "rb").read()).hexdigest() + f"\nts: {stamp}\n")

# ---- kernel modules: only what this hardware can use
mroot, = glob.glob(a.dl + "/fw/modules/*-v8+"); kver = os.path.basename(mroot)
KEEP = ("kernel/arch/arm64/crypto kernel/crypto kernel/lib kernel/drivers/gpu/drm kernel/drivers/regulator "
        "kernel/drivers/input/touchscreen kernel/drivers/i2c kernel/drivers/video/backlight kernel/drivers/pwm "
        "kernel/drivers/gpio kernel/drivers/net/wireless/broadcom kernel/net/wireless kernel/net/rfkill "
        "kernel/net/dns_resolver kernel/fs/smb kernel/fs/netfs kernel/fs/fscache kernel/fs/nls kernel/drivers/char/hw_random "
        "kernel/drivers/thermal kernel/drivers/hwmon kernel/drivers/media/cec kernel/sound kernel/drivers/firmware "
        "kernel/drivers/char/broadcom kernel/drivers/staging/vc04_services").split()
deps = {}
for l in open(mroot + "/modules.dep"):
    k, v = l.split(":"); deps[k] = v.split()
want = set()
def add(m):
    if m not in want:
        want.add(m); [add(d) for d in deps.get(m, [])]
for m in deps:
    if any(m.startswith(k + "/") for k in KEEP) and not re.search(r"sound/(soc/codecs|usb|pci)|gpu/drm/(tiny|bridge/analogix|amd|radeon|nouveau|udl)|ksmbd|hwmon/pmbus|kernel/lib/test", m):
        add(m)
want |= {m for m in deps if re.search(r"snd-soc-hdmi-codec|raspberrypi", m)}
for m in sorted(want):
    d = f"{R}/lib/modules/{kver}/{m[:-3]}"        # unpacked: the RAM disk is compressed as a whole
    os.makedirs(os.path.dirname(d), exist_ok=True)
    open(d, "wb").write(subprocess.run(["xz", "-dc", f"{mroot}/{m}"], check=True, capture_output=True).stdout)
for f in ("modules.builtin", "modules.order", "modules.builtin.modinfo"): shutil.copy(f"{mroot}/{f}", f"{R}/lib/modules/{kver}/")
run("depmod", "-b", R, kver)

# ---- RAM disk
def cpio(root, out):
    names = subprocess.run("find . -mindepth 1 | LC_ALL=C sort", shell=True, cwd=root, capture_output=True, check=True).stdout
    c = subprocess.run(["cpio", "-o", "-H", "newc", "-R", "0:0", "--reproducible", "--quiet"], cwd=root, input=names, capture_output=True, check=True).stdout
    with open(out, "wb") as f: f.write(subprocess.run(["zstd", "-19", "-T0", "-q", "-c"], input=c, capture_output=True, check=True).stdout)
    print(f"RAM disk: {len(c)//MB} MB, compressed {os.path.getsize(out)//MB} MB")
B = a.work + "/boot"; os.makedirs(B + "/overlays")
cpio(R, B + "/initramfs8")

# ---- boot files, identical in both slots and in the rescue copy
F = a.dl + "/fw/boot"
for f in ("start4.elf", "fixup4.dat", "bcm2711-rpi-4-b.dtb", "kernel8.img", "LICENCE.broadcom", "COPYING.linux"): shutil.copy(f"{F}/{f}", B)
for f in glob.glob(F + "/overlays/*"):
    if re.search(r"overlay_map|disable-bt|vc4-kms-v3d|vc4-kms-dsi-(waveshare|ili79600)", f): shutil.copy(f, B + "/overlays/")
shutil.copy(f"{HERE}/config.txt", B); shutil.copy(f"{HERE}/cmdline.txt", B)
open(B + "/panel.txt", "w").write("dtoverlay=vc4-kms-dsi-waveshare-panel,10_1_inch\n")
open(B + "/version.txt", "w").write(a.version + "\n")

def fat(path, mb, label, extra={}):
    with open(path, "wb") as f: f.truncate(mb * MB)
    run("mkfs.vfat", "-F", "32", "-s", "1", "-n", label, "--invariant", path, stdout=subprocess.DEVNULL)
    run("sh", "-c", f"mcopy -s -m -i {path} {B}/* ::/")
    for n, s in extra.items(): run("mcopy", "-i", path, "-", f"::/{n}", input=s.encode())
SLOT_MB, FS_MB = 256, 128
slot = a.work + "/slot.img"; fat(slot, FS_MB, "FRAME-SYS")
raw = open(slot, "rb").read()

os.makedirs(a.out, exist_ok=True)
hdr = json.dumps(dict(version=a.version, board="pi4", raw_size=len(raw), raw_sha256=hashlib.sha256(raw).hexdigest())).encode()
pfu = f"{a.out}/photoframe-{a.version}.pfu"
with open(pfu, "wb") as f:
    f.write(b"PFUPDATE" + struct.pack(">I", len(hdr)) + hdr + gzip.compress(raw, 9, mtime=0))
print("update file", os.path.getsize(pfu) // MB, "MB")
# The same files for copying onto a card by hand, without panel.txt: that belongs to the frame.
with zipfile.ZipFile(f"{a.out}/photoframe-{a.version}-card.zip", "w", zipfile.ZIP_DEFLATED) as z:
    for d, _, fs in sorted(os.walk(B)):
        for n in sorted(fs):
            if n != "panel.txt": z.write(f"{d}/{n}", os.path.relpath(f"{d}/{n}", B))
if a.no_img: sys.exit()

boot = a.work + "/p1.img"
fat(boot, SLOT_MB, "FRAMESETUP", {
    "autoboot.txt": "[all]\ntryboot_a_b=1\nboot_partition=2\n[tryboot]\nboot_partition=3\n",
    "READ ME.txt": "This is a photo frame system card.\r\nUse Photo Frame Manager > Prepare SD card on this drive\r\nbefore putting the card into a frame.\r\n"})
img = f"{a.out}/photoframe-{a.version}.img"
start = [4, 4 + SLOT_MB, 4 + 2 * SLOT_MB]
with open(img, "wb") as f:
    f.truncate((4 + 3 * SLOT_MB) * MB)
    for s, p in zip(start, (boot, slot, slot)):
        f.seek(s * MB)
        with open(p, "rb") as g: shutil.copyfileobj(g, f, MB)
table = "label: dos\n" + "".join(f"start={s*2048}, size={SLOT_MB*2048}, type=c\n" for s in start)
run("sfdisk", "-q", img, input=table.encode())
run("xz", "-T0", "-6", "--lzma2=dict=128MiB", "-k", "-f", img)
print("SD image", os.path.getsize(img + ".xz") // MB, "MB")
