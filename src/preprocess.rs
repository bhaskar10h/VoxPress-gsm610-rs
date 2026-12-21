//! 4.2.0 .. 4.2.3 Preprocessing: downscaling, offset compensation
//! (high-pass filter) and pre-emphasis. Port of libgsm `preprocess.c`.

use crate::arith::{add, l_add, mult_r, Longword, Word};

/// Filter memory carried between frames.
#[derive(Clone, Debug, Default)]
pub(crate) struct PreprocessState {
    z1: Word,
    l_z2: Longword,
    mp: Word,
}

pub(crate) fn preprocess(st: &mut PreprocessState, s: &[Word; 160], so: &mut [Word; 160]) {
    let mut z1 = st.z1;
    let mut l_z2 = st.l_z2;
    let mut mp = st.mp;

    for (&sample, out) in s.iter().zip(so.iter_mut()) {
        // 4.2.1 Downscaling of the input signal.
        let so_k = (((sample >> 3) as i32) << 2) as Word;
        debug_assert!((-0x4000..=0x3FFC).contains(&so_k));

        // 4.2.2 Offset compensation. Non-recursive part:
        let s1 = (so_k as i32 - z1 as i32) as Word;
        z1 = so_k;

        // Recursive part, a 31 x 16 bit multiplication.
        let mut l_s2 = (s1 as Longword) << 15;
        let msp = (l_z2 >> 15) as Word;
        let lsp = (l_z2 - ((msp as Longword) << 15)) as Word;
        l_s2 += mult_r(lsp, 32735) as Longword;
        let l_temp = msp as Longword * 32735;
        l_z2 = l_add(l_temp, l_s2);

        // Compute sof[k] with rounding.
        let l_temp = l_add(l_z2, 16384);

        // 4.2.3 Pre-emphasis.
        let msp = mult_r(mp, -28180);
        mp = (l_temp >> 15) as Word;
        *out = add(mp, msp);
    }

    st.z1 = z1;
    st.l_z2 = l_z2;
    st.mp = mp;
}
