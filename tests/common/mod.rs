//! Test signal generators shared by the differential tests.
#![allow(dead_code)]

/// xorshift64*: small, fast, deterministic.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn i16(&mut self) -> i16 {
        self.next_u64() as i16
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next_u64() % n
    }
    pub fn f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn bytes<const N: usize>(&mut self) -> [u8; N] {
        core::array::from_fn(|_| self.next_u64() as u8)
    }
}

fn clip(x: f64) -> i16 {
    x.round().clamp(-32768.0, 32767.0) as i16
}

/// A named test signal, `frames * 160` samples long.
pub struct Signal {
    pub name: String,
    pub pcm: Vec<i16>,
}

/// The fixed signal corpus: tones, sweeps, noise, full-scale and edge cases,
/// plus a crude voiced/unvoiced "speech-like" source-filter signal.
pub fn corpus(frames: usize) -> Vec<Signal> {
    let n = frames * 160;
    let t = |i: usize| i as f64 / 8000.0;
    let mut v = Vec::new();
    let mut push = |name: &str, pcm: Vec<i16>| {
        v.push(Signal {
            name: name.into(),
            pcm,
        })
    };

    push("silence", vec![0; n]);
    push("dc_max", vec![i16::MAX; n]);
    push("dc_min", vec![i16::MIN; n]);
    push(
        "alternating_full_scale",
        (0..n)
            .map(|i| if i % 2 == 0 { i16::MAX } else { i16::MIN })
            .collect(),
    );
    push(
        "impulses",
        (0..n)
            .map(|i| if i % 97 == 0 { 30000 } else { 0 })
            .collect(),
    );
    for &(f, a) in &[
        (100.0, 1000.0),
        (440.0, 8000.0),
        (1000.0, 32767.0),
        (3400.0, 20000.0),
        (3999.0, 16000.0),
    ] {
        push(
            &format!("sine_{f}hz_{a}"),
            (0..n)
                .map(|i| clip(a * (2.0 * std::f64::consts::PI * f * t(i)).sin()))
                .collect(),
        );
    }
    push(
        "chirp_50_3950",
        (0..n)
            .map(|i| {
                let tt = t(i);
                let dur = n as f64 / 8000.0;
                let ph =
                    2.0 * std::f64::consts::PI * (50.0 * tt + (3900.0 / (2.0 * dur)) * tt * tt);
                clip(12000.0 * ph.sin())
            })
            .collect(),
    );
    push(
        "square_200hz_clipped",
        (0..n)
            .map(|i| if (i / 20) % 2 == 0 { 32767 } else { -32768 })
            .collect(),
    );

    let mut rng = Rng::new(1);
    push("white_noise_full", (0..n).map(|_| rng.i16()).collect());
    let mut rng = Rng::new(2);
    push(
        "white_noise_quiet",
        (0..n).map(|_| rng.i16() >> 8).collect(),
    );
    let mut rng = Rng::new(3);
    push(
        "noise_bursts",
        (0..n)
            .map(|i| if (i / 800) % 2 == 0 { rng.i16() } else { 0 })
            .collect(),
    );

    // Source-filter "speech": glottal pulse train or noise through a
    // slowly moving 2-pole resonator, with a syllable-rate envelope.
    let mut rng = Rng::new(4);
    let (mut y1, mut y2) = (0.0f64, 0.0f64);
    let mut speech = Vec::with_capacity(n);
    for i in 0..n {
        let tt = t(i);
        let voiced = (tt * 3.0).fract() < 0.7;
        let f0 = 110.0 + 40.0 * (tt * 1.3).sin();
        let src = if voiced {
            if (tt * f0).fract() < f0 / 8000.0 {
                1.0
            } else {
                0.0
            }
        } else {
            rng.f64() - 0.5
        };
        let formant = 500.0 + 1500.0 * (0.5 + 0.5 * (tt * 2.1).sin());
        let r = 0.97f64;
        let w = 2.0 * std::f64::consts::PI * formant / 8000.0;
        let y = src + 2.0 * r * w.cos() * y1 - r * r * y2;
        y2 = y1;
        y1 = y;
        let env = (std::f64::consts::PI * (tt * 3.0).fract()).sin();
        speech.push(clip(4000.0 * env * y));
    }
    push("speech_like", speech);

    let mut rng = Rng::new(5);
    push("random_walk", {
        let mut x: i32 = 0;
        (0..n)
            .map(|_| {
                x = (x + (rng.i16() as i32 >> 6)).clamp(-32768, 32767);
                x as i16
            })
            .collect()
    });
    v
}

pub fn frames(pcm: &[i16]) -> impl Iterator<Item = &[i16; 160]> {
    pcm.chunks_exact(160).map(|c| c.try_into().unwrap())
}
