#!/usr/bin/env python3
"""Makes frame/assets/places.gz, the town list for captions, from GeoNames (CC BY 4.0).
Usage: make-places.py FOLDER_OF_GEONAMESCACHE_DATA   (pip download geonamescache, unpack, .../geonamescache/data)"""
import gzip, json, os, sys, unicodedata
from fontTools.ttLib import TTFont
A = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../frame/assets/")
known = set(TTFont(A + "DejaVuSans.ttf").getBestCmap())
def show(s):  # only letters the frame can draw
    s = unicodedata.normalize("NFC", " ".join(s.split()))
    if any(ord(c) not in known for c in s): s = "".join(c for c in unicodedata.normalize("NFKD", s) if ord(c) in known and not unicodedata.combining(c))
    return s
D = sys.argv[1]
cs = json.load(open(D + "/countries.json")); ps = json.load(open(D + "/cities500.json")).values()
out = [f"#{c}\t{show(v['name'])}" for c, v in sorted(cs.items())]
out += sorted(f"{show(p['name'])}\t{p['countrycode']}\t{p['latitude']:.3f}\t{p['longitude']:.3f}\t{p['population']}" for p in ps if show(p["name"]))
with open(A + "places.gz", "wb") as f: f.write(gzip.compress("\n".join(out).encode(), 9, mtime=0))
print(len(out), "lines,", os.path.getsize(A + "places.gz"), "bytes")
