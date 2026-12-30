#!/bin/sh
# Gets the Kotlin compiler. Usage: fetch-kotlin.sh FOLDER   (then use FOLDER/kotlinc)
set -e
V=1.9.25; SUM=6ab72d6144e71cbbc380b770c2ad380972548c63ab6ed4c79f11c88f2967332e
mkdir -p "${1:?folder}"; cd "$1"
curl -fsSL --retry 3 -o kotlin.zip "https://github.com/JetBrains/kotlin/releases/download/v$V/kotlin-compiler-$V.zip"
echo "$SUM  kotlin.zip" | sha256sum -c -; rm -rf kotlinc; unzip -q kotlin.zip; rm kotlin.zip
