#!/bin/bash
# Builds the small FFmpeg that is shipped beside the app: LGPL 2.1 or later, nothing from the GPL parts,
# no outside libraries, no network. Usage: ffmpeg.sh SOURCE_FOLDER mac|intel|win OUTPUT_FOLDER [JOBS]
# "mac" is for Apple chips, "intel" for older Macs; `lipo -create` makes one program of the two.
set -e
src="$(cd "$1" && pwd)"; what="$2"; mkdir -p "$3"; out="$(cd "$3" && pwd)"; jobs="${4:-4}"
work="$out/build-$what"
mkdir -p "$work"; cd "$work"
# Reading: every decoder and container that FFmpeg has of its own. Writing: only what the app writes.
common=(
  --prefix=/usr/local --disable-autodetect --disable-doc --disable-ffplay --disable-network --disable-debug
  --disable-encoders --disable-muxers --disable-devices --disable-filters --disable-protocols --disable-hwaccels --disable-bsfs
  --enable-indev=lavfi
  --enable-encoder=aac,pcm_s16le,pcm_s24le,pcm_f32le,prores_ks,mpeg4,rawvideo,wrapped_avframe,png,mjpeg,ffv1
  --enable-muxer=mp4,mov,rawvideo,null,data,wav,matroska,pcm_s16le,pcm_f32le,image2,image2pipe,concat,ffmetadata
  --enable-protocol=file,pipe,concat,fd
  --enable-bsf=aac_adtstoasc,h264_mp4toannexb,hevc_mp4toannexb,extract_extradata,h264_metadata,hevc_metadata,null,vp9_superframe_split,av1_frame_merge,dca_core,mpeg4_unpack_bframes,setts
  --enable-filter=scale,format,aformat,aresample,null,anull,color,sine,anullsrc,select,aselect,setpts,asetpts,trim,atrim,setsar,setdar,fps,crop,pan,volume,apad,buffer,buffersink,abuffer,abuffersink,concat
  --enable-pthreads --enable-static --disable-shared
)
# The assembler is wanted for speed on Intel chips; without it everything still works.
command -v nasm >/dev/null || asm=--disable-x86asm
case "$what" in
  mac|intel) cpu=arm64; cross=; [ "$what" = intel ] && { cpu=x86_64; cross="--enable-cross-compile --target-os=darwin $asm"; }
       "$src/configure" "${common[@]}" --arch=$cpu --cc="clang -arch $cpu" $cross \
         --extra-cflags="-mmacosx-version-min=11.0" --extra-ldflags="-mmacosx-version-min=11.0" \
         --enable-videotoolbox --enable-audiotoolbox --enable-encoder=h264_videotoolbox,hevc_videotoolbox,prores_videotoolbox,aac_at ;;
  win) "$src/configure" "${common[@]}" --target-os=mingw32 --arch=x86_64 --cross-prefix=x86_64-w64-mingw32- --enable-cross-compile $asm \
         --disable-pthreads --enable-w32threads --extra-ldflags="-static -static-libgcc" \
         --enable-mediafoundation --enable-encoder=h264_mf,hevc_mf,aac_mf ;;
esac
make -j"$jobs" ffmpeg$([ "$what" = win ] && echo .exe) ffprobe$([ "$what" = win ] && echo .exe)
mkdir -p "$out/$what"
for p in ffmpeg ffprobe; do
  [ "$what" = win ] && p="$p.exe"
  cp "$p" "$out/$what/$p"
  # An Intel program without any signature hangs for ever on a Mac with an Apple chip, instead of ending with an error.
  [ "$what" = win ] || codesign --force --sign - "$out/$what/$p"
done
grep -E "^#define (FFMPEG_LICENSE|CONFIG_GPL|CONFIG_NONFREE|CONFIG_VERSION3)" config.h config_components.h 2>/dev/null || true
ls -la "$out/$what"
