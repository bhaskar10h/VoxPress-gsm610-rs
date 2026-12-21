//! 4.2.8 .. 4.2.10 and 4.3.4: decoding of the coded LARs, their
//! interpolation across the frame, and the short-term analysis and
//! synthesis lattice filters. Port of libgsm `short_term.c` (integer path).

use crate::arith::{add, mult_r, sub, Longword, Word, MAX_WORD, MIN_WORD};

/// Per-coefficient constants for 4.2.8: `(2*B, MIC, INVA)`.
const LAR_DECODE: [(Word, Word, Word); 8] = [
    (0, -32, 13107),
    (0, -32, 13107),
    (4096, -16, 13107),
    (-5120, -16, 13107),
    (188, -8, 19223),
    (-3584, -8, 17476),
    (-682, -4, 31454),
    (-2288, -4, 29708),
];

/// Decoded LARs of the current and previous frame. The reference keeps them
/// in `LARpp[2][8]` and flips an index each frame.
#[derive(Clone, Debug, Default)]
pub(crate) struct LarHistory {
    larpp: [[Word; 8]; 2],
    j: usize,
}

impl LarHistory {
    /// 4.2.8 Decodes `larc` into the current slot and returns
    /// `(LARpp(j), LARpp(j-1))`.
    fn decode(&mut self, larc: &[Word; 8]) -> ([Word; 8], [Word; 8]) {
        let cur = self.j;
        self.j ^= 1;
        let prev = self.j;

        for ((out, &c), &(b2, mic, inva)) in self.larpp[cur]
            .iter_mut()
            .zip(larc.iter())
            .zip(LAR_DECODE.iter())
        {
            let mut temp1 = ((add(c, mic) as i32) << 10) as Word;
            temp1 = sub(temp1, b2);
            temp1 = mult_r(inva, temp1);
            *out = add(temp1, temp1);
        }
        (self.larpp[cur], self.larpp[prev])
    }
}

/// 4.2.9.1 Interpolation of LARpp for samples 0..12.
fn coefficients_0_12(j_1: &[Word; 8], j: &[Word; 8]) -> [Word; 8] {
    let mut larp = [0; 8];
    for i in 0..8 {
        larp[i] = add(j_1[i] >> 2, j[i] >> 2);
        larp[i] = add(larp[i], j_1[i] >> 1);
    }
    larp
}

/// 4.2.9.1 Interpolation of LARpp for samples 13..26.
fn coefficients_13_26(j_1: &[Word; 8], j: &[Word; 8]) -> [Word; 8] {
    let mut larp = [0; 8];
    for i in 0..8 {
        larp[i] = add(j_1[i] >> 1, j[i] >> 1);
    }
    larp
}

/// 4.2.9.1 Interpolation of LARpp for samples 27..39.
fn coefficients_27_39(j_1: &[Word; 8], j: &[Word; 8]) -> [Word; 8] {
    let mut larp = [0; 8];
    for i in 0..8 {
        larp[i] = add(j_1[i] >> 2, j[i] >> 2);
        larp[i] = add(larp[i], j[i] >> 1);
    }
    larp
}

/// 4.2.9.2 Converts interpolated LARp to reflection coefficients rp.
fn larp_to_rp(larp: &mut [Word; 8]) {
    #[inline(always)]
    fn map(temp: Word) -> i32 {
        if temp < 11059 {
            (temp as i32) << 1
        } else if temp < 20070 {
            temp as i32 + 11059
        } else {
            add(temp >> 2, 26112) as i32
        }
    }
    for x in larp.iter_mut() {
        if *x < 0 {
            let temp = if *x == MIN_WORD { MAX_WORD } else { -*x };
            *x = (-map(temp)) as Word;
        } else {
            *x = map(*x) as Word;
        }
    }
}

/// 4.2.10 Short-term analysis lattice filter over `s` (in place).
fn analysis_filtering(u: &mut [Word; 8], rp: &[Word; 8], s: &mut [Word]) {
    for sk in s.iter_mut() {
        let mut di = *sk;
        let mut sav = di;
        for i in 0..8 {
            let ui = u[i];
            let rpi = rp[i];
            u[i] = sav;
            let zzz = mult_r(rpi, di);
            sav = add(ui, zzz);
            let zzz = mult_r(rpi, ui);
            di = add(di, zzz);
        }
        *sk = di;
    }
}

/// `gsm_mult_r` as inlined in the synthesis filter: rounded product with
/// `MIN_WORD * MIN_WORD` saturating to `MAX_WORD`.
#[inline(always)]
fn synth_mult_r(a: Word, b: Word) -> Word {
    if a == MIN_WORD && b == MIN_WORD {
        MAX_WORD
    } else {
        (0x0FFFF & ((a as Longword * b as Longword + 16384) >> 15)) as Word
    }
}

/// 4.3.4 Short-term synthesis lattice filter.
fn synthesis_filtering(v: &mut [Word; 9], rrp: &[Word; 8], wt: &[Word], sr: &mut [Word]) {
    for (&w, out) in wt.iter().zip(sr.iter_mut()) {
        let mut sri = w;
        for i in (0..8).rev() {
            let tmp1 = rrp[i];
            let tmp2 = synth_mult_r(tmp1, v[i]);
            sri = sub(sri, tmp2);
            let tmp1 = synth_mult_r(tmp1, sri);
            v[i + 1] = add(v[i], tmp1);
        }
        v[0] = sri;
        *out = sri;
    }
}

/// Encoder side state: LAR history plus the analysis filter memory `u`.
#[derive(Clone, Debug, Default)]
pub(crate) struct AnalysisState {
    lar: LarHistory,
    u: [Word; 8],
}

/// Short-term analysis over a whole frame; `s` becomes the residual d[].
pub(crate) fn analysis_filter(st: &mut AnalysisState, larc: &[Word; 8], s: &mut [Word; 160]) {
    let (j, j_1) = st.lar.decode(larc);

    let mut larp = coefficients_0_12(&j_1, &j);
    larp_to_rp(&mut larp);
    analysis_filtering(&mut st.u, &larp, &mut s[0..13]);

    let mut larp = coefficients_13_26(&j_1, &j);
    larp_to_rp(&mut larp);
    analysis_filtering(&mut st.u, &larp, &mut s[13..27]);

    let mut larp = coefficients_27_39(&j_1, &j);
    larp_to_rp(&mut larp);
    analysis_filtering(&mut st.u, &larp, &mut s[27..40]);

    let mut larp = j;
    larp_to_rp(&mut larp);
    analysis_filtering(&mut st.u, &larp, &mut s[40..160]);
}

/// Decoder side state: LAR history plus the synthesis filter memory `v`.
#[derive(Clone, Debug, Default)]
pub(crate) struct SynthesisState {
    lar: LarHistory,
    v: [Word; 9],
}

/// Short-term synthesis over a whole frame.
pub(crate) fn synthesis_filter(
    st: &mut SynthesisState,
    larcr: &[Word; 8],
    wt: &[Word; 160],
    s: &mut [Word; 160],
) {
    let (j, j_1) = st.lar.decode(larcr);

    let mut larp = coefficients_0_12(&j_1, &j);
    larp_to_rp(&mut larp);
    synthesis_filtering(&mut st.v, &larp, &wt[0..13], &mut s[0..13]);

    let mut larp = coefficients_13_26(&j_1, &j);
    larp_to_rp(&mut larp);
    synthesis_filtering(&mut st.v, &larp, &wt[13..27], &mut s[13..27]);

    let mut larp = coefficients_27_39(&j_1, &j);
    larp_to_rp(&mut larp);
    synthesis_filtering(&mut st.v, &larp, &wt[27..40], &mut s[27..40]);

    let mut larp = j;
    larp_to_rp(&mut larp);
    synthesis_filtering(&mut st.v, &larp, &wt[40..160], &mut s[40..160]);
}
