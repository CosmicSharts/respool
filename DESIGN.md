# How Respool works

For whoever works on this next. The README is for the person who uses it; this is for the one who changes it.

## The idea

One job: an old family tape goes in, a film that looks as if a better camera had shot it comes out. One button, one
computer, nothing sent anywhere. Three rules follow from that, and everything else gives way to them:

1. **Every dot comes from the tape.** A picture is only ever repaired with its own neighbours in space and time. There
   is no trained model in the program, so it cannot invent a face, a pattern or a word.
2. **The tape is only read.** Films go next to it or into a folder of the person's choice, always under a free name.
3. **Nobody has to know anything.** The first look finds out what the tape is and what is wrong with it; the switches on
   the right show what was found, and are there for those who look.

## What lies where

| Folder | What it is |
|---|---|
| `engine/` | Everything that touches a tape. No window, no wording for people except in errors. |
| `engine/src/wgsl/` | The 27 small programs that run on the graphics chip. |
| `cli/` | `restore`, the same engine without a window: for tests, for measuring and for scripts. |
| `app/` | The window (egui 0.38 on wgpu 30). |
| `faketape/` | Makes pretend tapes from clean films, and judges a repair against the clean film. |
| `tests/scenes/` | A Blender script that renders the clean films with people-like figures. |
| `packaging/` | Our own small FFmpeg, the licences, and the packages for three systems. |

## The way of a tape

```
file ─ ffprobe ─ first look (survey.rs) ─ plan (plan.rs) ─┬─ repair.rs ─ finish.rs ─ ffmpeg ─ parts ─ joined film
                                                          └─ sound.rs ───────────────────── sound ──┘
```

FFmpeg runs beside us as a separate program: it turns any file into raw pictures over a pipe, and raw pictures into a
film file with whatever chip the computer has for that. `media.rs` reads, `render.rs` writes.

**Parts.** A film is written in parts of 60 seconds into a folder named `<film> (in progress)`. A finished part is
renamed from `.unfinished`, so a part that is there is whole. After a stop, a power cut or a full disk, only the
unfinished part is made again. `recipe.json` in that folder holds everything the parts depend on; if any of it changes,
they are thrown away. Each part begins 14 pictures early (`Line::lead`), so its first picture knows its neighbours, and
films made in one go and in pieces are the same to the last bit (tested by killing the program).

**A full disk** is not an error: the run waits, says how much is needed, and goes on by itself when there is room.

Raw tapes (`.dv`) are the exception: ffmpeg ends at the first frame whose beginning it does not know and reports success.
A real tape from 1989 has ten such frames at its end; in the middle, everything behind them would be lost without a word.
So `dv.rs` hands the frames to ffmpeg one by one, for picture and sound alike. A frame that lost its beginning gets it
back, one that slipped by some bytes is found again, and where nothing is left the picture before stands still in
silence. `Survey::lost` counts those and `Survey::short` says when a file holds less than it claims; the window shows
both. Measured with seven kinds of file, each with a hole in the middle: all are read to their end.

## The first look (`survey.rs`)

Reads the whole tape once at about 30 to 60 times playing speed and answers, for every tape:

* **Stripes and their order.** Compares each half-picture with the one before and after; every pair of frames has one
  vote, and pairs in which nothing moves abstain. What the file claims is often wrong and is not used.
* **Edges and torn lines.** Black borders from the average column; the torn lines at the bottom (where a recorder changes
  heads) from how unlike the line above each of the last 14 lines is, over the whole tape.
* **Noise**, from the quietest tiles of single pictures and from the difference between two frames where nothing moves;
  the smaller one counts. Glittering water is not noise: what neighbouring lines share is taken off.
* **Is it tape?** By how smeared its colours are (`smear`; tape 9 to 16 samples, digital 2 to 4). Streaks, shivering
  lines, faded colours and the stained edge only come from tape, so on digital film those repairs stay off.
* **Where the colours lie** against the brightness: two ways of asking, averaged.
* **The stained left edge** (`stain.rs`): see below.
* **Scenes**, by how much is left over after the best camera movement, against what is usual around it. Flashes are not
  cuts: a moment later everything looks as before. Flashed pictures are kept out of their neighbours.
* **Light and colour of each scene**, one setting for the whole scene, so nothing can flicker. Scenes that look alike
  get alike settings (`balance`). Greys decide the tint; a scene without greys follows the others.
* **The camera's path**, for steadying. Where a date is burnt into the picture, the scene is not steadied, or the date
  would float (`Letters`).
* **When it was filmed** (`dates.rs`): from the hidden data of DV and AVCHD, or read from the figures burnt into the picture.

The result is `Survey`, a small recipe that the repair follows. It is kept with the list, so a tape is looked at once.

### The stained edge

On many tapes a purple or blue strip runs down the left side, about 40 of 720 samples wide. We measured it on nine
scenes of a real tape from 1989: it grows in step with the brightness of each line's start (about 25 of 224 steps at
full light), always has the same shape, and is gone after 48 samples. So each scene has a vote on 24 spots, the middle
vote counts, and it is taken off again before anything else happens. A scene with something blue at its edge is outvoted.
With only one or two scenes it must look just like the usual strip (alike by more than 0.95; the real ones reach 0.96 to
0.998, everything else stays far below).

## The repair (`repair.rs`)

Pictures are `rgba16float`: brightness, two colour differences, and how much each sample can be trusted (1 = it was on
the tape, less = it was drawn in). Both half-pictures of a frame go through in one go. Rings (`ring.rs`) keep the few
pictures around the current one. In order:

1. `unpack`: bytes to half-pictures, colour laid exactly over brightness for every way files store it; stain off.
2. `along`, `even`: lines that are lighter or darker as a whole are brought to what their surroundings share.
3. `bob`: a rough whole picture from each half, by following edges. Only for finding movement.
4. `shrink`, `motion`, `dense`: movement to the pictures 1 and 2 away, from small to half size, then a movement for every
   second sample. "Standing still" is always asked too, which keeps burnt-in dates still.
5. `predict`: what this half-picture should look like, by its four neighbours alone; the middle opinion wins.
6. `lines`, `settle`: how far each line was pushed sideways, against that prediction. What the camera itself did is taken
   out, lines with nothing to hold on to follow the ones around them, and ripped single lines are marked.
7. `spot`, `mend`: samples far outside everything the neighbours span are streaks; they, ripped lines and torn lines are
   painted over with the prediction, and every line goes back to its place.
8. `bob` again, now for real.
9. `carry`, `light`, `differ`, `fuse`: neighbours 1 and 2 away are moved over, matched in brightness (candles, flashes,
   the camera's iris), and joined as far as each can be believed. This fills the missing lines with real ones and is what
   makes the picture calm.
10. `chain`, then the same again with the pictures 3 and 6 away, reached over the ones between.

A picture comes out ten half-pictures after it went in.

**Clean footage** without stripes that never was on tape skips all of this (`Stage::Whole`).

## The finish (`finish.rs`)

At tape size: colour is fitted to brightness around each spot (`tint_*`), what noise is left is cleaned (`clean`).
Then one pass (`enlarge`) does crop, shape, steadying and enlargement together, along edges and not across them, so
nothing is resampled twice. Last (`last.wgsl`): crispness held between the darkest and brightest neighbour, so there are
no halos; the scene's light and colour; a breath of grain, strongest in the middle tones, so that walls do not look waxy
and do not show steps.

Tapes become 1080 lines high in square dots; HD stays as it is. 50 or 60 pictures a second from striped film.

## The sound (`sound.rs`, `clean.rs`)

`sound.rs` reads the tracks, keeps them in step and hands them to `clean.rs` in pieces of 60 seconds with cross-fades, on a
thread of its own. `clean.rs` takes four faults out, each with a well-known method and only if the first look heard it:

* **Crackle**: samples that neither the sound before nor the sound after foretells (linear prediction, both ways in time),
  filled with what fits best between the two sides (Janssen).
* **Rumble**: everything below 45 Hz, filtered forwards and backwards.
* **Hum**: overtones of 50 and 60 Hz that stand out in the calmest windows, each taken out about two hertz wide. Both can be
  on one tape: the real one has 59.94 Hz from the country it was filmed in and 100.0 Hz from where it was copied.
* **Hiss**: the calmest twentieth of each tone is the floor; what does not rise above it sinks by up to 15 dB. The floor
  counts only when it is steady, so the fading ends of words in a good recording are not taken for hiss.

Echo and distortion are left alone.
FFmpeg's own `aac` can hang on single-channel sound; we use the system's (`aac_at`, `aac_mf`) and otherwise two channels.

## The window (`app/`)

`app.rs` holds the state and the order of things; `list`, `stage`, `side`, `bars`, `help` draw; `work.rs` has the two
workers (one looks at tapes, one restores them); `view.rs` in the engine prepares the picture before and after on a
thread of its own and draws straight onto textures the window shows.

* **eframe does not draw a covered or minimised window.** Then it calls only `App::logic`. Whatever has to go on lives in
  `App::tick`, called from there. `tests/unseen.rs` checks that the list goes on without a single picture drawn.
* **Two connections to the graphics chip**: the window has its own, so restoring never holds it up.
* **Second start**: hands its files over and ends, or takes over from a copy that is just closing (`launch.rs`).
* **No window, or a driver that refuses the repairs?** On Windows the program tries DirectX 12, then Vulkan, then
  OpenGL, each in a fresh start, because a bad driver can crash a program rather than report an error. The way that
  worked is remembered. If none is left, a bar at the top says so.
* **Awake**: no sleep and no slowing down in the background while a list runs (`system.rs`).
* The list is kept in the usual folder of each system and written to a new file first, then renamed.

Pictures of any state without opening a window: `cargo run --example shot -- size=1280x800 home=DIR add=TAPE looked
shot=OUT.png`. See the top of `app/examples/shot.rs` for all steps.

## Measuring

`tests/truth.sh RESTORE FAKETAPE TAPES WORK` measures the whole table below again; it must not change by itself.

```bash
faketape make --film clean.mkv@0+100 --preset vhs -o tape.dv     # stripes, hi8, vhs, worn; --only noise; --set stain=26
restore stage --in tape.dv --stage far --noise 5 --cuts 0 -o out.mkv
faketape judge --got out.mkv --truth clean.mkv
```

`judge` gives likeness and colour in dB, structure (SSIM), unrest (what flickers that should not), shimmer (stripes left
over in still places) and detail (how much of the finest detail is there). Always look at moving pictures as well: the
numbers do not see everything, and the eye does not see everything.

Measured on 24 December 2026, version 0.1.0, against the clean film each pretend tape was made from. Each cell is
likeness in dB, colour in dB, structure (1 = the same). QTGMC at "Slower" is what experts use for free today; it was run
on the same tapes with the same judge, for stripes and noise, which is all it does.

| Pretend tape | Respool | QTGMC "Slower" |
|---|---|---|
| Room and birthday, stripes only | 34.75, 44.42, 0.966 | 33.44, 42.57, 0.954 |
| Room and birthday, stripes and noise | 33.37, 40.92, 0.940 | 31.82, 37.54, 0.890 |
| Room and birthday, VHS | 30.14, 38.80, 0.876 | 28.88, 35.44, 0.831 |
| Garden with a fine fence, stripes only | 35.13, 42.40, 0.958 | 35.20, 40.33, 0.958 |
| Garden, stripes and noise | 33.75, 38.98, 0.925 | not run |
| Garden, Hi8 | 33.30, 36.90, 0.937 | not run |
| Garden, VHS | 30.85, 37.18, 0.892 | 28.73, 33.95, 0.830 |
| Garden, worn VHS | 28.71, 36.31, 0.809 | 24.84, 30.29, 0.600 |

These numbers stop before the finish (no enlarging, no new light and colour), because after it a picture cannot be laid
over its original any more. The pretend tapes were made by us, so they flatter whoever tuned a program on them, which we
did. On a real tape there is no original to compare with, only the eye.

Other findings, each measured alone:

* Streaks left over, of those put in (first in brightness, then in colour): VHS 2% and 0%, garden VHS 3% and 8%, worn 9%
  and 6%. QTGMC leaves 93% and 25%, 95% and 60%, 99% and 91%.
* Wobble alone: 28.28 dB before the lines are steadied, 31.66 dB after.
* A date burnt into the picture moves by 0.47 samples across and 0.17 up and down over a scene; before it was looked for,
  2.22 and 1.68.
* Good footage that needs nothing, seven files: finished films come out at 26 to 37 dB in brightness and 41 to 48 dB in
  colour against the file they were made from. The lowest is wide DV. How much of that is only the cost of writing an
  H.264 file was not measured. Looked at side by side they are unharmed, with light corrections of light and colour.
* Sound, a computer's voice with faults put in, 26 December 2026: with loud hiss the voice stands 9.4 dB over its faults
  before and 15.4 after, with light hiss 19.9 and 23.6, with hiss and hum 12.1 and 16.5. In pauses the hiss sinks by 13 dB. A
  clean recording stays as it is. All in step to the sample. Nobody has judged it by ear yet.
* The purple edge: mean error of blue at the left edge 4.67 with it, 2.05 after, 2.02 on a tape that never had it.

### A whole hour

24 December 2026, M5 Pro, the packed FFmpeg, an older way of cleaning the sound, the real 1989 tape (NTSC, DV50) 25 times over in one file of 25.9 GB, while
other programs kept the graphics chip at 100 %: 2,553 s in all, 67 s of them for the first look; 215,500 of 215,500
pictures; 325 chapters; 4.06 GB. Sound and picture compared at 15 places from the first minutes to the last: no drift. The main program
needed 80 to 100 MB while it made the film, and 612 MB at most. The chip needs 2.72 ms a picture when undisturbed, about ten minutes for the hour.

On Windows 11 with an RTX 3070 (laptop) the packed program made a film of ten seconds through DirectX 12, usual and small, and
its window opened 1.8 s after the start. The Linux program has never been run, only built.

## Traps

* `Survey` with `--survey FILE` **reads** the file if it is there. Use a new name for each tape.
* The library puts a counter into every loop of a chip program. We leave it out (`Gpu::module`), which saves an eighth
  of the time. So a loop in WGSL must count up to a number that is known beforehand.
* Memory of a work group is not zeroed (switched off for speed).
* DirectX refuses a program in which some may leave before the others arrive at a `workgroupBarrier()`: "thread sync
  operation must be in non-varying flow control". So `return` comes after the barrier, never before it. Metal and Vulkan
  say nothing. `restore check` tries all 27 programs; run it on Windows with `WGPU_BACKEND=dx12` after changing one.
* DirectX's old compiler (FXC) can look in the wrong place when a value from a numbered row of the settings is
  **subtracted** (`a - i32(s.part[g.z].x)`): it took another register for the row, read past the end and got 0. In `bob`
  every second picture then sat a line too low, which shows as shimmer and never in a still. So such values are asked for
  with `select(0, 1, x == 1u)`. `restore check` cannot see this: compare `restore stage` on Windows with the Mac, step by
  step. All 27 programs were looked through for it on 24 December 2026; only `bob` had it.
* Try every change with the FFmpeg that ships, not only with Homebrew's. Ours has no writer for `.m4a` (sound is kept as
  `.mp4`), and sound is always written at 48 or 44.1 kHz because the encoders of Mac and Windows refuse others.
* HEVC on Windows works only through the chip's own encoder (`-hw_encoding 1`), and only with 8 bits.
* A Mac program for Intel chips without any signature hangs for ever on an Apple chip, and nothing can end it. Sign it
  first, if only with `codesign -s -`.
* Every offset in a batch of settings is rounded up to 256 bytes.
* Matroska rounds the time of each picture; the parts are MP4 or MOV for that reason.
* PAL DV keeps its two colours on different lines; 4:2:0 from striped film has a quarter of a line of offset.
* A path to a DVD piece (`VTS_01_1.VOB`) stands for the whole film; `media::source` joins the pieces.
* Release builds contain the names of the folders they were built in, and with them the name of the person.
  `packaging/pack.sh` maps those away and checks every program for it.

## Building

```bash
cargo build --offline --profile fast -p restore-app -p restore-cli --bins --example shot
cargo test --offline --profile fast -p restore-engine -- --test-threads 1      # needs ffmpeg and a graphics chip
cargo test --offline --profile fast -p restore-app
packaging/ffmpeg.sh SOURCE mac|intel|win OUT   # our small FFmpeg: LGPL, only what is needed
packaging/pack.sh OUT FFMPEG_FOLDER     # Mac .dmg, Windows .zip, Linux .tar.gz
```

`RESTORE_WGSL=folder` reads the chip programs from disk instead of the built-in ones, `RESTORE_TIMES=1` tells what each
costs, `RESTORE_SAY=1` tells what happens when, `WGPU_BACKEND=dx12|vulkan|gl|metal` picks the way to the chip.
