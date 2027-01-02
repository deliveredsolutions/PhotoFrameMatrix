# Tests

- `cd ../frame && cargo test` - unit tests.
- `sim.py 200 40` - ten real frame processes on ten virtual network ports (root; put the x86-64 build into `bin/photoframe`).
- `touch.py` - what swipes and taps do, with frames hung three ways. `update_touch.py OLD.img NEW.pfu` - captions after an update, and touch through the kernel's driver.
- `strangers.py` - devices without the password try to keep the apps away from a frame. `password.py` - gives ten live frames a new password, one of them switched off.
- `pi_kernel.py OLD.img NEW.pfu DL WORK` - an update to, and life with, the Raspberry Pi's own kernel. Run it whenever `FW` in `os/fetch.sh` changes.
- `pi_cpu.py IMAGE UPDATE.pfu` - an update on a processor without crypto instructions, like the Pi 4's. Up to 1.4.1 frames could not install any update because of them.
- `lifecycle.py IMG GOOD.pfu BROKEN.pfu` - the real image in QEMU: first boot, NAS on/off, power cuts, updates, rollback.
- `failed_update.py OLD.img GOOD.pfu BROKEN.pfu` - updates that do not last: ignored by the Pi, cut off, unable to start. Each must say why.
- `wifi.py IMG` - joining WPA2, falling back, moving networks, with simulated radios.
- `manager_update.py IMG GOOD.pfu BROKEN.pfu` - the same updates driven by the manager's C# code (`Cli.cs`). `PF_CLIENT` runs them with the Android app's code instead (`CoreTest.kt`).
- `windows.sh` - the Windows app's sorting, status lights, forms and updates (with a small stand-in for GitHub), under Mono.
- `../android/test/run.sh` - the Android app against ten live frames (root, needs Samba). `CoreTest` checks protocol and rules, `UiTest` drives every
  screen on small stand-ins for the Android classes (`test/fake`).
- `../android/test/screens.py` - the real app on an Android emulator, with pictures of its screens. GitHub runs it for pull requests; the pictures are in the
  `android-pictures` file of the run. It does not replace a real phone.
  `NasTest` sends photos to a real Samba server (`nas.sh`), also when that is killed half-way.

The QEMU tests need Samba, `qemu-system-arm`, Python packages `cryptography`, `pillow`, `pillow-heif`, and a folder named in
`PF_QEMU_KERNEL` with a generic arm64 kernel (`vmlinuz.gz`) and its virtio, cifs and mac80211_hwsim modules (`extra.cpio.zst`).
QEMU has no Pi 4 bootloader, panel or Wi-Fi chip; `vm.py` imitates the bootloader's A/B choice.
