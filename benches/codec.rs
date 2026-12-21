//! Rust port vs. the C reference, same machine, same input.
//! Each iteration codes 1 s of audio (50 frames).

use criterion::{black_box, criterion_group, criterion_main, Criterion, Throughput};
use gsm610::{Decoder, Encoder};
use gsm_ref::Gsm;

const FRAMES: usize = 50;

fn input() -> Vec<[i16; 160]> {
    // Deterministic speech-like input: a decaying harmonic series plus noise.
    let mut seed: u32 = 12345;
    (0..FRAMES)
        .map(|f| {
            core::array::from_fn(|i| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let t = (f * 160 + i) as f32 / 8000.0;
                let mut x = 0.0f32;
                for h in 1..8 {
                    x += (2.0 * core::f32::consts::PI * 120.0 * h as f32 * t).sin() / h as f32;
                }
                (6000.0 * x) as i16 + ((seed >> 20) as i16 - 2048)
            })
        })
        .collect()
}

fn bench(c: &mut Criterion) {
    let pcm = input();
    let mut g = c.benchmark_group("encode_1s");
    g.throughput(Throughput::Elements(FRAMES as u64));
    g.bench_function("rust", |b| {
        let mut enc = Encoder::new();
        b.iter(|| {
            for f in &pcm {
                black_box(enc.encode(black_box(f)));
            }
        })
    });
    g.bench_function("c_libgsm", |b| {
        let mut enc = Gsm::new();
        b.iter(|| {
            for f in &pcm {
                black_box(enc.encode(black_box(f)));
            }
        })
    });
    g.finish();

    let mut tmp = Gsm::new();
    let frames: Vec<[u8; 33]> = pcm.iter().map(|f| tmp.encode(f)).collect();
    let mut g = c.benchmark_group("decode_1s");
    g.throughput(Throughput::Elements(FRAMES as u64));
    g.bench_function("rust", |b| {
        let mut dec = Decoder::new();
        let mut out = [0i16; 160];
        b.iter(|| {
            for f in &frames {
                dec.decode(black_box(f), &mut out).unwrap();
                black_box(&out);
            }
        })
    });
    g.bench_function("c_libgsm", |b| {
        let mut dec = Gsm::new();
        let mut out = [0i16; 160];
        b.iter(|| {
            for f in &frames {
                dec.decode(black_box(f), &mut out);
                black_box(&out);
            }
        })
    });
    g.finish();
}

criterion_group!(benches, bench);
criterion_main!(benches);
