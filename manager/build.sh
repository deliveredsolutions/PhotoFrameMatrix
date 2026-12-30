#!/bin/sh
# Builds PhotoFrameManager.exe on Linux. Usage: build.sh OUT.exe [extra csc arguments]
cd "$(dirname "$0")" || exit 1
out=$1; shift
api=/usr/lib/mono/4.8-api
[ $# -eq 0 ] && set -- -target:winexe -win32manifest:app.manifest Core.cs Forms.cs AssemblyInfo.cs
exec dotnet "$(ls /usr/lib/dotnet/sdk/*/Roslyn/bincore/csc.dll | tail -1)" -nologo -noconfig -nostdlib -optimize+ -deterministic -langversion:8 \
  -platform:anycpu -codepage:65001 -out:"$out" $(for r in mscorlib System System.Core System.Drawing System.Windows.Forms System.Security System.Web.Extensions; do echo "-r:$api/$r.dll"; done) "$@"
