#!/usr/bin/env python3
"""Opens the real app on a running Android emulator, against the ten simulated frames, and takes pictures of its screens.
Usage: screens.py APP.apk FOLDER. The frames (tests/fleet_demo.py) and the emulator must be running."""
import re, subprocess, sys, time, xml.etree.ElementTree as ET
APK, OUT = sys.argv[1:3]
P = "photoframe.manager"

def adb(*a, raw=False):
    r = subprocess.run(["adb", *a], capture_output=True, timeout=90)
    return r.stdout if raw else r.stdout.decode(errors="replace")

def nodes():
    for _ in range(5):
        adb("shell", "uiautomator", "dump", "/sdcard/ui.xml")
        x = adb("exec-out", "cat", "/sdcard/ui.xml")
        try: return [n.attrib for n in ET.fromstring(x[x.index("<?xml"):]).iter("node")]
        except (ValueError, ET.ParseError): time.sleep(1)
    raise SystemExit("the screen cannot be read")

def find(text, wait=20, exact=True, last=False):
    end = time.time() + wait
    while True:
        n = nodes(); hit = [x for x in n if (x["text"] == text or x["content-desc"] == text if exact else text in x["text"])]
        if hit: return hit[-1 if last else 0]
        if time.time() > end:
            shot("failed"); raise SystemExit(f"FAIL: \"{text}\" is not on the screen. There is: " + " | ".join(x["text"] for x in n if x["text"]))
        time.sleep(1)

def centre(n):
    a, b, c, d = map(int, re.findall(r"\d+", n["bounds"])); return str((a + c) // 2), str((b + d) // 2)
def tap(text, **k): adb("shell", "input", "tap", *centre(find(text, **k))); time.sleep(1.2)
def hold(text): x, y = centre(find(text)); adb("shell", "input", "swipe", x, y, x, y, "900"); time.sleep(1)
def write(s): adb("shell", "input", "text", s.replace(" ", "%s")); time.sleep(0.5)
def back(): adb("shell", "input", "keyevent", "4"); time.sleep(1)
def shot(name): time.sleep(0.8); open(f"{OUT}/{name}.png", "wb").write(adb("exec-out", "screencap", "-p", raw=True)); print("picture:", name, flush=True)
SWIPE = ["1700", "500", "600"]
def swipe_up(): adb("shell", "input", "swipe", "500", *SWIPE, "700"); time.sleep(1.2)
def scroll_to(text): # the names are also in the chart at the top, in small letters
    for _ in range(12):
        swipe_up()
        if any(n["text"] == text for n in nodes()) and not any(n["text"] == "Photos" for n in nodes()): return

print(adb("install", "-r", APK)); adb("logcat", "-c")
adb("shell", "am", "start", "-n", f"{P}/.MainActivity")
find("Fleet password", 60); shot("password")
write("test fleet"); tap("Continue"); shot("weak"); tap("OK"); find("No frames found", 60, exact=False)
shot("empty")
tap("More options"); shot("menu"); tap("Networks to search...")
write("10.99.0.0/28"); tap("Search", last=True); find("10 frames found", 40, exact=False)
time.sleep(12) # the first answers of all frames
shot("frames"); swipe_up(); shot("frames-end")
tap("Frames", last=True); tap("Hall", last=True); find("Show name on frame"); shot("details")
tap("Settings"); find("Settings of Hall"); shot("settings"); tap("Fill the screen unless much would be cut off"); shot("select"); back(); tap("Cancel")
scroll_to("Study")
for n in ("Snug", "Study"): hold(n)
shot("selected"); tap("Actions for 2 frames"); shot("actions"); tap("Restart"); shot("question"); tap("Cancel"); tap("Clear")
tap("SD card"); find("Prepare SD card"); shot("card"); tap("Cancel")
tap("Add photos"); find("NAS for photos"); shot("nas"); tap("Cancel")
adb("shell", "input", "keyevent", "3"); time.sleep(2); swipe_up(); find("Photo Frames", 15); shot("apps"); adb("shell", "am", "start", "-n", f"{P}/.MainActivity"); time.sleep(2)
adb("shell", "settings", "put", "system", "font_scale", "1.3"); time.sleep(4); tap("Frames", last=True); shot("large-text"); tap("Dining room", last=True); shot("large-details"); back()
adb("shell", "settings", "put", "system", "font_scale", "1.0"); adb("shell", "wm", "size", "2400x1080"); time.sleep(4); shot("sideways"); SWIPE[:] = ["750", "500", "450"] # turning the screen has no effect on the emulator
scroll_to("Hall"); tap("Hall", last=True); shot("sideways-details")
crash = [l for l in adb("logcat", "-d", "-s", "AndroidRuntime:E").splitlines() if "AndroidRuntime" in l]
print("\n".join(crash)); sys.exit("FAIL: the app crashed" if any(P in l for l in crash) else 0)
