//! 4.2.13 .. 4.2.17 and 4.3.1: regular pulse excitation. Weighting filter,
//! grid selection, APCM quantization and the inverse path shared with the
//! decoder. Port of libgsm `rpe.c`.

use crate::arith::{abs, add, asl, asr, mult, mult_r, sub, Longword, Word, MAX_WORD, MIN_WORD};
use crate::tables::{FAC, NRFAC};

/// Weighting filter taps H[0..10] (table 4.4); H[2] and H[8] are zero.
const H: [Longword; 11] = [-134, -374, 0, 2054, 5741, 8192, 5741, 2054, 0, -374, -134];

/// 4.2.13 Weighting filter. `e` is the 50-sample buffer `e[-5..44]`, whose
/// first and last five entries are always zero.
fn weighting_filter(e: &[Word; 50], x: &mut [Word; 40]) {
    for (k, xk) in x.iter_mut().enumerate() {
        let mut l_result: Longword = 8192 >> 1;
        for (i, &h) in H.iter().enumerate() {
            l_result += e[k + i] as Longword * h;
        }
        l_result >>= 13;
        *xk = if l_result < MIN_WORD as Longword {
            MIN_WORD
        } else if l_result > MAX_WORD as Longword {
            MAX_WORD
        } else {
            l_result as Word
        };
    }
}

/// 4.2.14 RPE grid selection: picks the grid `Mc` with the most energy and
/// down-samples `x` by 3 into `xm`.
fn rpe_grid_selection(x: &[Word; 40], xm: &mut [Word; 13]) -> Word {
    let energy = |m: usize| -> Longword {
        let s: Longword = (0..13)
            .map(|i| {
                let t = (x[m + 3 * i] >> 2) as Longword;
                t * t
            })
            .sum();
        s << 1
    };

    let mut mc: Word = 0;
    let mut em = energy(0);
    for m in 1..4 {
        let l = energy(m);
        if l > em {
            mc = m as Word;
            em = l;
        }
    }

    for (i, v) in xm.iter_mut().enumerate() {
        *v = x[mc as usize + 3 * i];
    }
    mc
}

/// 4.2.15 Splits the coded block maximum `xmaxc` into `(exp, mant)`.
fn xmaxc_to_exp_mant(xmaxc: Word) -> (Word, Word) {
    let mut exp: Word = 0;
    if xmaxc > 15 {
        exp = (xmaxc >> 3) - 1;
    }
    let mut mant: Word = xmaxc - (exp << 3);

    if mant == 0 {
        exp = -4;
        mant = 7;
    } else {
        while mant <= 7 {
            mant = (mant << 1) | 1;
            exp -= 1;
        }
        mant -= 8;
    }
    debug_assert!((-4..=6).contains(&exp));
    debug_assert!((0..=7).contains(&mant));
    (exp, mant)
}

/// 4.2.15 APCM quantization of the selected RPE sequence.
/// Returns `(xmaxc, exp, mant)` and fills `xmc`.
fn apcm_quantization(xm: &[Word; 13], xmc: &mut [Word]) -> (Word, Word, Word) {
    // Find the maximum absolute value xmax of xM[0..12].
    let xmax = xm.iter().map(|&x| abs(x)).max().unwrap_or(0);

    // Quantizing and coding of xmax to get xmaxc.
    let mut exp: Word = 0;
    let mut temp: Word = xmax >> 9;
    let mut itest = false;
    for _ in 0..=5 {
        itest |= temp <= 0;
        temp >>= 1;
        if !itest {
            exp += 1;
        }
    }
    let temp = exp + 5;
    let xmaxc = add(xmax >> temp, exp << 3);

    // Quantizing and coding of the xM[0..12] RPE sequence.
    let (exp, mant) = xmaxc_to_exp_mant(xmaxc);

    let temp1 = 6 - exp; // normalization by the exponent
    let temp2 = NRFAC[mant as usize]; // inverse mantissa
    debug_assert!((0..16).contains(&temp1));
    for (out, &x) in xmc.iter_mut().zip(xm.iter()) {
        let mut temp = ((x as i32) << temp1) as Word;
        temp = mult(temp, temp2);
        temp >>= 12;
        *out = temp + 4; // makes all xMc[i] positive
    }
    (xmaxc, exp, mant)
}

/// 4.2.16 APCM inverse quantization: rebuilds xMp[0..12] from xMc.
fn apcm_inverse_quantization(xmc: &[Word], mant: Word, exp: Word, xmp: &mut [Word; 13]) {
    let temp1 = FAC[mant as usize];
    let temp2 = sub(6, exp);
    let temp3 = asl(1, sub(temp2, 1) as i32);

    for (out, &c) in xmp.iter_mut().zip(xmc.iter()) {
        debug_assert!((0..=7).contains(&c));
        let mut temp: Word = (c << 1) - 7; // restore sign
        temp <<= 12; // 16 bit signed
        temp = mult_r(temp1, temp);
        temp = add(temp, temp3);
        *out = asr(temp, temp2 as i32);
    }
}

/// 4.2.17 RPE grid positioning: up-samples xMp by 3 onto grid `mc`.
fn rpe_grid_positioning(mc: Word, xmp: &[Word; 13], ep: &mut [Word]) {
    debug_assert!((0..=3).contains(&mc));
    ep[..40].fill(0);
    for (i, &v) in xmp.iter().enumerate() {
        ep[mc as usize + 3 * i] = v;
    }
}

/// RPE encoding of one sub-segment. On return `e[5..45]` holds the
/// reconstructed long-term residual ep[0..39]. Returns `(xmaxc, Mc)` and
/// fills `xmc[0..13]`.
pub(crate) fn rpe_encoding(e: &mut [Word; 50], xmc: &mut [Word]) -> (Word, Word) {
    let mut x = [0; 40];
    let mut xm = [0; 13];
    let mut xmp = [0; 13];

    weighting_filter(e, &mut x);
    let mc = rpe_grid_selection(&x, &mut xm);
    let (xmaxc, exp, mant) = apcm_quantization(&xm, xmc);
    apcm_inverse_quantization(xmc, mant, exp, &mut xmp);
    rpe_grid_positioning(mc, &xmp, &mut e[5..45]);
    (xmaxc, mc)
}

/// 4.3.1 RPE decoding of one sub-segment into `erp[0..39]`.
pub(crate) fn rpe_decoding(xmaxcr: Word, mcr: Word, xmcr: &[Word], erp: &mut [Word; 40]) {
    let mut xmp = [0; 13];
    let (exp, mant) = xmaxc_to_exp_mant(xmaxcr);
    apcm_inverse_quantization(xmcr, mant, exp, &mut xmp);
    rpe_grid_positioning(mcr, &xmp, erp);
}
