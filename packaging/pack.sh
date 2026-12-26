#!/bin/zsh
# Makes the programs that people install, from the last committed state.
#   packaging/pack.sh <folder for the results> <folder with the FFmpeg builds> [mac] [windows] [linux]
# The folder with the FFmpeg builds is what packaging/ffmpeg.sh made: mac/ intel/ win/. On Linux the system's own is used.
# Needs: the Rust targets, zig and cargo-zigbuild for Windows and Linux.
set -e
here=${0:A:h:h}
out=${1:A}; ff=${2:A}; shift 2
what=("$@"); [[ $#what -eq 0 ]] && what=(mac windows linux)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/Cargo.toml" | head -1)
build=$(git -C "$here" rev-list --count HEAD)
target=${CARGO_TARGET_DIR:-$here/target}
# Every run gets a folder of its own, so that nothing old gets in.
work=$target/package-$(date +%y%m%d-%H%M%S); mkdir -p "$work" "$out"
jobs=${JOBS:-4}
me=$(id -un)
cd "$here"

icons=$work/icons
[[ -x $target/fast/examples/shot ]] || cargo build --offline --profile fast -p restore-app --example shot -j $jobs
"$target/fast/examples/shot" icons="$icons"
python3 -I packaging/licences.py "$ff/../ffmpeg-src/ffmpeg-9.1" "$work/Licences.txt"

# Programs keep the names of the folders they were built in, and with them the name of the person. Not in these.
export RUSTFLAGS="--remap-path-prefix=$HOME/Developer=/src --remap-path-prefix=$HOME=/home"
clean() {
  for f in "$@"; do
    if LC_ALL=C grep -q -a -i "$me" "$f"; then echo "$f contains the name of the home folder" >&2; exit 1; fi
  done
}

mac() {
  export MACOSX_DEPLOYMENT_TARGET=11.0
  for t in aarch64-apple-darwin x86_64-apple-darwin; do
    cargo build --offline --release -p restore-app -p restore-cli --bins --target $t -j $jobs
  done
  local app="$work/Respool.app" c="$work/Respool.app/Contents"
  mkdir -p "$c/"{MacOS,Helpers,Resources}
  lipo -create -output "$c/MacOS/respool" "$target"/{aarch64,x86_64}-apple-darwin/release/restorer
  lipo -create -output "$c/Helpers/restore" "$target"/{aarch64,x86_64}-apple-darwin/release/restore
  for p in ffmpeg ffprobe; do lipo -create -output "$c/Helpers/$p" "$ff/mac/$p" "$ff/intel/$p"; done
  strip -x "$c/Helpers/"{ffmpeg,ffprobe} 2>/dev/null || true
  clean "$c/MacOS/"* "$c/Helpers/"*
  sed -e "s/VERSION/$version/" -e "s/BUILD/$build/" packaging/mac/Info.plist > "$c/Info.plist"
  local set=$work/Respool.iconset; mkdir -p "$set"
  for n in 16 32 128 256 512; do
    cp "$icons/$n.png" "$set/icon_${n}x$n.png"
    cp "$icons/$((n * 2)).png" "$set/icon_${n}x$n@2x.png"
  done
  iconutil -c icns -o "$c/Resources/Respool.icns" "$set"
  cp "$work/Licences.txt" "$c/Resources/"
  # Signed on this computer only: without an Apple developer account, other Macs ask before the first start.
  codesign --force --sign - "$c/Helpers/"*
  codesign --force --sign - --identifier ae.nextsf.respool "$app"
  local room=$work/dmg; mkdir -p "$room"
  ditto "$app" "$room/Respool.app"
  ln -s /Applications "$room/Applications"
  hdiutil create -quiet -ov -volname "Respool" -srcfolder "$room" -format ULFO "$out/Respool-$version-Mac.dmg"
}

windows() {
  local t=x86_64-pc-windows-gnu r=$work/windows; mkdir -p "$r"
  python3 -I - "$icons" "$r/respool.ico" <<'P'
import struct, sys
d, to = sys.argv[1:]
v = [(n, open(f"{d}/{n}.png", "rb").read()) for n in (16, 24, 32, 48, 64, 256)]
head, at = struct.pack("<HHH", 0, 1, len(v)), 6 + 16 * len(v)
for n, b in v:
    head += struct.pack("<BBBBHHII", n % 256, n % 256, 0, 0, 1, 32, len(b), at)
    at += len(b)
open(to, "wb").write(head + b"".join(b for _, b in v))
P
  cp packaging/windows/respool.{manifest,rc} "$r/"
  (cd "$r" && zig rc /:auto-includes none respool.rc respool.res)
  RESPOOL_RES=$r/respool.res cargo zigbuild --offline --release -p restore-app -p restore-cli --bins --target $t -j $jobs
  local room="$work/Respool $version for Windows"; mkdir -p "$room/tools"
  cp "$target/$t/release/restorer.exe" "$room/Respool.exe"
  cp "$target/$t/release/restore.exe" "$ff/win/"{ffmpeg,ffprobe}.exe "$room/tools/"
  x86_64-w64-mingw32-strip "$room/tools/"{ffmpeg,ffprobe}.exe 2>/dev/null || true
  clean "$room"/*.exe "$room"/tools/*.exe
  sed $'s/$/\r/' "$work/Licences.txt" > "$room/Licences.txt"
  for f in packaging/windows/*.cmd; do sed $'s/$/\r/' "$f" > "$room/${f:t}"; done
  (cd "$work" && zip -qr -X w.zip "${room:t}" && mv w.zip "$out/Respool-$version-Windows.zip")
}

linux() {
  local t=x86_64-unknown-linux-gnu
  # Works with every Linux since 2020.
  cargo zigbuild --offline --release -p restore-app -p restore-cli --bins --target $t.2.31 -j $jobs
  local room=$work/respool-$version-linux; mkdir -p "$room"
  cp "$target/$t/release/restorer" "$room/respool"
  cp "$target/$t/release/restore" "$work/Licences.txt" packaging/linux/{respool.desktop,install.sh} "$room/"
  clean "$room"/{respool,restore}
  cp "$icons/256.png" "$room/respool.png"
  COPYFILE_DISABLE=1 tar --uid 0 --gid 0 -czf "$out/Respool-$version-Linux.tar.gz" -C "$work" "${room:t}"
}

for w in $what; do $w; done
echo "$work" > "$target/package-last"
ls -la "$out"
