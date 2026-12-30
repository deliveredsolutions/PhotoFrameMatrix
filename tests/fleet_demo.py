"""Ten live frames with sensible names, reachable from this machine, for trying the manager."""
import sim, vm, json, time, sys, random
from PIL import Image
sim.setup(140); sim.sh("ip addr add 10.99.0.254/24 brd + dev pfbr")
names = ["Hall", "Kitchen", "Landing", "Lounge", "Study", "Stairs", "Bedroom", "Dining room", "Office", "Snug"]
for i in range(10):
    json.dump(dict(name=names[i], fleet_key=vm.KEY.hex(), orientation="landscape" if i < 6 else "portrait", nas=dict(path=sim.W + "/nas", username="frames"),
        wifi=dict(ssid="PhotoFrames", password="something")), open(f"{sim.W}/f{i}/data/config.json", "w")); sim.start(i, [52, 49, 55, 47, 61, 50, 58, 83, 46, 54][i])
time.sleep(float(sys.argv[1])); sim.cleanup()
