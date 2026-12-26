# Respool

Old family tapes go in, clean modern films come out. One button, on your own computer. Free, for Mac, Windows and Linux.

![The window: the tape on the left of the line, the restored film on the right](docs/window.png)

*The tapes in the pictures on this page were drawn on a computer for testing. No family was filmed for them.*

* **It never invents a face, or anything else.** There is no AI model in it. Every dot comes from your own tape.
* **It never changes your tape.** It only reads it.
* **It never sends anything anywhere.** No account, no tracking, no nagging. It works without the internet.

This is version 0.1. It has been measured on tapes made for testing, but only one real family tape has been through it so
far. Keep your original files, and [say so](../../issues) if it gets yours wrong.

## Get it

Take the file for your system from [Releases](../../releases).

**Mac** (macOS 11 or later). Open the `.dmg` and drag Respool onto Applications. The program is not registered with
Apple, so the Mac stops it the first time: press Done, then open System Settings, Privacy & Security, and press Open
Anyway near the bottom.

**Windows** (64-bit). Unpack the `.zip` and double-click `Install Respool`. It goes into your own user folder and needs no
administrator. If Windows warns about it, press More info, then Run anyway.

**Linux** (64-bit). Unpack the `.tar.gz` and run `install.sh`. It uses the FFmpeg of your system. This one has been
built but never run by its makers: please tell whether it works.

It needs a graphics chip that Metal, DirectX 12, Vulkan or OpenGL can use.

## Use it

1. **Drop your tapes on the window.** One file, or a whole folder of them.
2. **Look, if you like.** Drag the line across the picture to see before and after, at any moment of any tape.
3. **Press Restore.** Leave it alone, overnight if there are many.
4. **Watch your films.** They lie next to the tapes, with a chapter for each scene, named after the day it was filmed
   where the tape tells it.

If the computer is switched off in between, it carries on where it was. If the disk fills up, it waits and tells you.

It reads what people have: DV, MPEG-2, whole DVDs, AVI, MOV, MTS, and MP4 from cheap capture sticks. It does not play the
cassette: you need a file, from a capture stick, a DVD or the camcorder.

## What it does to a tape

![A worn pretend tape, the film made from it, and what was really filmed](docs/before-after.jpg)

It looks at the whole tape first and sets everything by itself. The list on the right shows what it found, with a switch
for each, and one slider for how much.

* Turns the stripes of old video into smooth motion, 50 or 60 whole pictures a second.
* Gives the picture its right shape, and cuts off black borders and the torn lines at the bottom.
* Straightens lines that shiver sideways. Takes out hand shake gently, and keeps the pans.
* Paints over white dashes and gaps with what the pictures before and after show in that place.
* Cleans noise, more in the colours than in the light.
* Puts smeared colour back where it belongs, and takes the purple stain off the left edge.
* Brings back faded light and colour, with one setting for a whole scene, so nothing flickers.
* Enlarges to 1080 lines and makes it a little crisper, with a breath of fine grain so that skin does not look like wax.
* Turns down hiss, hum, rumble and crackle. The sound stays in step.
* Leaves out stretches where the tape is empty.
* Reads on past damaged places in a file, and says so when a file holds less than it claims.

Good footage that needs none of this passes through as it is.

## What it cannot do

* What was blurred stays blurred, and a face that was ten dots high stays a face of ten dots. A better camera would
  have filmed more; this shows all there is.
* Dark outlines that the old camera drew around bright edges stay, faintly. So do tiny dashes on some flat walls.
* Very loud, distorted sound and the echo of a room stay as they are.

## How long it takes

An hour of tape took 42 and a half minutes on a Mac with an M5 Pro, while other programs kept its graphics chip fully
busy. On its own it should be quicker, but that was not measured. The film of that hour is 4 GB. The window shows how long
your tape will take before you start.

## How good it is

The strongest free tool for stripes and noise is QTGMC. On pretend tapes, where the truth is known, the picture from
Respool came closer to the truth on five of six and level on the sixth. QTGMC leaves nearly all white streaks from worn
tape in the picture; Respool leaves 2 to 9 in a hundred. The pretend tapes were made for this project and the program was
tuned on them, so they flatter it. The numbers, and how to measure them again, are in [DESIGN.md](DESIGN.md).

There are other free programs for this. [VapourBox](https://github.com/StuartCameronCode/VapourBox) and
[VHS Revive Studio](https://github.com/Aaronstanley78/VHS-Revive-Studio-Restoration) offer far more settings. They have not
been compared with Respool. If you like to choose every filter yourself, try them.

## Is something wrong with your film?

Open an [issue](../../issues) and say what kind of tape it was, how it got onto the computer, and what you see. A few
seconds of the tape help most, if nobody in it minds being seen: issues are public.

## Build it

You need [Rust](https://rustup.rs) and, to run it, `ffmpeg` and `ffprobe`.

```bash
cargo run --release -p restore-app
```

`restore` is the same engine without a window: `cargo run --release -p restore-cli -- TAPE -o FILM.mp4`. How everything
works, and the traps on the way, is in [DESIGN.md](DESIGN.md).

## Licence

Copyright 2026 CosmicSharts. Respool is free software under the [GNU General Public License, version 3](LICENSE): use it,
change it, pass it on; whoever passes on a changed version passes on its source too. It comes without any warranty. What
others made and is inside it is listed in [LICENCES.md](LICENCES.md).
