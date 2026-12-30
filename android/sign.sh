#!/bin/bash
# Signs the app with the real key, taken from $KEY (base64 of the .p12 file) and $KS_PASSWORD. Usage: sign.sh IN.apk OUT.apk
set -euo pipefail
# Phones only accept an update signed with the same key as the installed app.
WANT=2b3b45b8d77078d01f072fe3fd9926aa1201975bf295614ed8d47511825bd33e
S=$(command -v apksigner || ls "${ANDROID_HOME:-/usr/local/lib/android/sdk}"/build-tools/*/apksigner | sort -V | tail -1)
K=$(mktemp); trap 'rm -f "$K"' EXIT; chmod 600 "$K"
tr -d '[:space:]' <<< "$KEY" | base64 -d > "$K" || { echo "::error::ANDROID_KEYSTORE_BASE64 is not valid base64"; exit 1; }
KS_PASSWORD=$(tr -d '\r\n' <<< "$KS_PASSWORD"); export KS_PASSWORD
"$S" sign --ks "$K" --ks-type PKCS12 --ks-pass env:KS_PASSWORD --min-sdk-version 26 --v4-signing-enabled false --out "$2" "$1"
cert=$("$S" verify --min-sdk-version 26 --print-certs "$2" 2>&1) || { echo "$cert"; exit 1; }
if [[ $cert != *"$WANT"* ]]; then
  rm -f "$2"; echo "::error::This is not the key that earlier versions of the app were signed with"; exit 1
fi
echo "signed: $2"
