"""The manager's own C# code installs a good and a broken update on an emulated frame."""
import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from vm import *; from first_boot import SETUP
v = VM(sys.argv[1], "mgr", port=47812); v.write(1, "frame-setup.json", SETUP()); v.start(); v.wait("sync:"); time.sleep(5)
for f, x in ((sys.argv[2], ""), (sys.argv[3], "pf.guard=60")):
    p = subprocess.Popen([*os.environ.get("PF_CLIENT", "mono /tmp/cli.exe").split(), "test fleet", "install", "47812", f]); v.extra = x
    while p.poll() is None:
        if v.p.poll() is not None: v.ended(); v.start(); v.extra = ""
        time.sleep(.5)
v.power_cut()
