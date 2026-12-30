#!/bin/sh
# Builds the app and runs both tests against ten live frames. Needs root, see ../../tests/README.md.
cd "$(dirname "$0")/.."; KT=${KT:-/home/claude/dl/kt19/kotlinc}; J=/usr/share/java/com.android.json-android-10.0.0.jar; SDK=/usr/lib/android-sdk/platforms/android-23/android.jar
export JAVA_HOME=${JAVA_HOME:-/usr/lib/jvm/java-17-openjdk-amd64}; W=$(mktemp -d); mkdir $W/fake
$JAVA_HOME/bin/javac -nowarn -d $W/fake $(find test/fake -name '*.java') 2>/dev/null
mkdir $W/stubs; $JAVA_HOME/bin/javac -nowarn -d $W/stubs -classpath $SDK $(find stubs -name '*.java') 2>/dev/null
$KT/bin/kotlinc -nowarn -jvm-target 1.8 -no-jdk -no-reflect -classpath $SDK:$W/stubs -d $W/app.jar app/src/main/kotlin || exit 1
$KT/bin/kotlinc -nowarn -classpath $W/app.jar:$W/fake:$J -d $W/ui.jar test/UiTest.kt || exit 1
$KT/bin/kotlinc -nowarn -classpath $W/app.jar:$J -d $W/core.jar test/CoreTest.kt || exit 1
(cd ../tests && exec python3 fleet_demo.py ${SECS:-150}) > /tmp/demo.txt 2>&1 & sleep 16
unset JAVA_TOOL_OPTIONS; export LC_ALL=C.UTF-8 # else Java cannot open files with accents in their names
rm -rf /tmp/nasdir /tmp/ui-files; test/nas.sh /tmp/nasdir SMB3
[ -n "$UI_ONLY" ] || java -cp $W/app.jar:$W/core.jar:$J:$KT/lib/kotlin-stdlib.jar CoreTestKt "test fleet" 2>/dev/null | grep -v '^PASS'
java -cp $W/app.jar:$W/ui.jar:$W/fake:$J:$KT/lib/kotlin-stdlib.jar UiTestKt "$1" 2>&1 | grep -v 'Picked up'
