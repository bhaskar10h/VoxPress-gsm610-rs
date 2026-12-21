#!/usr/bin/env bash
# Cross-checks gsm610 against an independent toolchain: ffmpeg linked with
# the system libgsm (encoders `libgsm`, `libgsm_ms`) and ffmpeg's own GSM
# decoders. Every comparison must be byte-identical.
#
# Needs: ffmpeg built with --enable-libgsm (Debian/Ubuntu `ffmpeg` is), cmp.
set -euo pipefail

cd "$(dirname "$0")/.."
cargo build --quiet --release --example gsmcli --features std
CLI=target/release/examples/gsmcli
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
ff() { ffmpeg -hide_banner -loglevel error -y "$@"; }

# 6 s of test audio: a gliding tone mixed with pink noise, 8 kHz mono s16.
ff -f lavfi -i "sine=frequency=220:beep_factor=3:duration=6" \
   -f lavfi -i "anoisesrc=color=pink:amplitude=0.15:duration=6:seed=7" \
   -filter_complex "[0][1]amix=inputs=2,volume=2" -ar 8000 -ac 1 -c:a pcm_s16le "$T/in.wav"

"$CLI" encode "$T/in.wav" "$T/ours.gsm" 2>/dev/null
"$CLI" encode "$T/in.wav" "$T/ours49.wav" 2>/dev/null
ff -i "$T/in.wav" -c:a libgsm -f gsm "$T/ff.gsm"
ff -i "$T/in.wav" -c:a libgsm_ms "$T/ff49.wav"

data() { python3 -c 'import sys,struct;b=open(sys.argv[1],"rb").read();i=b.find(b"data");n=struct.unpack("<I",b[i+4:i+8])[0];sys.stdout.buffer.write(b[i+8:i+8+n])' "$1"; }

cmp "$T/ours.gsm" "$T/ff.gsm" && echo "ok  standard frames: byte-identical to ffmpeg+libgsm"
cmp <(data "$T/ours49.wav") <(data "$T/ff49.wav") && echo "ok  WAV49 blocks:    byte-identical to ffmpeg+libgsm_ms"

"$CLI" decode "$T/ours.gsm" "$T/ours_dec.raw" 2>/dev/null
"$CLI" decode "$T/ours49.wav" "$T/ours49_dec.raw" 2>/dev/null
ff -f gsm -i "$T/ours.gsm" -f s16le "$T/ff_dec.raw"
ff -i "$T/ours49.wav" -f s16le "$T/ff49_dec.raw"
cmp "$T/ours_dec.raw" "$T/ff_dec.raw" && echo "ok  standard decode: sample-identical to ffmpeg"
cmp "$T/ours49_dec.raw" "$T/ff49_dec.raw" && echo "ok  WAV49 decode:    sample-identical to ffmpeg"
