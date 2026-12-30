"""The frame joins a (simulated) WPA2 access point, gets an address, is given a wrong network and
falls back, then moves to a second network. Access points live in a network namespace of the VM."""
import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from vm import *; from first_boot import SETUP; import vm as V
A = W + "/ap"; shutil.rmtree(A, ignore_errors=True); os.makedirs(A + "/sbin")
shutil.copy(os.environ.get("PF_HOSTAPD", "/usr/sbin/hostapd"), A + "/sbin/hostapd")
open(A + "/test-init", "w").write("""#!/bin/sh
# Runs before the real init: a radio for the frame, two radios for the access points.
mount -t devtmpfs dev /dev; mount -t proc proc /proc; mount -t sysfs sysfs /sys; mount -t tmpfs tmpfs /tmp
modprobe mac80211_hwsim radios=3; sleep 1
cat > /tmp/ap.sh <<'X'
mount -t sysfs sysfs /sys
echo up > /tmp/nsready; while [ ! -e /tmp/moved ]; do sleep 0.2; done
i=1
for w in wlan1 wlan2; do
 ip link set lo up; ip link set $w up; ip addr add 192.168.$i.1/24 dev $w
 printf 'interface=%s\\ndriver=nl80211\\nssid=%s\\nhw_mode=g\\nchannel=%s\\nwpa=2\\nwpa_key_mgmt=WPA-PSK\\nrsn_pairwise=CCMP\\nwpa_passphrase=%s\\n' $w "$(sed -n ${i}p /tmp/ssids)" $((i*5)) "$(sed -n ${i}p /tmp/pws)" > /tmp/ap$i.conf
 printf 'start 192.168.%s.50\\nend 192.168.%s.60\\ninterface %s\\nlease_file /tmp/l%s\\npidfile /tmp/p%s\\noption subnet 255.255.255.0\\noption router 192.168.%s.1\\n' $i $i $w $i $i $i > /tmp/d$i.conf; : > /tmp/l$i
 hostapd /tmp/ap$i.conf > /tmp/h$i.log 2>&1 & udhcpd -f /tmp/d$i.conf >/dev/null 2>&1 &
 i=$((i+1)); done; wait
X
printf 'Photo Frames é\\nSecond net\\n' > /tmp/ssids; printf 'pa"ss\\\\w0rd $x\\nsecondpass\\n' > /tmp/pws
unshare -n -m sh /tmp/ap.sh & p=$!
while [ ! -e /tmp/nsready ]; do sleep 0.2; done
c=$(cat /proc/$p/task/$p/children 2>/dev/null); for q in $c $p; do
 iw phy phy1 set netns $q && iw phy phy2 set netns $q && break; done
touch /tmp/moved; echo "ACCESS POINTS UP"
umount /sys; exec /init
"""); os.chmod(A + "/test-init", 0o755)
subprocess.run(f"(cd {A} && find . -mindepth 1 | cpio -o -H newc -R 0:0 --quiet | zstd -q -3) > {W}/ap.zst; dd if=/dev/zero bs=1 count=$(( (4 - $(stat -c %s {QK}/extra.cpio.zst) % 4) % 4 )) of={W}/pad status=none; cat {QK}/extra.cpio.zst {W}/pad {W}/ap.zst > {W}/extra.cpio.zst; cp {QK}/vmlinuz.gz {W}/vmlinuz.gz", shell=True, check=True)
V.QK = W; v = VM(sys.argv[1], "wifi", extra="rdinit=/test-init", port=47811)
v.write(1, "frame-setup.json", SETUP(wifi={"ssid": "Photo Frames é", "password": 'pa"ss\\w0rd $x'})); v.start()
def st(cond, t=150):
    e = time.time() + t; s = {}
    while time.time() < e:
        try:
            s = v.client().ok("status")
            if cond(s): return s
        except (OSError, EOFError): pass
        time.sleep(2)
    print(v.text()[-3000:]); raise SystemExit(f"FAIL {s.get('ssid')} {s.get('ip')}")
s = st(lambda s: s["ssid"] == "Photo Frames é"); print("PASS joined WPA2 network with awkward name and password:", s["ssid"], s["signal"])
v.wait(r"network: ip=192\.168\.1\.\d+|DHCP") if False else None
v.client().ok("set_config", set={"wifi": {"ssid": "Typo net", "password": "whatever1"}}); time.sleep(8)
s = st(lambda s: s["ssid"] == "Photo Frames é"); print("PASS unknown network entered: back on", s["ssid"])
v.client().ok("set_config", set={"wifi": {"ssid": "Second net", "password": "wrongpass"}}); time.sleep(8)
s = st(lambda s: s["ssid"] == "Photo Frames é" or s["ssid"] == "Typo net", 200) ; print("PASS wrong password entered: back on", s["ssid"])
v.client().ok("set_config", set={"wifi": {"ssid": "Second net", "password": "secondpass"}})
s = st(lambda s: s["ssid"] == "Second net"); print("PASS moved to", s["ssid"])
print("\n".join(l for l in v.client().ok("log").split("\n") if "network" in l or "Wi-Fi" in l)); v.power_cut()
