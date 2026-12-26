#!/bin/bash
# The table in DESIGN.md, measured again. Each pretend tape is repaired up to the finish, with the settings the
# first look finds for it, and laid over the clean film it was made from.
#
#   tests/truth.sh RESTORE FAKETAPE TAPES_FOLDER WORK_FOLDER [tape ...]
#
# The numbers must stay the same unless a repair was changed on purpose.
restore="$1"; faketape="$2"; tapes="$3"; work="$4"; shift 4
mkdir -p "$work"
one() {
  t=$1
  case $t in
    stripes)   set -- --noise 0.5 --colour-noise 0.5 --cuts 0,60; c=clean;;
    noise)     set -- --noise 5.09 --colour-noise 3.49 --cuts 0,60; c=clean;;
    vhs)       set -- --noise 5 --colour-noise 2.75 --colour-right 2.4 --colour-down 1.51 --torn 5 --cuts 0,60; c=vhs.clean;;
    g_stripes) set -- --noise 1.57 --colour-noise 0.8 --cuts 0,80; c=g_clean;;
    g_noise)   set -- --noise 5.67 --colour-noise 3.69 --cuts 0,80; c=g_clean;;
    g_hi8)     set -- --noise 3.64 --colour-noise 1.96 --colour-right 1.55 --colour-down 0.6 --torn 4 --cuts 0,80; c=g_hi8.clean;;
    g_vhs)     set -- --noise 5.19 --colour-noise 2.8 --colour-right 3.25 --colour-down 1.53 --torn 5 --cuts 0,80; c=g_vhs.clean;;
    g_worn)    set -- --noise 8.74 --colour-noise 4.6 --colour-right 4.44 --colour-down 2.51 --torn 7 --cuts 0,80; c=g_worn.clean;;
    *) echo "no such tape: $t"; return;;
  esac
  o="$work/$t"
  "$restore" stage --in "$tapes/$t.mkv" --order top --stage far "$@" -o "$o.mkv" >/dev/null 2>"$o.txt" || { echo "$t failed"; tail -3 "$o.txt"; return; }
  "$faketape" judge --got "$o.mkv" --truth "$tapes/$c.mkv" --name "$t" --threads 3
}
[ $# -gt 0 ] || set -- stripes noise vhs g_stripes g_noise g_hi8 g_vhs g_worn
for t in "$@"; do one "$t"; done
