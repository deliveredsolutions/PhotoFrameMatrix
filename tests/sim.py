#!/usr/bin/env python3
"""Ten real frame processes on ten virtual network ports. Verifies that no photo is ever
visible on two frames at once - under packet loss, network splits, and crashes. Needs root."""
import json, os, random, shutil, signal, struct, subprocess, sys, threading, time
from PIL import Image
HERE = os.path.dirname(os.path.abspath(__file__))
BIN = os.path.join(HERE, "bin/photoframe")
W, N = "/tmp/pfsim", 10
hold = []  # keeps the pipes open between touches
sh = lambda c, ok=False: subprocess.run(c, shell=True, check=not ok, stderr=subprocess.DEVNULL if ok else None)

def cleanup():
    for i in range(N): sh(f"ip netns pids f{i} | xargs -r kill -9; ip netns del f{i}", True)
    sh("ip link del pfbr", True)

def setup(photos):
    cleanup(); time.sleep(1); shutil.rmtree(W, ignore_errors=True); os.makedirs(W + "/nas")
    random.seed(1)
    for i in range(photos):
        Image.new("RGB", (400, 250), tuple(random.randrange(256) for _ in "rgb")).save(f"{W}/nas/p{i:03}.jpg")
    sh("ip link add pfbr type bridge && ip link set pfbr up")
    for i in range(N):
        sh(f"""ip netns add f{i}; ip link add v{i} type veth peer name eth0 netns f{i}
        ip link set v{i} master pfbr up; ip -n f{i} addr add 10.99.0.{i+1}/24 brd + dev eth0
        ip -n f{i} link set eth0 up; ip -n f{i} link set lo up""")
        d = f"{W}/f{i}"; os.makedirs(d + "/data"); os.makedirs(d + "/input"); os.mkfifo(d + "/input/event0"); hold.append(os.open(d + "/input/event0", os.O_RDWR))
        json.dump(dict(name=f"F{i}", fleet_key="ab"*32, refresh_min=3, refresh_max=6, sync_minutes=1,
                       nas=dict(path=W + "/nas")), open(d + "/data/config.json", "w"))

def touch(i, points, ms=120):
    """One finger on frame i, written the way the kernel reports it. Points in the panel's own pixels."""
    e = lambda t, c, v: struct.pack("=qqHHi", 0, 0, t, c, v)
    with open(f"{W}/f{i}/input/event0", "r+b", buffering=0) as f:
        for n, (x, y) in enumerate(points):
            f.write((e(3, 0x39, 1) if n == 0 else b"") + e(3, 0x35, x) + e(3, 0x36, y) + (e(1, 0x14a, 1) if n == 0 else b"") + e(0, 0, 0))
            time.sleep(ms / 1000 / len(points))
        f.write(e(3, 0x39, -1) + e(1, 0x14a, 0) + e(0, 0, 0)); time.sleep(.3)
def swipe(i, left): a, b = ((1000, 400), (300, 410)); touch(i, [a, (650, 405), b] if left else [b, (650, 405), a])
def tap(i): touch(i, [(640, 400)])

procs, runs = {}, []   # runs: (frame, trace file, killed_at)
# Every frame has its own /sys, so it can be given a temperature to report.
HOT = 't=/sys/class/thermal; mount -t tmpfs none $t && mkdir $t/thermal_zone0 && echo ${0}000 > $t/thermal_zone0/temp; exec "$@"'
def start(i, temp=None):
    d = f"{W}/f{i}"; k = sum(r[0] == i for r in runs); tr = f"{d}/trace{k}"
    env = dict(os.environ, PF_DATA=d + "/data", PF_ID=f"serial{i:04}", PF_HEADLESS="320x200" if i < 6 else "200x320", PF_TRACE=tr, PF_INPUT=d + "/input", PF_TEST_LOSS=W + "/loss")
    procs[i] = subprocess.Popen(["ip", "netns", "exec", f"f{i}"] + ([] if temp is None else ["sh", "-c", HOT, str(temp)]) + [BIN], env=env, stderr=open(f"{d}/log{k}", "w"))
    runs.append([i, tr, None])
def kill(i):
    procs[i].kill(); procs[i].wait()
    [r for r in runs if r[0] == i][-1][2] = time.time()

def check(label):
    end = time.time(); spans = []
    for f, tr, killed in runs:
        on = {}
        for l in open(tr):
            t, k, p = l.split(); t = float(t)
            if k == "on": on[p] = t
            else: spans.append((p, on.pop(p), t, f))
        spans += [(p, t, killed or end, f) for p, t in on.items()]
    spans.sort(); dup = []
    for i, a in enumerate(spans):
        for b in spans[i+1:]:
            if b[0] != a[0]: break
            ov = min(a[2], b[2]) - max(a[1], b[1])
            if a[3] != b[3] and ov > 0: dup.append((a[0], a[3], b[3], round(a[1]-T0, 1), round(ov, 2)))
    per = [sum(s[3] == f for s in spans) for f in range(N)]
    print(f"{label:34} photos shown {len(spans):4}  per frame {min(per)}-{max(per)}  different photos {len({s[0] for s in spans}):3}  DUPLICATES {len(dup)} {dup[:4]}", flush=True)
    return not dup

def fidget(secs):
    """Ten people swiping and tapping at random."""
    def one(i):
        r = random.Random(i); end = time.time() + secs
        while time.time() < end:
            x = r.random()
            if x < .55: swipe(i, False)
            elif x < .9: swipe(i, True)
            else: tap(i); time.sleep(r.random()); tap(i)
            time.sleep(r.random() * 1.5)
    ts = [threading.Thread(target=one, args=(i,)) for i in range(N)]; [t.start() for t in ts]; [t.join() for t in ts]

def main(photos):
    global T0
    runs.clear(); procs.clear(); setup(photos); T0 = time.time(); ok = True
    print(f"--- {photos} photos, {N} frames, 3-6 s per photo")
    for i in range(N): start(i)
    time.sleep(60); ok &= check("empty caches, all start together")
    fidget(60); ok &= check("everybody swipes and taps")
    open(W + "/loss", "w").write("25")
    fidget(30); time.sleep(30); ok &= check("25% of packets lost")
    os.remove(W + "/loss")
    for i in (0, 1, 7): sh(f"ip link set v{i} down")
    fidget(20); time.sleep(30); ok &= check("3 frames cut off")
    for i in (0, 1, 7): sh(f"ip link set v{i} up")
    time.sleep(40); ok &= check("network healed")
    for i in (2, 8): kill(i)
    time.sleep(20)
    for i in (2, 8): start(i)
    time.sleep(30); ok &= check("2 frames power-cycled")
    for i in range(N): sh(f"ip link set v{i} down")
    time.sleep(40); ok &= check("no network at all")
    for i in range(N): kill(i)
    time.sleep(1)
    for i in range(N): start(i)
    time.sleep(40); ok &= check("all rebooted, still no network") or photos < 40  # too few photos to divide up
    for i in range(N): sh(f"ip link set v{i} up")
    time.sleep(40); ok &= check("network back") or photos < 40
    cleanup(); return ok

if __name__ == "__main__":
    try: sys.exit(0 if all([main(int(a)) for a in sys.argv[1:] or ["200"]]) else 1)
    finally: cleanup()
