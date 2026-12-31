#!/usr/bin/env python3
"""Changes the fleet password of ten live frames with the Windows app's code, while one of them is switched off. Needs root, Mono and xvfb."""
import json, os, shutil, subprocess, sys, time
import sim, vm
from sim import W
H = os.path.dirname(os.path.abspath(__file__)); T = "/tmp/pfpassword"; shutil.rmtree(T, ignore_errors=True); os.makedirs(T)
subprocess.run([H + "/../manager/build.sh", T + "/t.exe", "-target:exe", "-main:PasswordTest", "Core.cs", "Releases.cs", "Theme.cs", "Forms.cs", "AssemblyInfo.cs", "../tests/PasswordTest.cs"], check=True)
def app(step):
    p = subprocess.Popen(["timeout", "170", "xvfb-run", "-a", "mono", T + "/t.exe", step, "10.99.0.0/28"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, env=dict(os.environ, HOME=T, LC_ALL="C.UTF-8"))
    out = ""
    for l in p.stdout:
        if l.strip() == "KILL": sim.kill(9); time.sleep(1); p.stdin.write("\n"); p.stdin.flush(); continue
        print(l, end="", flush=True); out += l
    p.wait(); return "ALL PASSED" in out and "FAIL" not in out
sim.setup(60); sim.sh("ip addr add 10.99.0.254/24 brd + dev pfbr")
for i, n in enumerate("Hall Kitchen Landing Lounge Study Stairs Bedroom Dining Office Snug".split()):
    f = f"{W}/f{i}/data/config.json"; c = json.load(open(f)); c.update(name=n, fleet_key=vm.KEY.hex()); json.dump(c, open(f, "w")); sim.start(i)
sim.T0 = time.time(); time.sleep(12)
ok = app("first"); sim.start(9); time.sleep(8); ok &= app("second"); time.sleep(8)
peers = [len(vm.Client(47810, __import__("hashlib").pbkdf2_hmac("sha256", b"k4mw-9xqe-pt37-hvc2", b"photo-frame-fleet-v1", 200000), f"10.99.0.{i+1}").ok("status")["peers"]) for i in range(10)]
good = peers == [9] * 10; print("PASS" if good else "FAIL", "all frames talk to each other again", peers); ok &= good
sim.cleanup(); print("=== ALL PASSED" if ok else "=== FAILED"); sys.exit(not ok)
