//! Differential tests: the Rust port against the vendored libgsm C code.
//! Every test asserts byte-for-byte / sample-for-sample equality.

mod common;

use common::{corpus, frames, Rng};
use gsm610::{Decoder, Encoder, FrameParams};
use gsm_ref::Gsm;

const FRAMES: usize = 250; // 5 s per signal

fn encode_both(pcm: &[i16]) -> (Vec<[u8; 33]>, Vec<[u8; 33]>) {
    let mut rs = Encoder::new();
    let mut c = Gsm::new();
    frames(pcm).map(|f| (rs.encode(f), c.encode(f))).unzip()
}

#[test]
fn encoder_matches_c_on_corpus() {
    for sig in corpus(FRAMES) {
        let (rs, c) = encode_both(&sig.pcm);
        for (i, (a, b)) in rs.iter().zip(c.iter()).enumerate() {
            assert_eq!(
                a, b,
                "signal {} frame {i}: encoder output differs",
                sig.name
            );
        }
    }
}

#[test]
fn encoder_matches_c_on_random_segment_mix() {
    // Each frame switches to a different signal type and level, which
    // stresses the filter state carried across frame boundaries.
    for seed in 0..8 {
        let mut rng = Rng::new(100 + seed);
        let mut pcm = Vec::with_capacity(400 * 160);
        let mut phase = 0.0f64;
        for _ in 0..400 {
            let kind = rng.below(6);
            let amp = [1, 16, 256, 4096, 16384, 32767][rng.below(6) as usize] as f64;
            let freq = 50.0 + rng.f64() * 3900.0;
            for _ in 0..160 {
                phase += 2.0 * std::f64::consts::PI * freq / 8000.0;
                let x = match kind {
                    0 => 0.0,
                    1 => amp * phase.sin(),
                    2 => amp * (rng.f64() * 2.0 - 1.0),
                    3 => {
                        if phase.sin() >= 0.0 {
                            amp
                        } else {
                            -amp
                        }
                    }
                    4 => amp,
                    _ => rng.i16() as f64,
                };
                pcm.push(x.round().clamp(-32768.0, 32767.0) as i16);
            }
        }
        let (rs, c) = encode_both(&pcm);
        assert_eq!(rs, c, "seed {seed}: encoder output differs");
    }
}

#[test]
fn decoder_matches_c_on_encoded_corpus() {
    for sig in corpus(FRAMES) {
        let (_, encoded) = encode_both(&sig.pcm);
        let mut rs = Decoder::new();
        let mut c = Gsm::new();
        for (i, frame) in encoded.iter().enumerate() {
            let mut a = [0i16; 160];
            let mut b = [0i16; 160];
            rs.decode(frame, &mut a).unwrap();
            assert_eq!(c.decode(frame, &mut b), 0);
            assert_eq!(
                a, b,
                "signal {} frame {i}: decoder output differs",
                sig.name
            );
        }
    }
}

#[test]
fn decoder_matches_c_on_random_bitstreams() {
    // Arbitrary bits with a valid magic nibble: covers out-of-range lags,
    // every gain, grid and RPE code, and extreme LARs.
    for seed in 0..10 {
        let mut rng = Rng::new(seed);
        let mut rs = Decoder::new();
        let mut c = Gsm::new();
        for i in 0..5000 {
            let mut frame: [u8; 33] = rng.bytes();
            frame[0] = (frame[0] & 0x0F) | 0xD0;
            let mut a = [0i16; 160];
            let mut b = [0i16; 160];
            rs.decode(&frame, &mut a).unwrap();
            assert_eq!(c.decode(&frame, &mut b), 0);
            assert_eq!(a, b, "seed {seed} frame {i}: decoder output differs");
        }
    }
}

#[test]
fn bad_magic_is_rejected_like_c() {
    let mut rng = Rng::new(7);
    let mut rs = Decoder::new();
    let mut c = Gsm::new();
    for _ in 0..1000 {
        let frame: [u8; 33] = rng.bytes();
        let mut out = [0i16; 160];
        let rs_ok = rs.decode(&frame, &mut out).is_ok();
        let c_ok = c.decode(&frame, &mut out) == 0;
        assert_eq!(rs_ok, c_ok);
        assert_eq!(rs_ok, frame[0] >> 4 == 0xD);
    }
}

#[test]
fn wav49_encoder_matches_c() {
    for sig in corpus(FRAMES) {
        let mut rs = Encoder::new();
        let mut c = Gsm::new_wav49();
        for (i, block) in sig.pcm.chunks_exact(320).enumerate() {
            let block: &[i16; 320] = block.try_into().unwrap();
            assert_eq!(
                rs.encode_wav49(block),
                c.encode_wav49(block),
                "signal {} block {i}",
                sig.name
            );
        }
    }
}

#[test]
fn wav49_decoder_matches_c() {
    for seed in 0..5 {
        let mut rng = Rng::new(1000 + seed);
        let mut rs = Decoder::new();
        let mut c = Gsm::new_wav49();
        for i in 0..3000 {
            let block: [u8; 65] = rng.bytes();
            let mut a = [0i16; 320];
            let mut b = [0i16; 320];
            rs.decode_wav49(&block, &mut a);
            c.decode_wav49(&block, &mut b);
            assert_eq!(a, b, "seed {seed} block {i}: WAV49 decoder output differs");
        }
    }
}

fn to_c_order(p: &FrameParams) -> [i16; 76] {
    let mut v = Vec::with_capacity(76);
    v.extend_from_slice(&p.larc);
    for s in 0..4 {
        v.extend_from_slice(&[p.nc[s], p.bc[s], p.mc[s], p.xmaxc[s]]);
        v.extend_from_slice(&p.xmc[s * 13..s * 13 + 13]);
    }
    v.try_into().unwrap()
}

#[test]
fn params_unpack_and_pack_match_explode_and_implode() {
    let mut rng = Rng::new(42);
    let mut c = Gsm::new();
    for _ in 0..20_000 {
        let mut frame: [u8; 33] = rng.bytes();
        frame[0] = (frame[0] & 0x0F) | 0xD0;
        let p = FrameParams::unpack(&frame).unwrap();
        assert_eq!(Some(to_c_order(&p)), c.explode(&frame));
        assert_eq!(p.pack(), frame);
        assert_eq!(c.implode(&to_c_order(&p)), frame);
    }
}

#[test]
fn encoders_and_decoders_are_independent_of_each_other() {
    // libgsm shares one struct between both directions; the Rust types are
    // separate. A fresh pair must give the same result as the C reference
    // using two separate handles.
    let sig = &corpus(20)[12];
    let mut enc = Encoder::new();
    let mut dec = Decoder::new();
    let mut c_enc = Gsm::new();
    let mut c_dec = Gsm::new();
    for f in frames(&sig.pcm) {
        let a = enc.encode(f);
        let b = c_enc.encode(f);
        assert_eq!(a, b);
        let mut x = [0; 160];
        let mut y = [0; 160];
        dec.decode(&a, &mut x).unwrap();
        c_dec.decode(&b, &mut y);
        assert_eq!(x, y);
    }
}

/// Long randomized differential run. Not part of the default test run:
/// `GSM_FUZZ_FRAMES=2000000 cargo test --release -- --ignored`.
#[test]
#[ignore]
fn long_differential_fuzz() {
    let total: usize = std::env::var("GSM_FUZZ_FRAMES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(500_000);
    let mut rng = Rng::new(0xC0DEC);
    let (mut enc, mut c_enc) = (Encoder::new(), Gsm::new());
    let (mut dec, mut c_dec) = (Decoder::new(), Gsm::new());
    for i in 0..total {
        let shift = rng.below(16) as u32;
        let pcm: [i16; 160] = core::array::from_fn(|_| rng.i16() >> shift);
        let a = enc.encode(&pcm);
        assert_eq!(a, c_enc.encode(&pcm), "encode frame {i}");
        let mut frame: [u8; 33] = if rng.below(2) == 0 { a } else { rng.bytes() };
        frame[0] = (frame[0] & 0x0F) | 0xD0;
        let mut x = [0; 160];
        let mut y = [0; 160];
        dec.decode(&frame, &mut x).unwrap();
        c_dec.decode(&frame, &mut y);
        assert_eq!(x, y, "decode frame {i}");
    }
}
