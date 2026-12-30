#!/bin/bash
# Builds the app and runs its tests against ten live frames and a real Samba server. Needs root, see ../../tests/README.md.
cd "$(dirname "$0")/.."; KT=${KOTLINC:-$HOME/kotlinc}; J=/usr/share/java/com.android.json-android-10.0.0.jar; SDK=/usr/lib/android-sdk/platforms/android-23/android.jar
export JAVA_HOME=${JAVA_HOME:-/usr/lib/jvm/java-17-openjdk-amd64}; W=$(mktemp -d); mkdir $W/fake $W/stubs
unset JAVA_TOOL_OPTIONS; export LC_ALL=C.UTF-8 # else Java cannot open files with accents in their names
S=app/src/main/kotlin; M=$S/photoframe/manager; LIB=$KT/lib/kotlin-stdlib.jar
$JAVA_HOME/bin/javac -nowarn -d $W/fake $(find test/fake -name '*.java') 2>/dev/null
$JAVA_HOME/bin/javac -nowarn -d $W/stubs -classpath $SDK $(find stubs -name '*.java') 2>/dev/null
$KT/bin/kotlinc -nowarn -jvm-target 1.8 -no-jdk -no-reflect -classpath $SDK:$W/stubs -d $W/app.jar $S || exit 1
$KT/bin/kotlinc -nowarn -classpath $W/app.jar:$W/fake:$J -d $W/ui.jar test/UiTest.kt || exit 1
$KT/bin/kotlinc -nowarn -classpath $W/app.jar:$J -d $W/core.jar test/CoreTest.kt || exit 1
$KT/bin/kotlinc -nowarn -classpath $J -d $W/nas.jar $M/Core.kt $M/Smb.kt $M/Photos.kt test/NasTest.kt || exit 1
# An update file whose header is real; the simulated frames refuse updates anyway.
P=$W/photoframe-1.0.2.pfu
python3 -c 'import gzip,json,struct,sys; h=json.dumps(dict(version="1.0.2",board="pi4",raw_size=1,raw_sha256="0"*64)).encode(); open(sys.argv[1],"wb").write(b"PFUPDATE"+struct.pack(">I",len(h))+h+gzip.compress(b"x"))' $P

failed=0
result() { [ $1 = 0 ] && echo "=== $2: passed" || { echo "=== $2: FAILED"; failed=1; }; }
if [ -z "$UI_ONLY" ]; then
  for v in SMB2_02 SMB2_10 SMB3_00 "SMB3 mandatory"; do
    rm -rf /tmp/nasdir; test/nas.sh /tmp/nasdir $v; sleep 1
    java -cp $W/nas.jar:$J:$LIB NasTestKt /tmp/nasdir "$PWD/test/nas.sh /tmp/nasdir $v"; result $? "photos to the NAS, $v"
  done
fi
(cd ../tests && exec python3 fleet_demo.py ${SECS:-240}) > /tmp/demo.txt 2>&1 & demo=$!; sleep 16
rm -rf /tmp/nasdir /tmp/ui-files; test/nas.sh /tmp/nasdir SMB3
[ -n "$UI_ONLY" ] || { java -cp $W/app.jar:$W/core.jar:$J:$LIB CoreTestKt "test fleet" $P 2>/dev/null; result $? "protocol and rules"; }
java -cp $W/app.jar:$W/ui.jar:$W/fake:$J:$LIB UiTestKt $P 2>&1; result $? "screens"
kill $demo; wait $demo 2>/dev/null; (cd ../tests && python3 -c "import sim; sim.cleanup()"); # a background job ignores Ctrl+C
pkill -9 smbd; rm -rf $W
exit $failed
