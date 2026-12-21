//! 4.2.4 .. 4.2.7 LPC analysis: autocorrelation, Schur recursion for the
//! reflection coefficients, transformation to log-area ratios and their
//! quantization. Port of libgsm `lpc.c` (integer path).

use crate::arith::{abs, add, div, mult, mult_r, norm, Longword, Word, MIN_WORD};

/// 4.2.4 Autocorrelation with dynamic scaling. `s` is scaled in place and
/// scaled back afterwards; the round trip loses the low bits, exactly as in
/// the reference, and the caller keeps using the modified `s`.
fn autocorrelation(s: &mut [Word; 160], l_acf: &mut [Longword; 9]) {
    // Search for the maximum.
    let smax = s.iter().map(|&x| abs(x)).max().unwrap_or(0);

    // Computation of the scaling factor.
    let scalauto: Word = if smax == 0 {
        0
    } else {
        4 - norm((smax as Longword) << 16)
    };

    // Scaling of the array s[0..159].
    if scalauto > 0 {
        let factor: Word = 16384 >> (scalauto - 1);
        for x in s.iter_mut() {
            *x = mult_r(*x, factor);
        }
    }

    // Compute L_ACF[k] = sum_i s[i] * s[i - k], k = 0..8.
    *l_acf = [0; 9];
    for i in 0..160 {
        let sl = s[i] as Longword;
        for (k, acc) in l_acf.iter_mut().enumerate().take(i.min(8) + 1) {
            *acc += sl * s[i - k] as Longword;
        }
    }
    for acc in l_acf.iter_mut() {
        *acc <<= 1;
    }

    // Rescaling of the array s[0..159].
    if scalauto > 0 {
        debug_assert!(scalauto <= 4);
        for x in s.iter_mut() {
            *x = ((*x as i32) << scalauto) as Word;
        }
    }
}

/// 4.2.5 Reflection coefficients via the Schur recursion (16-bit
/// arithmetic).
fn reflection_coefficients(l_acf: &[Longword; 9], r: &mut [Word; 8]) {
    if l_acf[0] == 0 {
        *r = [0; 8];
        return;
    }

    let temp = norm(l_acf[0]);
    debug_assert!((0..32).contains(&temp));

    let mut acf: [Word; 9] = [0; 9];
    for (a, &l) in acf.iter_mut().zip(l_acf.iter()) {
        *a = ((l << temp) >> 16) as Word;
    }

    // Initialize arrays P[..] and K[..] for the recursion.
    let mut k: [Word; 9] = [0; 9];
    k[1..=7].copy_from_slice(&acf[1..=7]);
    let mut p: [Word; 9] = acf;

    // Compute reflection coefficients.
    for n in 1..=8usize {
        let temp = abs(p[1]);
        if p[0] < temp {
            for ri in r[n - 1..].iter_mut() {
                *ri = 0;
            }
            return;
        }

        let mut rn = div(temp, p[0]);
        debug_assert!(rn >= 0);
        if p[1] > 0 {
            rn = -rn;
        }
        debug_assert!(rn != MIN_WORD);
        r[n - 1] = rn;
        if n == 8 {
            return;
        }

        // Schur recursion.
        let temp = mult_r(p[1], rn);
        p[0] = add(p[0], temp);
        for m in 1..=(8 - n) {
            let temp = mult_r(k[m], rn);
            p[m] = add(p[m + 1], temp);
            let temp = mult_r(p[m + 1], rn);
            k[m] = add(k[m], temp);
        }
    }
}

/// 4.2.6 Transformation of the reflection coefficients to log-area ratios.
fn transformation_to_log_area_ratios(r: &mut [Word; 8]) {
    for ri in r.iter_mut() {
        let mut temp = abs(*ri);
        if temp < 22118 {
            temp >>= 1;
        } else if temp < 31130 {
            temp -= 11059;
        } else {
            temp -= 26112;
            temp <<= 2;
        }
        *ri = if *ri < 0 { -temp } else { temp };
        debug_assert!(*ri != MIN_WORD);
    }
}

/// Per-coefficient constants for 4.2.7: `(A, B, MAC, MIC)`.
const LAR_QUANT: [(Word, Word, Word, Word); 8] = [
    (20480, 0, 31, -32),
    (20480, 0, 31, -32),
    (20480, 2048, 15, -16),
    (20480, -2560, 15, -16),
    (13964, 94, 7, -8),
    (15360, -1792, 7, -8),
    (8534, -341, 3, -4),
    (9036, -1144, 3, -4),
];

/// 4.2.7 Quantization and coding of the log-area ratios.
fn quantization_and_coding(lar: &mut [Word; 8]) {
    for (l, &(a, b, mac, mic)) in lar.iter_mut().zip(LAR_QUANT.iter()) {
        let mut temp = mult(a, *l);
        temp = add(temp, b);
        temp = add(temp, 256);
        temp >>= 9;
        *l = if temp > mac {
            mac - mic
        } else if temp < mic {
            0
        } else {
            temp - mic
        };
    }
}

/// LPC analysis of one frame. `s` is modified in place (see
/// [`autocorrelation`]); `larc` receives the coded LARs.
pub(crate) fn lpc_analysis(s: &mut [Word; 160], larc: &mut [Word; 8]) {
    let mut l_acf = [0; 9];
    autocorrelation(s, &mut l_acf);
    reflection_coefficients(&l_acf, larc);
    transformation_to_log_area_ratios(larc);
    quantization_and_coding(larc);
}
