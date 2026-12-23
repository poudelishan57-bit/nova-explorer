#!/usr/bin/env bash
# Phase 8 packaging: turns the cross-built Windows binary into the four
# release deliverables:
#   dist/NOVA-Explorer.exe            (renamed application binary)
#   dist/NOVA-Explorer-Portable.zip   (portable bundle + marker + docs)
#   dist/NOVA-Explorer-Setup.exe      (NSIS installer)
#   dist/SHA256SUMS.txt               (checksums for all three)
#
# Run AFTER scripts/windows-release-build.sh succeeds.
set -euo pipefail

ROOT=/home/user/nova-explorer
NSIS=/home/user/.local/opt/nsis/usr/bin/makensis
export NSISDIR=/home/user/.local/opt/nsis/usr/share/nsis
MINGW_BIN=$HOME/.local/opt/llvm-mingw-20261215-ucrt-ubuntu-22.04-x86_64/bin
SRC=$ROOT/target/x86_64-pc-windows-gnu/release/nova-explorer.exe
DIST=$ROOT/dist
VERSION=$(grep -m1 '^version' "$ROOT/Cargo.toml" | sed 's/version = "\(.*\)"/\1/')

echo "== preconditions =="
test -f "$SRC" || { echo "MISSING $SRC — run windows-release-build.sh first"; exit 1; }
test -x "$NSIS" || { echo "MISSING makensis"; exit 1; }
echo "version: $VERSION"

rm -rf "$DIST"
mkdir -p "$DIST"

echo "== 1/4 NOVA-Explorer.exe =="
cp "$SRC" "$DIST/NOVA-Explorer.exe"
file "$DIST/NOVA-Explorer.exe"
# PE sanity: architecture + resource section + version metadata
"$MINGW_BIN/x86_64-w64-mingw32-objdump" -h "$DIST/NOVA-Explorer.exe" | grep -q "\.rsrc" \
  && echo "resource section (.rsrc): PRESENT" || { echo "resource section MISSING"; exit 1; }
strings -el "$DIST/NOVA-Explorer.exe" | grep -q "NOVA Explorer" \
  && echo "version resource string: PRESENT" || { echo "version string MISSING"; exit 1; }
strings -el "$DIST/NOVA-Explorer.exe" | grep -q "$VERSION" \
  && echo "version $VERSION embedded: OK"

echo "== 2/4 portable zip =="
PORT=$DIST/portable-stage
mkdir -p "$PORT"
cp "$DIST/NOVA-Explorer.exe" "$PORT/"
cp "$ROOT/LICENSE" "$ROOT/README.md" "$ROOT/CHANGELOG.md" "$PORT/"
# Portable marker: presence of this file next to the exe redirects the
# config file to NOVA-Explorer.config in the same directory.
touch "$PORT/NOVA-Explorer.portable"
cat > "$PORT/PORTABLE.txt" << EOF
NOVA Explorer — portable bundle
================================
Version: $VERSION

This build stores its configuration next to the executable instead of
your user profile:

  * Config file : NOVA-Explorer.config  (created on first run, beside
                                          NOVA-Explorer.exe)
  * Marker      : NOVA-Explorer.portable (this mode's switch — keep it
                                          next to the exe to stay portable)

Delete NOVA-Explorer.portable to return to the normal per-user config
location (%APPDATA%\\NOVA\\config on Windows).

Nothing is written outside this folder except the OS-native trash when
you delete files (Recycle Bin), and the folders you browse.
EOF
python3 - << 'PYEOF'
import zipfile, os, time
stage = '/home/user/nova-explorer/dist/portable-stage'
out = '/home/user/nova-explorer/dist/NOVA-Explorer-Portable.zip'
with zipfile.ZipFile(out, 'w', zipfile.ZIP_DEFLATED, compresslevel=9) as z:
    for name in sorted(os.listdir(stage)):
        z.write(os.path.join(stage, name), arcname='NOVA-Explorer/' + name)
print('zip written:', out, os.path.getsize(out), 'bytes')
PYEOF
rm -rf "$PORT"

echo "== 3/4 NSIS installer =="
(cd "$ROOT" && "$NSIS" installer/nova.nsi)
# locate the produced installer (OutFile resolves cwd- or script-relative)
if [ -f "$ROOT/NOVA-Explorer-Setup.exe" ]; then
  mv "$ROOT/NOVA-Explorer-Setup.exe" "$DIST/"
elif [ -f "$ROOT/installer/NOVA-Explorer-Setup.exe" ]; then
  mv "$ROOT/installer/NOVA-Explorer-Setup.exe" "$DIST/"
else
  echo "installer not found where expected"; exit 1
fi
file "$DIST/NOVA-Explorer-Setup.exe"
"$MINGW_BIN/x86_64-w64-mingw32-objdump" -h "$DIST/NOVA-Explorer-Setup.exe" | grep -q "\.rsrc" \
  && echo "installer resource section: PRESENT"

echo "== 4/4 checksums =="
(cd "$DIST" && sha256sum NOVA-Explorer.exe NOVA-Explorer-Portable.zip NOVA-Explorer-Setup.exe > SHA256SUMS.txt)
cat "$DIST/SHA256SUMS.txt"

echo "== inventory =="
ls -la "$DIST"
echo "PACKAGE_OK"
