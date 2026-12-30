#!/bin/bash
# The Windows app's own tests, under Mono with a virtual screen.
cd "$(dirname "$0")"; W=$(mktemp -d); failed=0
for t in SortTest SettingsTest CardTest UpdateTest; do
  arg=$W/screen.png; [ $t = CardTest ] && arg=$W   # a folder that stands in for the card
  ../manager/build.sh $W/$t.exe -target:exe -main:$t Core.cs Releases.cs Theme.cs Forms.cs AssemblyInfo.cs ../tests/$t.cs || exit 1
  HOME=$W LC_ALL=C.UTF-8 timeout 120 xvfb-run -a mono $W/$t.exe $arg > $W/log 2>&1; r=$?
  cat $W/log
  if [ $r != 0 ] || grep -q 'FAIL\|Exception' $W/log || [ ! -s $W/log ]; then echo "=== $t: FAILED ($r)"; failed=1; else echo "=== $t: passed"; fi
done
rm -rf $W; exit $failed
