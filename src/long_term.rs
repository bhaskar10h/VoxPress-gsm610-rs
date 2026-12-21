//! 4.2.11 .. 4.2.12 and 4.3.2: long-term (pitch) prediction. Lag and gain
//! search, analysis filtering, and the decoder's synthesis filter. Port of
//! libgsm `long_term.c` (integer path, without the optional `LTP_CUT`).
//!
//! The reference passes pointers into the middle of a 280-sample history
//! buffer (`dp0`) and indexes them negatively. Here every function takes the
//! whole buffer plus `base`, the index the C pointer pointed at.

use crate::arith::{abs, add, mult_r, mult_sat, norm, sub, Longword, Word};
use crate::tables::{DLB, QLB};

/// Dot product of the scaled residual with 40 past samples.
#[inline(always)]
fn cross_correlation(wt: &[Word; 40], past: &[Word; 40]) -> i32 {
    let mut acc = 0i32;
    for i in 0..40 {
        acc += wt[i] as i32 * past[i] as i32;
    }
    acc
}

/// 4.2.11 Calculation of the LTP parameters: returns `(Nc, bc)`.
fn calculation_of_ltp_parameters(d: &[Word; 40], dp0: &[Word], base: usize) -> (Word, Word) {
    // Search of the optimum scaling of d[0..39].
    let dmax = d.iter().map(|&x| abs(x)).max().unwrap_or(0);
    let temp: Word = if dmax == 0 {
        0
    } else {
        norm((dmax as Longword) << 16)
    };
    let scal: Word = if temp > 6 { 0 } else { 6 - temp };

    // Initialization of a working array wt.
    let mut wt = [0 as Word; 40];
    for (w, &x) in wt.iter_mut().zip(d.iter()) {
        *w = x >> scal;
    }
    debug_assert!(wt.iter().all(|&w| (-512..=512).contains(&w)));

    // Search for the maximum cross-correlation and coding of the LTP lag.
    let mut l_max: Longword = 0;
    let mut nc: Word = 40;
    //
    // The reference accumulates in a C `long`. An `i32` accumulator gives the
    // same result and lets the compiler vectorize: `scal` limits |wt| to
    // 512, |dp| <= 32768, so |sum| <= 40 * 512 * 32768 = 671_088_640 < 2^31.
    for lambda in 40..=120usize {
        let past = &dp0[base - lambda..base - lambda + 40];
        let l_result = cross_correlation(&wt, past.try_into().expect("40 samples")) as Longword;
        if l_result > l_max {
            nc = lambda as Word;
            l_max = l_result;
        }
    }

    l_max <<= 1;

    // Rescaling of L_max.
    l_max >>= 6 - scal;

    // Power of the reconstructed short-term residual dp[..].
    let start = base - nc as usize;
    let mut l_power: Longword = dp0[start..start + 40]
        .iter()
        .map(|&x| {
            let t = (x >> 3) as Longword;
            t * t
        })
        .sum();
    l_power <<= 1;

    // Normalization of L_max and L_power.
    if l_max <= 0 {
        return (nc, 0);
    }
    if l_max >= l_power {
        return (nc, 3);
    }

    let temp = norm(l_power);
    let r = ((l_max << temp) >> 16) as Word;
    let s = ((l_power << temp) >> 16) as Word;

    // Coding of the LTP gain (table 4.3a).
    let mut bc: Word = 0;
    while bc <= 2 {
        if r <= mult_sat(s, DLB[bc as usize]) {
            break;
        }
        bc += 1;
    }
    (nc, bc)
}

/// 4.2.11 + 4.2.12 for one 40-sample sub-segment.
///
/// Reads `d`, the history `dp0[base-120..base]`, writes the estimate
/// `dpp` into `dp0[base..base+40]` and the long-term residual into `e`.
/// Returns `(Nc, bc)`.
pub(crate) fn long_term_predictor(
    d: &[Word; 40],
    dp0: &mut [Word; 280],
    base: usize,
    e: &mut [Word],
) -> (Word, Word) {
    let (nc, bc) = calculation_of_ltp_parameters(d, dp0, base);

    // 4.2.12 Long-term analysis filtering.
    let bp = QLB[bc as usize];
    let nc_u = nc as usize;
    for k in 0..40 {
        let dpp = mult_r(bp, dp0[base + k - nc_u]);
        dp0[base + k] = dpp;
        e[k] = sub(d[k], dpp);
    }
    (nc, bc)
}

/// 4.3.2 Long-term synthesis filtering.
///
/// `drp` is the decoder history: `drp[0..120]` holds the past
/// reconstructed residual (`[-120..-1]` in the reference) and
/// `drp[120..160]` receives the new sub-segment.
pub(crate) fn long_term_synthesis(
    nrp: &mut Word,
    ncr: Word,
    bcr: Word,
    erp: &[Word; 40],
    drp: &mut [Word; 160],
) {
    // Check the limits of Nr.
    let nr = if !(40..=120).contains(&ncr) {
        *nrp
    } else {
        ncr
    };
    *nrp = nr;

    // Decoding of the LTP gain bcr.
    let brp = QLB[bcr as usize];

    // Computation of the reconstructed short-term residual drp[0..39].
    let nr = nr as usize;
    for k in 0..40 {
        let drpp = mult_r(brp, drp[120 + k - nr]);
        drp[120 + k] = add(erp[k], drpp);
    }

    // Update of the history drp[-120..-1].
    drp.copy_within(40..160, 0);
}
