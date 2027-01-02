#!/bin/sh
# Collects everything build-image.py needs. Run as root on Ubuntu 24.04 (x86-64).
# Usage: fetch.sh FOLDER
set -e
# Raspberry Pi's kernel, boot firmware and Wi-Fi firmware are pinned to the versions that ran on real frames, so that a
# new build never brings a new kernel by surprise. To move on, set these to newer commits and try one frame first.
FW=5ae53961ff9a22870b45df22d8461469aedc939f   # raspberrypi/firmware, branch master: Linux 6.18.71 (its branch stable stands still since June 2026)
NF=c91cd2804cf7463aab913e7247c176049f16bbd6   # RPi-Distro/firmware-nonfree, branch bookworm
EE=21f50c3f080d2429ecb0d29f5a428ebb6c234dc8   # raspberrypi/rpi-eeprom
at() {  # REPOSITORY COMMIT FOLDER: that commit without its history or files
  rm -rf "$3"; git init -q "$3"; git -C "$3" remote add origin "https://github.com/$1"
  git -C "$3" config remote.origin.promisor true; git -C "$3" config remote.origin.partialclonefilter blob:none
  git -C "$3" fetch -q --depth 1 --filter=blob:none origin "$2"; git -C "$3" update-ref HEAD "$2"
}
D=${1:?folder}; mkdir -p "$D/debs" "$D/root" "$D/wifi" "$D/eeprom"; D=$(cd "$D" && pwd)

# --- build tools; arm64 packages come from ports.ubuntu.com
sed -i '/^Architectures:/d; s/^Types: deb$/Types: deb\nArchitectures: amd64/' /etc/apt/sources.list.d/ubuntu.sources
cat > /etc/apt/sources.list.d/ports.sources <<X
Types: deb
Architectures: arm64
URIs: http://ports.ubuntu.com/ubuntu-ports
Suites: noble noble-updates noble-security
Components: main universe restricted
Signed-By: /usr/share/keyrings/ubuntu-archive-keyring.gpg
X
dpkg --add-architecture arm64; apt-get update
apt-get install -y git rustc-1.91 cargo-1.91 libstd-rust-1.91-dev:arm64 gcc-aarch64-linux-gnu qemu-user-static \
  dosfstools mtools fdisk xz-utils zstd cpio kmod dotnet-sdk-8.0 mono-devel

# --- programs for the frame (security fixes arrive here: fetch again, rebuild, send the .pfu out)
cd "$D/debs"; rm -rf ./*.deb "$D/root"; mkdir "$D/root"
apt-get download libc6:arm64 libgcc-s1:arm64 libstdc++6:arm64 busybox-static:arm64 wpasupplicant:arm64 iw:arm64 \
  libnl-3-200:arm64 libnl-genl-3-200:arm64 libnl-route-3-200:arm64 libssl3t64:arm64 libdbus-1-3:arm64 libsystemd0:arm64 \
  libcap2:arm64 libgcrypt20:arm64 libgpg-error0:arm64 liblz4-1:arm64 liblzma5:arm64 libzstd1:arm64 libreadline8t64:arm64 \
  libtinfo6:arm64 libpcsclite1:arm64 e2fsprogs:arm64 libext2fs2t64:arm64 libcom-err2:arm64 libss2:arm64 libblkid1:arm64 \
  libuuid1:arm64 fdisk:arm64 libfdisk1:arm64 libsmartcols1:arm64 libheif1:arm64 libheif-plugin-libde265:arm64 \
  libde265-0:arm64 libsharpyuv0:arm64 zlib1g:arm64 wireless-regdb
for p in *.deb; do dpkg-deb -x "$p" "$D/root"; done

# --- Raspberry Pi kernel and boot firmware 
at raspberrypi/firmware $FW "$D/fw"
cd "$D/fw"; V=$(git ls-tree HEAD modules/ | awk '{print $4}' | grep 'v8+$')
git sparse-checkout init --no-cone
printf '%s\n' /boot/kernel8.img /boot/start4.elf /boot/fixup4.dat /boot/bcm2711-rpi-4-b.dtb '/boot/overlays/vc4-kms-*.dtbo' \
  /boot/overlays/overlay_map.dtb /boot/overlays/disable-bt.dtbo /boot/LICENCE.broadcom /boot/COPYING.linux "/$V/" > .git/info/sparse-checkout
git checkout -q --detach $FW

# --- Wi-Fi chip firmware
at RPi-Distro/firmware-nonfree $NF "$D/nf"
cd "$D/nf"; B=debian/config/brcm80211
git show HEAD:$B/cypress/cyfmac43455-sdio-standard.bin > "$D/wifi/brcmfmac43455-sdio.bin"
git show HEAD:$B/cypress/cyfmac43455-sdio.clm_blob > "$D/wifi/brcmfmac43455-sdio.clm_blob"
git show HEAD:$B/brcm/brcmfmac43455-sdio.txt > "$D/wifi/brcmfmac43455-sdio.txt"
for x in bin clm_blob txt; do git show HEAD:$B/brcm/brcmfmac43456-sdio.$x > "$D/wifi/brcmfmac43456-sdio.$x"; done  # other board revisions

# --- bootloader, used only on boards whose own is older than November 2022
at raspberrypi/rpi-eeprom $EE "$D/ee"
cd "$D/ee"
git show HEAD:firmware-2711/default/pieeprom-2026-05-17.bin > "$D/eeprom/pieeprom.upd"
git show HEAD:firmware-2711/default/recovery.bin > "$D/eeprom/recovery.bin"

# --- what exactly went in, and where its source code is
{ echo "Third-party software in the photo frame system image, and where to get its source code."
  echo; echo "Linux kernel          https://github.com/raspberrypi/linux/tree/$(git -C "$D/fw" show HEAD:extra/git_hash)"
  echo "Boot firmware         https://github.com/raspberrypi/firmware/tree/$FW"
  echo "Wi-Fi firmware        https://github.com/RPi-Distro/firmware-nonfree/tree/$NF"
  echo "Bootloader            https://github.com/raspberrypi/rpi-eeprom/tree/$EE"
  echo "Rust libraries        frame/Cargo.lock in this repository"
  echo; echo "Ubuntu packages (source package and version):"
  for p in "$D"/debs/*.deb; do dpkg-deb -W --showformat='${source:Package} ${source:Version}\n' "$p"; done | sort -u |
    while read -r n v; do printf '%-21s https://launchpad.net/ubuntu/+source/%s/%s\n' "$n" "$n" "$v"; done
} > "$D/SOURCES.txt"
echo "ready: $D"
