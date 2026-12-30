#!/bin/sh
# Builds the Android app without Android Studio, from tools Ubuntu packages plus the Kotlin compiler.
# Usage: build.sh OUT.apk VERSION_NAME VERSION_CODE KEYSTORE KEYSTORE_PASSWORD_FILE [KOTLINC_FOLDER]   (fetch-kotlin.sh gets that folder)
set -e
cd "$(dirname "$0")"; OUT=$1 NAME=$2 CODE=$3 KS=$4 PW=$5 KT=${6:-${KOTLINC:-$HOME/kotlinc}}
SDK=/usr/lib/android-sdk/platforms/android-23/android.jar; SRC=app/src/main; W=build; rm -rf $W; mkdir -p $W
export JAVA_HOME=${JAVA_HOME:-/usr/lib/jvm/java-17-openjdk-amd64}
# Classes instead of invokedynamic: Android has no LambdaMetafactory and the packaged dx does not translate it.
# For the same reason Kotlin 1.9: from 2.0 on, the standard library itself uses invokedynamic for its lambdas.
mkdir $W/stubs; "$JAVA_HOME/bin/javac" -nowarn -source 8 -target 8 -bootclasspath $SDK -d $W/stubs $(find stubs -name '*.java') 2>/dev/null
"$KT/bin/kotlinc" -nowarn -jvm-target 1.8 -Xlambdas=class -Xsam-conversions=class -Xstring-concat=inline -no-jdk -no-reflect \
  -classpath $SDK:$W/stubs -d $W/app.jar $SRC/kotlin
cp "$KT/lib/kotlin-stdlib.jar" $W/stdlib.jar; zip -q -d $W/stdlib.jar 'META-INF/*' '*.kotlin_metadata' '*.kotlin_builtins'
dalvik-exchange --dex --min-sdk-version=26 --output=$W/classes.dex $W/app.jar $W/stdlib.jar
aapt package -f -M $SRC/AndroidManifest.xml -S $SRC/res -I $SDK --min-sdk-version 26 --target-sdk-version 34 --version-name "$NAME" --version-code "$CODE" -F $W/raw.apk
(cd $W && aapt add raw.apk classes.dex >/dev/null)
zipalign -f 4 $W/raw.apk $W/aligned.apk
apksigner sign --ks "$KS" --ks-pass "file:$PW" --min-sdk-version 26 --out "$OUT" $W/aligned.apk
apksigner verify --min-sdk-version 26 "$OUT" && ls -la "$OUT"
