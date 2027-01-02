"""Boots the real system image in an emulator. QEMU has no Pi 4 bootloader, so this file plays
its part: it reads autoboot.txt, honours the one-shot 'tryboot' flag, and starts the RAM disk
of the chosen partition. The kernel is a generic one with emulator drivers, or the Raspberry Pi's own (pi_kernel.py), without a screen."""
import hashlib, hmac, json, os, re, shutil, socket, struct, subprocess, time
from cryptography.hazmat.primitives.ciphers import Cipher, algorithms, modes
QK = os.environ.get("PF_QEMU_KERNEL", os.path.expanduser("~/pf-qemu")); W = "/tmp/pfvm"; MB = 1 << 20
KEY = hashlib.pbkdf2_hmac("sha256", b"test fleet", b"photo-frame-fleet-v1", 200000)
OFF = {1: 4, 2: 260, 3: 516}

class VM:
    def __init__(s, img, name="a", size_gb=4, res=(1280, 800), port=47810, extra=""):
        s.d = f"{W}/{name}"; shutil.rmtree(s.d, ignore_errors=True); os.makedirs(s.d)
        s.disk = s.d + "/sd.img"; subprocess.run(["cp", "--sparse=always", img, s.disk], check=True)
        os.truncate(s.disk, size_gb << 30)
        s.res, s.port, s.extra, s.tryboot, s.p, s.boots, s.eeprom = res, port, extra, False, None, 0, 1779045198
        s.log = s.d + "/console.txt"; open(s.log, "w").close()
    def fat(s, part, *cmd, **k):
        return subprocess.run([cmd[0], "-i", f"{s.disk}@@{OFF[part]*MB}", *cmd[1:]], check=k.pop("check", True), capture_output=True, **k).stdout
    def read(s, part, f): return s.fat(part, "mtype", "::/" + f, check=False)
    def write(s, part, f, data):
        subprocess.run(["mcopy", "-o", "-i", f"{s.disk}@@{OFF[part]*MB}", "-", "::/" + f], input=data, check=True)
    def bootloader(s):
        sec, cfg = "all", {}
        for l in s.read(1, "autoboot.txt").decode().split():
            if l[0] == "[": sec = l[1:-1]
            elif "=" in l and (sec == "all" or (sec == "tryboot" and s.tryboot)): k, v = l.split("="); cfg[k] = int(v)
        return cfg["boot_partition"]
    def start(s):
        s.part = s.bootloader(); rd = s.read(s.part, "initramfs8")
        rd += b"\0" * (-len(rd) % 4)
        open(s.d + "/initrd", "wb").write(rd + open(QK + "/extra.cpio.zst", "rb").read())
        cmd = f"console=ttyAMA0 loglevel=4 panic=5 oops=panic pf.disk=vda pf.part={s.part} pf.tryboot={int(s.tryboot)} pf.eeprom={s.eeprom} {s.extra}"
        s.was_try, s.tryboot = s.tryboot, False       # one shot, like the real flag
        s.mark = os.path.getsize(s.log); s.boots += 1
        q = s.d + "/qmp"; 
        if os.path.exists(q): os.remove(q)
        pi = os.path.exists(QK + "/pi"); bus = "device" if pi else "pci"  # the Pi's kernel has no PCI drivers for the emulator
        s.p = subprocess.Popen(["qemu-system-aarch64", "-M", "virt", "-cpu", "cortex-a72", "-smp", "2", "-m", "1024", "-no-reboot",
            "-kernel", QK + "/vmlinuz.gz", "-initrd", s.d + "/initrd", "-append", cmd,
            "-drive", f"file={s.disk},format=raw,if=none,id=d,cache=writeback", "-device", f"virtio-blk-{bus},drive=d",
            "-netdev", f"user,id=n,hostfwd=tcp:127.0.0.1:{s.port}-:47810,hostfwd=udp:127.0.0.1:{s.port}-:47800", "-device", f"virtio-net-{bus},netdev=n",
            *([] if pi else ["-device", f"virtio-gpu-pci,xres={s.res[0]},yres={s.res[1]}", "-device", "virtio-multitouch-pci", "-device", "i6300esb", "-action", "watchdog=reset"]),
            "-display", "none", "-serial", "file:" + s.d + "/serial", "-qmp", f"unix:{q},server,nowait"], stderr=open(s.d + "/qemu-err", "w"))
        s.t0 = time.time(); return s
    def text(s):
        try: return open(s.d + "/serial", errors="replace").read()
        except FileNotFoundError: return ""
    def wait(s, pat, t=240, dead_ok=False):
        while time.time() - s.t0 < t:
            m = re.search(pat, s.text())
            if m: return m
            if s.p.poll() is not None and not dead_ok: break
            time.sleep(.5)
        raise SystemExit(f"TIMEOUT waiting for {pat!r}\n" + s.text()[-3500:] + open(s.d + "/qemu-err").read())
    def ended(s, t=400):
        """Wait for a reboot; remember whether it asked for tryboot."""
        s.p.wait(t); r = re.findall(r"REBOOT (.*)", s.text()); s.keep()
        s.tryboot = bool(r) and "tryboot" in r[-1]; return r[-1].strip() if r else "reset without request"
    def keep(s): open(s.log, "a").write(f"\n##### boot {s.boots} partition {s.part} tryboot {s.was_try}\n" + s.text())
    def power_cut(s): s.p.kill(); s.p.wait(); s.keep()
    def qmp(s, *cmds):
        c = socket.socket(socket.AF_UNIX); c.connect(s.d + "/qmp"); f = c.makefile("rw"); f.readline(); out = []
        for x in [{"execute": "qmp_capabilities"}, *cmds]:
            f.write(json.dumps(x) + "\n"); f.flush()
            while True:
                r = json.loads(f.readline())
                if "return" in r or "error" in r: out.append(r); break
        return out[1:]
    def shot(s, name):
        r = s.qmp({"execute": "screendump", "arguments": {"filename": s.d + "/s.ppm"}}); time.sleep(.5)
        from PIL import Image
        p = f"{s.d}/{name}.png"; Image.open(s.d + "/s.ppm").save(p); return p
    def client(s, key=KEY): return Client(s.port, key)

class Client:
    """Independent second implementation of the manager protocol."""
    def __init__(s, port, key=KEY, host="127.0.0.1"):
        s.s = socket.create_connection((host, port), 20); s.s.settimeout(120)
        h = s.rx(20); assert h[:4] == b"PFM1"; sn, cn = h[4:], os.urandom(16); s.s.sendall(cn)
        H = lambda l: hmac.new(key, l + sn + cn, "sha256").digest()
        s.k = {d: [H(d + b" enc"), H(d + b" mac"), 0] for d in (b"c2s", b"s2c")}
    def rx(s, n):
        b = b""
        while len(b) < n:
            x = s.s.recv(n - len(b)); 
            if not x: raise EOFError("closed")
            b += x
        return b
    def send(s, plain):
        k = s.k[b"c2s"]; iv = os.urandom(16); pad = 16 - len(plain) % 16
        e = Cipher(algorithms.AES(k[0]), modes.CBC(iv)).encryptor(); ct = e.update(plain + bytes([pad]) * pad)
        t = hmac.new(k[1], struct.pack(">Q", k[2]) + iv + ct, "sha256").digest(); k[2] += 1
        s.s.sendall(struct.pack(">I", 48 + len(ct)) + iv + ct + t)
    def recv(s):
        k = s.k[b"s2c"]; b = s.rx(struct.unpack(">I", s.rx(4))[0])
        assert hmac.new(k[1], struct.pack(">Q", k[2]) + b[:-32], "sha256").digest() == b[-32:]; k[2] += 1
        d = Cipher(algorithms.AES(k[0]), modes.CBC(b[:16])).decryptor(); p = d.update(b[16:-32]); return json.loads(p[1:-p[-1]])
    def cmd(s, c, **k): s.send(b"\0" + json.dumps(dict(cmd=c, **k)).encode()); return s.recv()
    def ok(s, c, **k):
        r = s.cmd(c, **k); assert "ok" in r, r; return r["ok"]
    def update(s, path):
        d = open(path, "rb").read(); r = s.cmd("update", size=len(d))
        if "error" in r: return r
        for i in range(0, len(d), 65536 * 8):
            s.send(b"\1" + d[i:i + 65536 * 8]); r = s.recv(); assert "received" in r, r
        return s.recv()

def nas(root, user="frames", pw='p,a "ss\\1'):
    """Samba with a QNAP-like share. Returns the process."""
    d = W + "/smb"; shutil.rmtree(d, ignore_errors=True); os.makedirs(d)
    open(d + "/smb.conf", "w").write(f"""[global]
 security = user
 server min protocol = SMB2
 map to guest = never
 private dir = {d}
 lock directory = {d}
 state directory = {d}
 cache directory = {d}
 pid directory = {d}
 ncalrpc dir = {d}/rpc
 log file = {d}/log
 smb ports = 445
 disable netbios = yes
 interfaces = 127.0.0.1
 bind interfaces only = yes
 load printers = no
[photoframe]
 path = {root}
 read only = yes
 valid users = {user}
""")
    subprocess.run(["useradd", "-M", user], stderr=subprocess.DEVNULL)
    subprocess.run(["smbpasswd", "-c", d + "/smb.conf", "-s", "-a", user], input=f"{pw}\n{pw}\n", text=True, check=True, stdout=subprocess.DEVNULL)
    return subprocess.Popen(["smbd", "-F", "--no-process-group", "-s", d + "/smb.conf"], stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)

def nas_off(p):
    subprocess.run(["pkill", "-9", "smbd"]); p.wait()
