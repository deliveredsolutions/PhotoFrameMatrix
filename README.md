# Photo frames

Ten Raspberry Pi 4 photo frames, kept in step without a server.

| File | What it is for |
|---|---|
| `photoframe-1.1.0.img.xz` | Write this to each SD card once |
| `PhotoFrameManager.exe` | Windows app: prepares cards, finds frames, changes settings, installs updates |
| `PhotoFrames.apk` | Android app with the same functions, plus sending photos to the NAS. Android 8 or newer |
| `photoframe-1.1.0.pfu` | The same version as an update file. Not needed for the first installation |
| `photoframe-...-card.zip` | The same version for copying onto a card by hand |

> **Frames with version 1.4.1 or older cannot install updates over the network:** the upload reaches 100 %, then "The connection was lost". Update them once through the SD card, see *Update a card on a PC*. From 1.4.2 on, updates over the network work.

> `10.10.1.254` is the built-in default for the NAS. Enter your own folder when preparing a card.

## Set-up

**Start with one frame.** The panel, touch and Wi-Fi chip could not be tested without the hardware.

### 1. Network

- Wi-Fi security **WPA2** (not WPA3-only).
- **Client/device isolation off** on the frames' SSID. The frames talk to each other to avoid showing the same photo.
- If the frames' VLAN is firewalled:

| From | To | Allow |
|---|---|---|
| Frames | NAS 10.10.1.254 | TCP 445 |
| Phone, for *Add photos* | NAS 10.10.1.254 | TCP 445 |
| Your PC and phone | Frames | TCP 47810, UDP 47800 |

The frames need no internet access.

### 2. NAS

- Folders `photoframe\landscape` and `photoframe\portrait`. Subfolders are fine.
- A QNAP user with **read-only** access to that share.
- SMB 2 or newer (the QNAP default).
- JPEG, PNG, HEIC, WebP, TIFF, BMP and GIF (first picture) are shown. QNAP's own `@` and `.` folders are skipped.

### 3. SD cards

1. In Raspberry Pi Imager choose *Use custom* and pick `photoframe-1.1.0.img.xz`. Say **no** to applying OS customisation settings.
2. Take the card out and put it back in. Several drives appear. If Windows offers to format one, choose **Cancel**.
3. Open `PhotoFrameManager.exe`. Windows may warn that the publisher is unknown, because the app is not signed: *More info > Run anyway*.
4. The first time, the app makes a fleet password. Keep a copy of it.
5. **Prepare SD card**: name, orientation, panel type, NAS user, Wi-Fi. *Write to SD card*. The form then moves on to the next name.
6. Eject, insert, switch on. The first start restarts once or twice by itself.

Windows shows up to three drives per card; only `FRAMESETUP` matters, and the manager finds it by itself.

**Picture upside down?** Change *Mounting* in *Settings*.

**Panel type** is on the label or the order. Waveshare sells several 10.1" DSI panels that need different drivers. If the screen stays dark, the frame still joins the network: correct *Panel type* in *Settings* and it restarts with the new one.

### 4. Find the frames

Open the manager. If your PC is on another VLAN, enter the frames' network under *Also search in*, for example `10.10.20.0/24`.

### 5. Android app (optional)

1. Copy `PhotoFrames.apk` to the phone and tap it. Allow installing from that source when asked.
2. On recent Samsung phones *Settings > Security and privacy > Auto Blocker* prevents this. Switch it off, install, switch it on again. The same goes for a newer version of the app.
3. Enter the **same fleet password** as in the Windows app.
4. If the phone is on another VLAN: menu, *Networks to search*, and enter the frames' network.

Tap a frame for its details and actions. Hold one to select several. *Add photos*, *SD card* and *Updates* are along the bottom; search, sorting, networks and the fleet password are in the menu at the top.

**Adding photos from the phone**

1. On the QNAP, create a user that may **read and write** the photo share. Leave the frames' own user read-only.
2. Tap *Add photos*. The first time, enter that user. The app checks both folders before it saves.
3. Pick photos and tap *Add*. Upright photos go to the portrait folder, the others to landscape; you can also send them all to one.

From Gallery or Google Photos: *Share*, then *Add to photo frames*.

- **NAS off:** the photos wait on the phone and are sent when it is back. The app tries when you open it and about every 15 minutes on Wi-Fi. Android may stretch that to save battery.
- **Nothing is overwritten:** a different photo with the same name becomes `name (2).jpg`. The very same photo is not stored twice under its name.
- Photos go up unchanged, including the place where they were taken if the phone passes that on. Videos and raw files are left out.
- The NAS must allow SMB 2 or 3 without *SMB encryption* being compulsory for the share.

**Everything else**

- **Updates:** copy the `.pfu` file to the phone first. Keep the app open and the phone on Wi-Fi until all frames are done.
- **SD cards:** write the image on a PC. The app can then put the settings on the card through a USB card reader, if the phone shows the `FRAMESETUP` drive. If it does not, use the Windows app.
- **Settings are per device:** networks to search and the values for the next card are not shared with the Windows app.

## Everyday use

- **Power switch:** switch off at any time. The system runs from memory; only the photo cache is written to the card.
- **NAS off:** the slideshow carries on from the card. The frame checks for the NAS every minute, and for new photos every 15 minutes while it is on.
- **Photos deleted on the NAS** disappear from the frames after the next check. An empty folder is ignored, in case the NAS volume is not mounted.
- **Lights in the manager:** green is fine, yellow is online but needs attention (the text says why), red is not reachable. A NAS that is switched off does not turn a frame yellow.
- **Touch:** swipe left for the next photo, right for the previous one. Tap to pause, tap again to carry on; a swipe also ends the pause, and so does an hour. Hold a finger on the panel for five seconds for the info screen, tap to close it.
- **Swiping back** leaves out photos that another frame is showing at that moment or that were deleted. It reaches back to when the frame was switched on, 100 photos at most.
- **Caption:** where and when a photo was taken, for example "Porto, Portugal · August 2019". Your own country is left out. Choose date, place, both or neither under *Settings > Caption*.
- **Settings:** select one or several frames, *Settings*. Only fields you change are sent.
- **Wrong Wi-Fi details:** the frame returns to the last network that worked.

## Updates

**The apps** look for a newly published version on GitHub when they start and every four hours after that.

- **Windows:** the new version is downloaded in the background. *Restart to update* changes over at once; otherwise that happens the next time you start the app. If Windows refuses the new file, the old one stays in use.
- **Android:** tap *Update this app*. The first time, Android asks you to allow the app to install updates. On Samsung phones *Auto Blocker* must be off.

**The frames** never update by themselves, and need no internet access. When a frame is behind the published version, both apps offer *Update ... frames*. The app downloads the update and passes it on. One frame goes first; the others follow only if that worked. Frames that are switched off are left out and named.

**Update a card on a PC.** Needed once for frames with 1.4.1 or older. Settings and photos stay.
1. Unpack `photoframe-<version>-card.zip` on the PC. Switch the frame off and put its card into the PC. If Windows offers to format something, cancel.
2. Two drives are called *FRAME-SYS*. Copy everything from the unpacked folder onto the first one and replace the files there. Leave the second one alone: it still holds the old version.
3. Eject the card, put it back and switch the frame on. If the app still shows the old version, do the same with the second drive.

*Install update* takes a `.pfu` file instead, for instance from a draft release. Frames are updated one at a time. Each writes the new version next to the old one, starts it on trial, and keeps it only if picture and network work. Otherwise, or if power is cut, the old version returns. If one frame fails, the rest are not touched.

Do not switch the frames off for about two minutes after an update; the update would be undone (harmless, just repeat it).

## If something is wrong

| What you see | What to do |
|---|---|
| Dark screen, frame is in the manager | The *Status* column names the problem. Check *Panel type* in *Settings*, the panel's 5 V power and the ribbon; *Log* has the details |
| Dark screen, not in the manager | Prepare the card again; check the Wi-Fi name and password |
| "Connecting to Wi-Fi" stays | WPA2? Within range? Put the card into the PC and use *Prepare SD card* again; photos are kept |
| The *NAS* tile says *Offline* though it is on | Firewall rule for TCP 445 from the frames' VLAN |
| "NAS refused the username or password" | Check the QNAP user's rights to the share |
| Same photo on two frames | Client isolation is on, so the frames cannot hear each other |
| "Uses a different fleet password" | Enter the password used when that card was prepared. If the password has just been changed while this frame was off: Windows app, *Password*, and let it have the new one |
| "No updates: the Pi's bootloader is older..." | The automatic bootloader upgrade failed. Use Raspberry Pi Imager > *Misc utility images > Bootloader* on a spare card |
| No captions after an update to 1.1.0 | The frame has to look at the photos on the NAS once more. Switch the NAS on and wait a few minutes |
| "Low power", yellow light | The supply voltage dropped within the last day. Use the official 5.1 V / 3 A supply and a short, thick cable. Low power also makes updates fail |
| How many volts does a frame get? | A Pi 4 cannot measure that; it only notices when the supply falls below about 4.63 V. *Power* in the Windows list, and *Supply voltage* in a frame's details, show whether and when that happened since the frame was switched on. For the real value, measure between pins 2 and 6 of the Pi with a multimeter |
| "Update to ... failed" | *Log* has a part *The update that did not last*, with the new version's own log. "Never started" means that the Pi did not get as far as the new system |
| Swipes do nothing or go the wrong way | *Log* has a line for every swipe and says how it was understood |
| A few photos missing | *Log* lists files that could not be read |

**Report on the card:** a frame without a working panel or network writes `frame-report.txt` to the card's `FRAMESETUP` drive about a minute after it starts. It holds no passwords.

## How it works

- **System:** Raspberry Pi's own kernel plus a 14 MB RAM disk with BusyBox, wpa_supplicant and one Rust program. No desktop, no browser, no package manager.
- **No duplicates:** a frame claims a photo, and every frame it can reach must agree before it is shown. If a frame cannot be reached, each side only uses photos that a fixed rule assigns to it, so they cannot collide. This needs clearly more photos than frames; about 100 per folder is comfortable. With a handful of photos and no network, a repeat is possible.
- **Captions:** the date comes from the camera, or from a file name such as `IMG-20190812-WA0003.jpg`. The place is the nearest town within 30 km of the position stored in the photo, looked up in a list on the frame itself; nothing is sent anywhere. Photos without this information have no caption. Town list: GeoNames (geonames.org), CC BY 4.0.
- **Cache:** photos are scaled to the panel before they are stored, so a 32 GB card holds tens of thousands.
- **Security:** settings and updates are encrypted and authenticated with the fleet password. Use one made by the Windows app: a short one or a word could be worked out by somebody on the frames' network. *Password* in the Windows app changes it on all frames. The Wi-Fi and NAS passwords are stored readable on the SD card, so use a NAS account that can only read these photos.
- **Card layout:** 1 settings and rescue system, 2 and 3 system A and B, 4 photos.
- **Old boards:** A/B updates need a Pi bootloader from November 2022 or later. A frame with an older one upgrades it once, with Raspberry Pi's own procedure.

## Building a new version

On Ubuntu 24.04:

    sudo os/fetch.sh ~/pf-dl            # first time, and to pick up security fixes
    ./build.sh 1.1.0 ~/pf-dl ./out      # makes .img.xz, .pfu and .exe

`frame/` is the frame program, `manager/` the Windows app, `android/` the Android app, `os/` the system image, `tests/` the ten-frame simulation and the emulator tests.

The Android app is built separately, with Ubuntu's packages `aapt apksigner zipalign dalvik-exchange libandroid-23-java openjdk-17-jdk-headless zip`:

    android/fetch-kotlin.sh ~                                                  # Kotlin 1.9 compiler
    android/build.sh PhotoFrames.apk 1.3 10300 photo-frames.p12 password.txt   # version, build number, signing key

Raise the build number each time and sign with the same key. Android refuses an update signed with another key; the app would have to be removed first.

### On GitHub

**Build** runs for every change to `main` and every pull request. It compiles everything and runs the tests, including ten simulated frames. The finished files are at the bottom of each run's page. The Android app there is signed with a throwaway key and does not install over a released one.

**Release** makes a version for everyday use:

1. *Actions > Release > Run workflow*, enter a version such as `1.2.0`. All parts get this version.
2. After about 20 minutes a **draft** appears under *Releases*. Try the `.pfu` on one frame.
3. Publish the draft, or delete it. **Publishing is what makes the apps offer it**; they do not see drafts or versions such as `1.3.0-beta`.

It needs two repository secrets, under *Settings > Secrets and variables > Actions*: `ANDROID_KEYSTORE_BASE64` (the `.p12` signing key as base64) and `ANDROID_KEYSTORE_PASSWORD`. In PowerShell this puts the first one on the clipboard:

    [Convert]::ToBase64String([IO.File]::ReadAllBytes("$PWD\photo-frames.p12")) | Set-Clipboard

The kernel and firmware are pinned in `os/fetch.sh`. Ubuntu's packages are always the latest, so a new release also brings their security fixes. The tests that start the real image in an emulator (`tests/README.md`) do not run on GitHub.

## Licence

[MIT](LICENSE), except for the third-party material below.

## Third-party material in this repository

- `frame/assets/DejaVuSans.ttf`: DejaVu fonts, licence in `frame/assets/DejaVuSans-LICENSE.txt`.
- `frame/assets/places.gz`: town names and positions from [GeoNames](https://www.geonames.org), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), shortened and repacked by `os/make-places.py`.

The system image also contains software that `os/fetch.sh` downloads (Raspberry Pi kernel and firmware, BusyBox, wpa_supplicant and others), each under its own licence.
