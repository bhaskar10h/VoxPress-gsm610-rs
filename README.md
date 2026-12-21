# gsm610

A safe, `no_std`, allocation-free Rust port of [libgsm](https://www.quut.com/gsm/), the reference C implementation of the ETSI GSM 06.10 full-rate speech codec (RPE-LTP, 13 kbit/s).

The port is **bit-exact** with the C library. Every encoded byte and every decoded sample matches libgsm 1.0.19, the version in Android's `external/libgsm`.

```
encode_1s   rust 417 µs   C (-O3) 410 µs
decode_1s   rust 135 µs   C (-O3) 142 µs
```

## Why

libgsm is ~3,600 lines of 1990s fixed-point C. It's small enough to port by hand, and it uses all the usual codec techniques: LPC analysis, Schur recursion, a lattice filter, long-term (pitch) prediction, and APCM quantization in 16/32-bit saturating arithmetic. It's a good testbed for the C-to-Rust workflow that codec teams use now: port function by function, then prove the new code is identical to the old.

## How it was verified

Matching the C output "most of the time" isn't enough for a codec, so the verification has four layers:

| Layer | What it checks | Where |
|---|---|---|
| Arithmetic vectors | libgsm's own `add_test.dta` (258 cases) plus 1,000,000 random inputs per primitive, compared with the C functions in `add.c` | `tests/arith.rs` |
| Differential tests | Rust vs. the vendored C (built by `cc`, linked via FFI) on 17 signals × 250 frames: tones, chirps, full-scale square waves, noise, impulses, DC at both rails, and a source-filter speech model. Also decoding of 50,000 random bitstreams, WAV49 in both directions, and pack/unpack against `gsm_explode`/`gsm_implode` | `tests/bitexact.rs` |
| Long fuzz | 2,000,000 random frames (mixed levels, encoded and random bitstreams) through both implementations, frame state carried throughout | `cargo test --release -- --ignored` |
| Independent toolchain | Encoded files are byte-identical to ffmpeg + the system libgsm, and ffmpeg's own GSM decoders return the same samples | `scripts/ffmpeg-crosscheck.sh` |

Tests run in debug mode by default, so Rust's integer overflow checks and the `debug_assert!` invariants from the C code are active the whole time.

I also mutation-tested the suite: changing one table entry (`QLB[0]`) fails 6 of 9 tests. Replacing the preprocessor's 16-bit truncation with a clamp does not fail any test. That isn't a gap in the tests: I instrumented the filter state, and its maximum over the corpus is 0.997 × 2^30, so truncation and clamping can't give different results there. The truncation stays to mirror the C exactly.

## Usage

```rust
use gsm610::{Decoder, Encoder, FRAME_SAMPLES};

let mut enc = Encoder::new();
let mut dec = Decoder::new();

let pcm = [0i16; FRAME_SAMPLES];          // 20 ms, 8 kHz mono
let frame: [u8; 33] = enc.encode(&pcm);   // standard libgsm frame

let mut out = [0i16; FRAME_SAMPLES];
dec.decode(&frame, &mut out)?;
```

* `Encoder::encode_wav49` / `Decoder::decode_wav49` handle the Microsoft GSM 6.10 packing (`WAVE_FORMAT_GSM610`, two frames in 65 bytes).
* `FrameParams` exposes the 76 coded parameters (like `gsm_explode`/`gsm_implode`), with `pack`/`unpack` for both packings.

### CLI

```
cargo run --release --features std --example gsmcli -- encode speech.wav speech.gsm
cargo run --release --features std --example gsmcli -- decode speech.gsm out.wav
cargo run --release --features std --example gsmcli -- encode speech.wav gsm610.wav   # WAV49, plays in most players
```

Input must be 16-bit mono PCM at 8 kHz.

## Design notes

**Type mapping.** C `word` (`short`) maps to `i16`. C `longword` is declared `long`, which is 64 bits on LP64 targets such as Linux, macOS and Android arm64. A few intermediate results rely on that headroom, so the port uses `i64` and saturates at the 32-bit bounds exactly where the C macros do.

**Implicit narrowing.** C silently converts `int`/`long` results to `short` in about a dozen places, for example `GSM_MULT_R` results, `SASR(L_z2, 15)` in the preprocessor, and `xM[i] << temp1` in APCM quantization. Each one is an explicit `as i16` in the port. Clamping instead of truncating is the most likely way to break bit-exactness, and the differential tests catch it.

**Separate encoder and decoder.** libgsm uses one `gsm_state` struct for both directions, so using one handle for both silently corrupts the state. The Rust API has separate `Encoder` and `Decoder` types, each holding only its own state.

**WAV49 without hidden state.** In C, WAV49 frames alternate between 32 and 33 bytes through a `frame_index` flag stored in the handle. The Rust API works on whole 65-byte blocks instead, so callers can't get the two halves out of sync.

**Indices instead of negative pointers.** The C code passes pointers into the middle of a 280-sample history buffer and indexes them negatively (`dp[-120..-1]`). The port passes the buffer plus a base index, so every access is bounds-checked and the code still follows the C closely.

**One optimization.** The pitch-lag search (81 lags × 40 multiply-adds per sub-segment) is the encoder hot spot. The C accumulates in a 64-bit `long`. Because the scaling step limits |wt| to 512 and |dp| to 32768, the sum is at most 40 × 512 × 32768 = 671,088,640 < 2^31. So an `i32` accumulator gives the same result and lets LLVM vectorize the loop. That change took the encoder from 8% slower than C to on par. A `debug_assert!` checks the bound on every frame in debug builds.

**Scope.** The port covers libgsm's default build (`-DSASR -DWAV49`), the same configuration used in AOSP's `Android.bp`. The optional `FAST`/`USE_FLOAT_MUL` float paths and `LTP_CUT` are not ported, because they are off by default and are not bit-exact with the standard anyway.

## Benchmarks

Measured with `GSM_REF_OPT=3 cargo bench`: each iteration codes 1 s of audio (50 frames) on a 2-vCPU Intel Xeon cloud VM, rustc 1.97 (release, thin LTO) against gcc 13.3.

| | Rust | C `-O2` (libgsm default) | C `-O3` |
|---|---|---|---|
| Encode 1 s | 417 µs | 463 µs | 410 µs |
| Decode 1 s | 135 µs | 156 µs | 142 µs |

Both run at roughly 2,400× real time for encoding. Treat the numbers as indicative; they come from a shared VM.

## Repository layout

```
src/            the port: arith, preprocess, lpc, short_term, long_term, rpe, codec, params
gsm-ref/        test-only crate: vendored libgsm C + FFI wrapper (the only `unsafe` in the repo)
tests/          arithmetic vectors, differential tests, long fuzz
benches/        criterion: Rust vs C
examples/       gsmcli (WAV/raw <-> GSM)
scripts/        ffmpeg cross-check
.gitlab-ci.yml  fmt, clippy, debug + release tests, 1M-frame fuzz, no_std Cortex-M build, ffmpeg check
Dockerfile      CI image (Rust, clang, ffmpeg, thumbv7em target)
```

The library is `#![no_std]` and `#![forbid(unsafe_code)]`. Each encoder needs about 0.7 KB of state and each decoder about 0.4 KB, with no heap.

## Running it

```
cargo test                                   # all bit-exact tests (debug)
GSM_FUZZ_FRAMES=2000000 cargo test --release --test bitexact -- --ignored
GSM_REF_OPT=3 cargo bench
./scripts/ffmpeg-crosscheck.sh               # needs ffmpeg with libgsm
CC=clang cargo test                          # build the C reference with clang
```

## License

Derived from libgsm by Jutta Degener and Carsten Bormann (TU Berlin) and distributed under the same permissive terms. See [COPYRIGHT](COPYRIGHT).
