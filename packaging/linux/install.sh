#!/bin/sh
# Put Respool into your own home folder. Needs no administrator. Run with --remove to take it out again.
set -e
here=$(cd "$(dirname "$0")" && pwd)
bin=${XDG_BIN_HOME:-$HOME/.local/bin}
share=${XDG_DATA_HOME:-$HOME/.local/share}
own=$share/respool
icon=$share/icons/hicolor/256x256/apps/respool.png
if [ "$1" = --remove ]; then
  rm -f "$bin/respool" "$share/applications/respool.desktop" "$icon"
  rm -f "$own/respool" "$own/restore" "$own/Licences.txt"
  rmdir "$own" 2>/dev/null || true
  echo "Respool was removed. Your films stay where they are, and your list of tapes is still in ${XDG_CONFIG_HOME:-$HOME/.config}/Respool."
  exit
fi
mkdir -p "$bin" "$own" "$share/applications" "$(dirname "$icon")"
install -m 755 "$here/respool" "$here/restore" "$own/"
install -m 644 "$here/Licences.txt" "$own/"
ln -sf "$own/respool" "$bin/respool"
install -m 644 "$here/respool.png" "$icon"
sed "s|^Exec=respool|Exec=\"$own/respool\"|" "$here/respool.desktop" > "$share/applications/respool.desktop"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$share/applications" || true
echo "Respool is in your list of programs now."
command -v ffmpeg >/dev/null 2>&1 && command -v ffprobe >/dev/null 2>&1 || echo "It also needs ffmpeg, which your system offers: sudo apt install ffmpeg, or sudo dnf install ffmpeg."
