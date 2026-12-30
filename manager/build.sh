#!/bin/sh
# Builds PhotoFrameManager.exe on Linux. Usage: [VERSION=1.2.3] build.sh OUT.exe [extra csc arguments]
cd "$(dirname "$0")" || exit 1
out=$1; shift
api=/usr/lib/mono/4.8-api
info=$(mktemp --suffix=.cs); trap 'rm -f "$info"' EXIT
v=${VERSION:-1.0.0}; sed "s/1\.0\.0\.0/${v%%-*}.0/" AssemblyInfo.cs > "$info"
[ $# -eq 0 ] && set -- -target:winexe -win32manifest:app.manifest Core.cs Releases.cs Theme.cs Forms.cs "$info"
dotnet "$(ls /usr/lib/dotnet/sdk/*/Roslyn/bincore/csc.dll | tail -1)" -nologo -noconfig -nostdlib -optimize+ -deterministic -langversion:8 \
  -platform:anycpu -codepage:65001 -out:"$out" -win32icon:icon.ico -resource:icon.ico,icon $(for r in mscorlib System System.Core System.Drawing System.Windows.Forms System.Security System.Web.Extensions; do echo "-r:$api/$r.dll"; done) "$@"
