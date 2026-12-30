#!/bin/sh
# Builds everything. First time: os/fetch.sh ~/pf-dl   Then: ./build.sh 1.0.1 ~/pf-dl ./out
set -e
V=${1:?version}; DL=$(cd "${2:?download folder}" && pwd); mkdir -p "${3:?output folder}"; OUT=$(cd "$3" && pwd)
cd "$(dirname "$0")"
export PATH=/usr/lib/rust-1.91/bin:$PATH
(cd frame && cargo test --locked && cargo build --locked --release --target aarch64-unknown-linux-gnu)
VERSION=$V manager/build.sh "$OUT/PhotoFrameManager.exe"
python3 os/build-image.py --version "$V" --dl "$DL" --app frame/target/aarch64-unknown-linux-gnu/release/photoframe --out "$OUT"
rm -f "$OUT/photoframe-$V.img"; cp "$DL/SOURCES.txt" "$OUT/"
