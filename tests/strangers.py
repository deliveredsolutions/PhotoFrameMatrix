#!/usr/bin/env python3
"""Can devices that do not know the fleet password keep the apps away from a frame, or bring it down? One live frame. Needs root."""
import os, random, socket, struct, subprocess, sys, threading, time
import sim
from vm import Client
IP, PORT, SEARCH, KEY = "10.99.0.1", 47810, 47800, b"\xab" * 32

def attack(kind):
    """Runs in the network of one of the attackers."""
    hold = []; r = random.Random(os.getpid())
    while True:
        try:
            s = socket.create_connection((IP, PORT), 2); s.settimeout(2)
            if kind == "idle": hold = hold[-60:] + [s]; time.sleep(.05); continue
            s.recv(20); s.sendall(os.urandom(16))
            n = r.choice([0, 1, 63, 64, 65, 1000, 1 << 16, (1 << 16) + 1, 1 << 20, 0xffffffff])
            s.sendall(struct.pack(">I", n) + os.urandom(min(n, 5000)))
            if n == 1000: s.recv(1)
            s.close(); time.sleep(.01)
        except OSError: time.sleep(.01)
if len(sys.argv) == 3: attack(sys.argv[2])

bad = 0
def check(w, ok, x=""):
    global bad; print("PASS" if ok else "FAIL", w, x, flush=True); bad += not ok
def work(n):
    """The slowest of n visits by an app, or what went wrong."""
    worst = 0
    for _ in range(n):
        t = time.time()
        try:
            c = Client(PORT, KEY, IP); c.s.settimeout(5); c.ok("status"); c.s.close()
        except (OSError, EOFError, AssertionError) as e: return f"{type(e).__name__} {e}"
        worst = max(worst, time.time() - t); time.sleep(.05)
    return round(worst, 2)
def fine(x): return not isinstance(x, str) and x < 2
def attackers(kind, who): return [subprocess.Popen(["ip", "netns", "exec", f"f{i}", sys.executable, os.path.abspath(__file__), "attack", kind]) for i in who]
def stop(l): [(p.kill(), p.wait()) for p in l]

sim.setup(20); sim.sh("ip addr add 10.99.0.254/24 brd + dev pfbr"); sim.start(0); time.sleep(8)
pid = subprocess.run("ip netns pids f0", shell=True, capture_output=True, text=True).stdout.split()[0]
threads = lambda: len(os.listdir(f"/proc/{pid}/task")); before = threads()
x = work(20); check("works undisturbed", fine(x), f"{x} s")
try: Client(PORT, b"\x01" * 32, IP).cmd("status"); x = False
except (OSError, EOFError): x = True
check("a wrong password gets no answer", x)
long = Client(PORT, KEY, IP); long.ok("status")
l = attackers("idle", range(1, 10)); time.sleep(5); n = threads(); check("they are really there, but not too many", before + 10 < n < before + 45, f"{before} -> {n} threads"); x = work(30); check("nine strangers hold idle connections", fine(x), f"{x} s"); stop(l)
l = attackers("noise", range(1, 10)); time.sleep(5); x = work(30); check("nine strangers send nonsense", fine(x), f"{x} s")
check("a connection opened before goes on", "ok" in long.cmd("status")); stop(l)
crowd = [Client(PORT, KEY, IP) for _ in range(3)]; [c.ok("status") for c in crowd]; x = work(5); check("several apps at once", fine(x), f"{x} s"); [c.s.close() for c in crowd]
u = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); r = random.Random(1)
for i in range(20000):
    k = r.random(); b = os.urandom(r.randrange(1, 1400))
    u.sendto(b"PFP1" + b if k < .4 else b"[" * r.randrange(4000) if k < .6 else b, (IP, SEARCH))
    if i % 200 == 0: time.sleep(.01)
time.sleep(1); u.settimeout(3); u.sendto(b'{"t":"probe"}', (IP, SEARCH)); check("20000 broken search messages", b'"here"' in u.recv(4096))
time.sleep(12); n = threads(); check("everything is cleared away", n <= before + 2, f"{before} -> {n}"); check("the frame never stopped", sim.procs[0].poll() is None)
sim.cleanup(); print("=== ALL PASSED" if not bad else f"=== {bad} FAILED"); sys.exit(bad)
