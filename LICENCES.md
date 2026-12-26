# Licences

What is inside the app, and what each part asks for. Checked by `packaging/licences.py`, which reads the licence each library states for itself.

## In short

| Part | Licence | May it travel with the app? | What it asks for |
|---|---|---|---|
| The repair engine, the window, the tests | ours: GNU General Public License 3 (`LICENSE`) | yes | that changed versions stay open too |
| 311 Rust libraries (list below) | MIT, Apache 2.0, BSD, ISC, Zlib, Unicode | yes | their licence texts shipped with the app |
| FFmpeg 9.1, our own small build | LGPL 2.1 or later | yes, as a separate program beside the app | say that it is used, ship its licence text, offer its source code and our build recipe (`packaging/ffmpeg.sh`), let people swap it for their own build |
| Making H.264 and HEVC films | the system's own (VideoToolbox on the Mac, Media Foundation on Windows) | yes | nothing: the system's maker has paid for it |
| Making H.264 on Linux | whatever the person's own FFmpeg offers | not shipped by us | nothing |
| The typeface | the system's own | not shipped | nothing |
| Figures with which dates in the picture are read | drawn from DejaVu Sans Bold (free; Bitstream Vera licence) | yes | nothing; it is named in the licence texts |

Not used, on purpose: other people's filters under the GPL (QTGMC and its helpers, and FFmpeg's own `nnedi`, `hqdn3d`, `owdenoise`, `delogo`, `eq` and others), x264 and x265, and any trained model.

**Libraries that need a second look: none.**

## Only for testing, never shipped

| What | Licence | Remarks |
|---|---|---|
| Family tape "Dennedy Christmas 1989 and 1990", short pieces | GNU Free Documentation Licence 1.3 | not in this repository; stills and clips made from it carry the same licence |
| Sveriges Television test clips "Natural Complexity" (2022) | Creative Commons Attribution 4.0 | not in this repository; name Sveriges Television when shown |
| Birthday, garden and lounge films | ours, drawn in Blender | `tests/scenes/scenes.py` |
| VapourBox with QTGMC, to measure against | GPL 3 | not in this repository; nothing of it is in the app |

## Every library

| Licence | Libraries |
|---|---|
| MIT OR Apache-2.0 | accesskit 0.25.2, accesskit_atspi_common 0.21.2, accesskit_consumer 0.39.3, accesskit_macos 0.27.3, accesskit_unix 0.24.2, accesskit_windows 0.35.3, ahash 0.8.17, allocator-api2 0.2.22, arrayvec 0.7.9, as-raw-xcb-connection 1.0.1, ash 0.38.0+1.3.281, async-broadcast 0.7.2, async-recursion 1.2.0, async-trait 0.1.92, bitflags 1.3.2, bitflags 2.13.2, cfg-if 1.0.5, core-foundation 0.9.4, core-foundation-sys 0.8.7, core-graphics 0.23.2, core-graphics-types 0.1.3, crc32fast 1.5.6, crossbeam-utils 0.8.23, displaydoc 0.2.7, document-features 0.2.12, downcast-rs 1.2.1, ecolor 0.38.1, eframe 0.38.1, egui 0.38.1, egui-wgpu 0.38.1, egui-winit 0.38.1, egui_system_font_provider 0.38.1, either 1.19.0, emath 0.38.1, enumflags2 0.7.12, enumflags2_derive 0.7.12, epaint 0.38.1, errno 0.3.15, euclid 0.22.14, fdeflate 0.3.7, flate2 1.1.11, font-types 0.12.7, foreign-types 0.5.0, foreign-types-macros 0.2.4, foreign-types-shared 0.3.1, form_urlencoded 1.2.3, futures-core 0.3.34, futures-io 0.3.34, futures-macro 0.3.34, futures-task 0.3.34, futures-util 0.3.34, getrandom 0.4.4, gpu-allocator 0.28.0, guillotiere 0.7.0, half 2.7.1, hashbrown 0.16.1, hashbrown 0.17.2, hex 0.4.3, idna 1.1.0, image 0.25.10, itertools 0.15.0, itoa 1.0.19, khronos-egl 6.0.0, libc 0.2.192, litrs 1.1.0, lock_api 0.4.14, log 0.4.35, memmap2 0.9.12, naga 30.0.2, naga-types 30.0.2, num-complex 0.4.6, num-integer 0.1.47, num-traits 0.2.19, once_cell 1.21.4, ordered-stream 0.2.1, parking_lot 0.12.5, parking_lot_core 0.9.12, percent-encoding 2.3.2, piper 0.2.5, png 0.18.1, poll-promise 0.3.0, pollster 1.0.3, polycool 0.4.0, presser 0.3.1, primal-check 0.3.4, proc-macro-crate 3.5.0, proc-macro2 1.0.107, profiling 1.0.18, quote 1.0.47, range-alloc 0.1.5, raw-window-metal 1.1.0, read-fonts 0.46.0, renderdoc-sys 1.1.0, rustfft 6.4.1, scoped-tls 1.0.1, scopeguard 1.2.0, serde 1.0.230, serde_core 1.0.230, serde_derive 1.0.230, serde_json 1.0.157, serde_repr 0.1.21, signal-hook-registry 1.4.9, siphasher 1.0.5, skrifa 0.49.0, smallvec 1.16.7, smol_str 0.2.2, stable_deref_trait 1.2.1, static_assertions 1.1.0, strength_reduce 0.2.4, syn 2.0.119, syn 3.0.10, sys-locale 0.3.2, thiserror 1.0.69, thiserror 2.0.24, thiserror-impl 1.0.69, thiserror-impl 2.0.24, toml_datetime 1.1.3+spec-1.1.0, toml_edit 0.25.22+spec-1.1.0, toml_parser 1.1.7+spec-1.1.0, transpose 0.2.3, type-map 0.5.1, unicode-script 0.5.9, unicode-segmentation 1.14.0, unicode-width 0.2.3, url 2.5.9, web-time 1.1.0, webbrowser 1.2.8, wgpu 30.0.2, wgpu-core 30.0.2, wgpu-core-deps-apple 30.0.2, wgpu-core-deps-windows-linux-android 30.0.2, wgpu-hal 30.0.2, wgpu-naga-bridge 30.0.2, wgpu-types 30.0.2, windows 0.62.2, windows-collections 0.3.2, windows-core 0.62.2, windows-future 0.3.2, windows-implement 0.60.2, windows-interface 0.59.3, windows-link 0.2.1, windows-numerics 0.3.1, windows-result 0.4.1, windows-strings 0.5.1, windows-sys 0.52.0, windows-sys 0.61.2, windows-targets 0.52.6, windows-threading 0.2.1, windows_x86_64_gnu 0.52.6, x11rb 0.13.2, x11rb-protocol 0.13.2 |
| MIT | block2 0.5.1, block2 0.6.2, calloop 0.13.0, calloop-wayland-source 0.3.0, dispatch 0.2.0, dlib 0.5.3, endi 1.1.1, harfrust 0.15.0, libm 0.2.16, objc-sys 0.3.5, objc2 0.5.3, objc2 0.6.5, objc2-app-kit 0.2.2, objc2-encode 4.1.0, objc2-foundation 0.2.2, objc2-foundation 0.3.2, ordered-float 5.5.1, phf 0.14.0, phf_generator 0.14.0, phf_macros 0.14.0, phf_shared 0.14.0, quick-xml 0.41.0, realfft 3.5.1, rfd 0.18.0, simd-adler32 0.3.10, slab 0.4.12, smithay-client-toolkit 0.19.2, strict-num 0.1.1, synstructure 0.14.0, tracing 0.1.45, tracing-attributes 0.1.32, tracing-core 0.1.37, wayland-backend 0.3.17, wayland-client 0.31.15, wayland-csd-frame 0.3.0, wayland-cursor 0.31.14, wayland-protocols 0.32.13, wayland-protocols-plasma 0.3.12, wayland-protocols-wlr 0.3.12, wayland-scanner 0.31.11, wayland-sys 0.31.11, winnow 1.0.5, x11-dl 2.21.0, xcursor 0.3.12, xkbcommon-dl 0.4.2, yeslogic-fontconfig-sys 6.0.2, zbus 5.19.0, zbus-lockstep 0.5.2, zbus-lockstep-macros 0.5.2, zbus_macros 5.19.0, zbus_names 4.3.5, zbus_xml 5.2.1, zcheapstr 1.4.0, zmij 1.0.23, zvariant 5.15.1, zvariant_derive 5.15.1, zvariant_utils 4.2.0 |
| Apache-2.0 OR MIT | async-channel 2.5.0, async-executor 1.14.1, async-io 2.7.0, async-lock 3.5.0, async-process 2.6.0, async-signal 0.2.15, async-task 4.8.0, atomic-waker 1.1.2, atspi 0.29.0, atspi-common 0.13.0, atspi-proxies 0.13.0, bit-set 0.10.0, bit-vec 0.9.1, blocking 1.7.0, color 0.3.3, concurrent-queue 2.5.0, equivalent 1.0.3, event-listener 5.4.2, event-listener-strategy 0.5.4, fastrand 2.5.0, fearless_simd 1.4.0, fearless_simd_macros 0.1.0, fontique 0.13.0, futures-lite 2.7.0, glifo 0.5.0, idna_adapter 1.2.2, indexmap 2.15.0, kurbo 0.13.2, linebender_resource_handle 0.1.1, nohash-hasher 0.2.0, parking 2.2.1, parlance 0.1.2, peniko 0.6.1, pin-project-lite 0.2.19, polling 3.12.0, rustc-hash 1.1.0, rustc-hash 2.1.5, utf8_iter 1.1.0, utf_types 1.0.0, uuid 1.30.0, vello_common 0.4.0, vello_cpu 0.4.0 |
| Unicode-3.0 | icu_collections 2.4.0, icu_locale_core 2.4.0, icu_normalizer 2.4.0, icu_normalizer_data 2.4.0, icu_properties 2.4.0, icu_properties_data 2.4.0, icu_provider 2.4.0, litemap 0.8.3, potential_utf 0.1.6, tinystr 0.8.5, writeable 0.6.4, yoke 0.8.4, yoke-derive 0.8.4, zerofrom 0.1.8, zerofrom-derive 0.1.8, zerotrie 0.2.5, zerovec 0.11.9, zerovec-derive 0.11.7 |
| Zlib OR Apache-2.0 OR MIT | bytemuck 1.25.2, bytemuck_derive 1.12.1, dispatch2 0.3.1, objc2-app-kit 0.3.2, objc2-core-foundation 0.3.2, objc2-core-graphics 0.3.2, objc2-core-text 0.3.2, objc2-metal 0.3.2, objc2-quartz-core 0.3.2, objc2-uniform-type-identifiers 0.3.2 |
| Apache-2.0 | accesskit_winit 0.34.3, codespan-reporting 0.13.1, gethostname 1.1.0, glutin_wgl_sys 0.6.1, spirv 0.4.0+sdk-1.4.341.0, unicode-general-category 1.1.0, winit 0.30.13 |
| MIT OR Apache-2.0 OR Zlib | cursor-icon 1.2.0, glow 0.17.0, raw-window-handle 0.6.2, xkeysym 0.2.1 |
| Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | linux-raw-sys 0.12.1, linux-raw-sys 0.4.15, rustix 0.38.44, rustix 1.1.7 |
| BSD-2-Clause OR Apache-2.0 OR MIT | zerocopy 0.8.66, zerocopy-derive 0.8.66 |
| (MIT OR Apache-2.0) AND Unicode-3.0 | unicode-ident 1.0.27, unicode-properties 0.1.5 |
| MIT OR Zlib OR Apache-2.0 | miniz_oxide 0.8.9, miniz_oxide 0.9.1 |
| Unlicense OR MIT | byteorder-lite 0.1.0, memchr 2.8.4 |
| BSD-3-Clause OR Apache-2.0 | moxcms 0.8.2, pxfm 0.2.3 |
| BSD-3-Clause | tiny-skia 0.12.0, tiny-skia-path 0.12.0 |
| Zlib | foldhash 0.2.0 |
| Apache-2.0 OR GPL-2.0-only | self_cell 1.3.0 |
| 0BSD OR MIT OR Apache-2.0 | adler2 2.0.1 |
| ISC | libloading 0.8.9 |
| Apache-2.0 AND MIT | dpi 0.1.2 |
| BSD-2-Clause | arrayref 0.3.9 |
