#!/bin/bash
# For a GitHub machine: starts an Android emulator and ten simulated frames, then has screens.py take the pictures.
# Usage: emulator.sh APP.apk FOLDER
set -e; cd "$(dirname "$0")/../.."; APK=$(realpath "$1"); mkdir -p "$2"; OUT=$(realpath "$2")
echo 'KERNEL=="kvm", GROUP="kvm", MODE="0666", OPTIONS+="static_node=kvm"' | sudo tee /etc/udev/rules.d/99-kvm.rules > /dev/null
sudo udevadm control --reload-rules; sudo udevadm trigger --name-match=kvm
sudo apt-get update -q > /dev/null; sudo apt-get install -yq --no-install-recommends python3-pil python3-cryptography iproute2 libheif1 fonts-dejavu-core > /dev/null
export PATH="$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/platform-tools:$ANDROID_HOME/emulator:$PATH"
export ANDROID_AVD_HOME=$HOME/.android/avd; mkdir -p "$ANDROID_AVD_HOME" # else the two tools look in different places
I='system-images;android-34;default;x86_64'; (yes || true) 2>/dev/null | sdkmanager --install emulator platform-tools "$I" > /dev/null
echo no | avdmanager create avd -n phone -k "$I" -d pixel_6 > /dev/null
nohup emulator -avd phone -no-window -no-audio -no-boot-anim -no-snapshot -gpu swiftshader_indirect > /tmp/emulator.log 2>&1 &
trap 'r=$?; [ $r = 0 ] || tail -n 25 /tmp/emulator.log /tmp/fleet.log; exit $r' EXIT
timeout 120 adb wait-for-device; timeout 300 sh -c 'until [ "$(adb shell getprop sys.boot_completed | tr -d "\r")" = 1 ]; do sleep 3; done'; echo "the emulator runs"
for s in window_animation_scale transition_animation_scale animator_duration_scale; do adb shell settings put global $s 0; done
(cd tests && exec sudo /usr/bin/python3 fleet_demo.py 1200) > /tmp/fleet.log 2>&1 & sleep 20
timeout 900 /usr/bin/python3 android/test/screens.py "$APK" "$OUT"
