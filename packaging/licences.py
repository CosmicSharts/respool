#!/usr/bin/env python3
"""Writes LICENCES.md: every library inside the app, for all three systems, with its licence.
Run it again whenever a library is added: python3 packaging/licences.py
With two more words it also writes the full texts that have to travel with the programs:
python3 packaging/licences.py FFMPEG_SOURCE_FOLDER Licences.txt"""
import collections, json, re, subprocess, pathlib, sys

root = pathlib.Path(__file__).resolve().parent.parent
systems = [("Mac", "aarch64-apple-darwin"), ("Windows", "x86_64-pc-windows-gnu"), ("Linux", "x86_64-unknown-linux-gnu")]
found = collections.defaultdict(set)
for name, target in systems:
    out = subprocess.run(["cargo", "tree", "--offline", "-p", "restore-app", "-e", "normal", "--target", target, "--prefix", "none", "--format", "{p}|{l}"],
                         cwd=root, capture_output=True, text=True, check=True).stdout
    for line in out.splitlines():
        line = line.replace(" (*)", "").strip()
        if not line or "|" not in line:
            continue
        crate, licence = line.rsplit("|", 1)
        crate = re.sub(r" \(.*\)", "", crate)
        if crate.startswith("restore-"):
            continue
        found[(crate.split()[0], crate.split()[1].lstrip("v"), licence.replace("/", " OR ") or "none given")].add(name)

fine = {"MIT", "Apache-2.0", "Zlib", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Unlicense", "0BSD", "Unicode-3.0", "BSL-1.0", "CC0-1.0", "MIT-0", "Apache-2.0 WITH LLVM-exception"}

def allowed(l):
    """True when there is a way through the licence that asks for nothing but its text and the names."""
    parts = [p.strip() for p in re.sub(r"[()]", "", l).split(" AND ")]
    return all(any(o.strip() in fine for o in p.split(" OR ")) for p in parts)

groups = collections.Counter(l for (_, _, l) in found)
doubt = [k for k in found if not allowed(k[2])]
t = ["# Licences", "",
     "What is inside the app, and what each part asks for. Checked by `packaging/licences.py`, which reads the licence each library states for itself.", "",
     "## In short", "",
     "| Part | Licence | May it travel with the app? | What it asks for |",
     "|---|---|---|---|",
     "| The repair engine, the window, the tests | ours: GNU General Public License 3 (`LICENSE`) | yes | that changed versions stay open too |",
     f"| {len(found)} Rust libraries (list below) | MIT, Apache 2.0, BSD, ISC, Zlib, Unicode | yes | their licence texts shipped with the app |",
     "| FFmpeg 9.1, our own small build | LGPL 2.1 or later | yes, as a separate program beside the app | say that it is used, ship its licence text, offer its source code and our build recipe (`packaging/ffmpeg.sh`), let people swap it for their own build |",
     "| Making H.264 and HEVC films | the system's own (VideoToolbox on the Mac, Media Foundation on Windows) | yes | nothing: the system's maker has paid for it |",
     "| Making H.264 on Linux | whatever the person's own FFmpeg offers | not shipped by us | nothing |",
     "| The typeface | the system's own | not shipped | nothing |",
     "| Figures with which dates in the picture are read | drawn from DejaVu Sans Bold (free; Bitstream Vera licence) | yes | nothing; it is named in the licence texts |",
     "",
     "Not used, on purpose: other people's filters under the GPL (QTGMC and its helpers, and FFmpeg's own `nnedi`, `hqdn3d`, `owdenoise`, `delogo`, `eq` and others), x264 and x265, and any trained model.", "",
     "**Libraries that need a second look: " + (", ".join(k[0] for k in sorted(doubt)) if doubt else "none") + ".**", "",
     "## Only for testing, never shipped", "",
     "| What | Licence | Remarks |", "|---|---|---|",
     "| Family tape \"Dennedy Christmas 1989 and 1990\", short pieces | GNU Free Documentation Licence 1.3 | not in this repository; stills and clips made from it carry the same licence |",
     "| Sveriges Television test clips \"Natural Complexity\" (2022) | Creative Commons Attribution 4.0 | not in this repository; name Sveriges Television when shown |",
     "| Birthday, garden and lounge films | ours, drawn in Blender | `tests/scenes/scenes.py` |",
     "| VapourBox with QTGMC, to measure against | GPL 3 | not in this repository; nothing of it is in the app |", "",
     "## Every library", "", "| Licence | Libraries |", "|---|---|"]
for l, n in groups.most_common():
    names = sorted(f"{a} {v}" for (a, v, m) in found if m == l)
    t.append(f"| {l} | {', '.join(names)} |")
(root / "LICENCES.md").write_text("\n".join(t) + "\n")
print(len(found), "libraries;", "in doubt:", [k for k in doubt])

if len(sys.argv) > 2:
    source, to = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
    meta = json.loads(subprocess.run(["cargo", "metadata", "--offline", "--format-version", "1"], cwd=root, capture_output=True, text=True, check=True).stdout)
    where = {(p["name"], p["version"]): p for p in meta["packages"]}
    # Where a library offers a choice, the first of these is taken.
    order = ["MIT", "Zlib", "BSD-3-Clause", "BSD-2-Clause", "ISC", "0BSD", "Unlicense", "BSL-1.0", "CC0-1.0", "Unicode-3.0", "Apache-2.0"]
    names = {"MIT": ["MIT"], "Apache-2.0": ["APACHE"], "Zlib": ["ZLIB"], "BSD-3-Clause": ["BSD"], "BSD-2-Clause": ["BSD"], "Unicode-3.0": ["UNICODE"], "BSL-1.0": ["BOOST", "BSL"]}
    texts, holders, bare = {}, collections.defaultdict(dict), []
    apache = None
    for (name, version, licence) in sorted({(a, b, l) for (a, b, l) in found}):
        p = where[(name, version)]
        d = pathlib.Path(p["manifest_path"]).parent
        files = [f for f in sorted(d.iterdir()) if f.is_file() and re.match(r"(?i)(licen[sc]e|copying|notice|unlicense|copyright)", f.name)]
        offered = {w for w in order if w in licence}
        pick = next((w for w in order if w in offered), None)
        chosen = [f for f in files if any(n in f.name.upper() for n in names.get(pick, []))]
        # One file for everything, or none that says so in its name
        chosen = chosen or [f for f in files if not any(n in f.name.upper() for k in names for n in names[k])] or files[:1]
        if not chosen:
            bare.append((name, version, licence, pick, ", ".join(p.get("authors") or []) or p.get("repository") or ""))
            continue
        for f in chosen:
            t = f.read_text(errors="replace").replace("\r", "").strip()
            who = [l.strip() for l in t.splitlines() if re.match(r"(?i)\s*(copyright\b|\(c\)|©)", l) and "[yyyy]" not in l and "{yyyy}" not in l][:6]
            body = "\n".join(l for l in t.splitlines() if not re.match(r"(?i)\s*(copyright\b.*\d{4}|copyright \(c\)|©)", l)).strip()
            key = re.sub(r"[^a-z]+", " ", body.lower()).strip()
            texts.setdefault(key, body)
            holders[key][f"{name} {version}"] = who
    out = ["RESPOOL: WHAT IS INSIDE, AND ITS LICENCES", "",
           "Films are read and written by FFmpeg 9.1, a separate program that lies beside this one. It is free software under the",
           "GNU Lesser General Public License, version 2.1 or later; its text is at the end. It was built from the unchanged source at",
           "https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz with the commands that follow it. You may put your own build in its place.",
           "On Linux the FFmpeg that your system offers is used instead.", "",
           "The shapes of the figures with which dates in the picture are read were drawn from the typeface DejaVu Sans Bold",
           "(Bitstream Vera, copyright 2003 Bitstream, Inc.; DejaVu changes are in the public domain).", "",
           "Respool itself is free software under the GNU General Public License, version 3. Its text comes first.", "",
           f"The rest is {len(found)} free libraries. Their licences ask only that these texts travel with the program.", "",
           "=" * 100, "", "RESPOOL", "", "Copyright 2026 CosmicSharts", "", (root / "LICENSE").read_text(), ""]
    for key in sorted(texts, key=lambda k: -len(holders[k])):
        out += ["=" * 100, ""]
        for n, who in sorted(holders[key].items()):
            out.append(n + (": " + "; ".join(who) if who else ""))
        out += ["", texts[key], ""]
    if bare:
        out += ["=" * 100, "", "These libraries state their licence but bring no text of their own; the texts above with the same name apply.", ""]
        out += [f"{n} {v}: {pick or l}; {who}" for (n, v, l, pick, who) in bare] + [""]
    out += ["=" * 100, "", "FFMPEG", "", (source / "COPYING.LGPLv2.1").read_text(), "", "How FFmpeg was built:", "", (root / "packaging" / "ffmpeg.sh").read_text()]
    to.write_text("\n".join(out))
    print(len(texts), "texts;", len(bare), "libraries without one:", [b[0] for b in bare][:40])
