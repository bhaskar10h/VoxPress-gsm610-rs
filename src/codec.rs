//! 4.2 RPE-LTP coder and 4.3 decoder (libgsm `code.c`, `decode.c`).

use crate::arith::{add, mult_r, Word};
use crate::long_term::{long_term_predictor, long_term_synthesis};
use crate::lpc::lpc_analysis;
use crate::params::FrameParams;
use crate::preprocess::{preprocess, PreprocessState};
use crate::rpe::{rpe_decoding, rpe_encoding};
use crate::short_term::{analysis_filter, synthesis_filter, AnalysisState, SynthesisState};
use crate::{DecodeError, FRAME_SAMPLES, WAV49_SAMPLES};

/// GSM 06.10 encoder: 160 samples of 13-bit linear PCM (in `i16`, the low 3
/// bits are ignored) at 8 kHz in, one 260-bit frame out.
///
/// Holds about 0.7 KB of filter state and never allocates. Use one encoder
/// per audio stream.
#[derive(Clone, Debug)]
pub struct Encoder {
    pre: PreprocessState,
    st: AnalysisState,
    /// Reconstructed short-term residual: `dp0[0..120]` is the history,
    /// `dp0[120..280]` the current frame.
    dp0: [Word; 280],
    /// Long-term residual `e[-5..44]`, zero padded on both sides.
    e: [Word; 50],
}

impl Default for Encoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Encoder {
    /// Creates an encoder with zeroed state (like `gsm_create`).
    pub fn new() -> Self {
        Self {
            pre: PreprocessState::default(),
            st: AnalysisState::default(),
            dp0: [0; 280],
            e: [0; 50],
        }
    }

    /// Encodes one frame into its coded parameters (`Gsm_Coder`).
    pub fn encode_params(&mut self, pcm: &[i16; FRAME_SAMPLES]) -> FrameParams {
        let mut p = FrameParams::default();
        let mut so = [0 as Word; 160];

        preprocess(&mut self.pre, pcm, &mut so);
        lpc_analysis(&mut so, &mut p.larc);
        analysis_filter(&mut self.st, &p.larc, &mut so);

        for k in 0..4 {
            let base = 120 + 40 * k;
            let d: &[Word; 40] = so[40 * k..40 * k + 40].try_into().expect("40 samples");

            let (nc, bc) = long_term_predictor(d, &mut self.dp0, base, &mut self.e[5..45]);
            let (xmaxc, mc) = rpe_encoding(&mut self.e, &mut p.xmc[13 * k..13 * k + 13]);
            p.nc[k] = nc;
            p.bc[k] = bc;
            p.mc[k] = mc;
            p.xmaxc[k] = xmaxc;

            // 4.2.18 Update of the reconstructed short-term residual.
            for i in 0..40 {
                self.dp0[base + i] = add(self.e[5 + i], self.dp0[base + i]);
            }
        }

        self.dp0.copy_within(160..280, 0);
        p
    }

    /// Encodes one frame into a standard 33-byte libgsm frame
    /// (`gsm_encode`).
    pub fn encode(&mut self, pcm: &[i16; FRAME_SAMPLES]) -> [u8; 33] {
        self.encode_params(pcm).pack()
    }

    /// Encodes two frames (320 samples) into one 65-byte WAV49 block, the
    /// layout used by `WAVE_FORMAT_GSM610` files.
    pub fn encode_wav49(&mut self, pcm: &[i16; WAV49_SAMPLES]) -> [u8; 65] {
        let (a, b) = pcm.split_at(FRAME_SAMPLES);
        let pa = self.encode_params(a.try_into().expect("160 samples"));
        let pb = self.encode_params(b.try_into().expect("160 samples"));
        FrameParams::pack_wav49(&pa, &pb)
    }
}

/// GSM 06.10 decoder: one 260-bit frame in, 160 samples of 13-bit linear
/// PCM (low 3 bits zero) out.
#[derive(Clone, Debug)]
pub struct Decoder {
    st: SynthesisState,
    /// Reconstructed short-term residual: `drp[0..120]` history,
    /// `drp[120..160]` the current sub-segment.
    drp: [Word; 160],
    nrp: Word,
    msr: Word,
}

impl Default for Decoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Decoder {
    /// Creates a decoder with zeroed state (like `gsm_create`).
    pub fn new() -> Self {
        Self {
            st: SynthesisState::default(),
            drp: [0; 160],
            nrp: 40,
            msr: 0,
        }
    }

    /// Decodes coded parameters into PCM (`Gsm_Decoder`).
    ///
    /// Each field is masked to its bit width first, so any `FrameParams`
    /// value is accepted and gives the same result as a pack/unpack round
    /// trip.
    pub fn decode_params(&mut self, params: &FrameParams, out: &mut [i16; FRAME_SAMPLES]) {
        let p = params.masked();
        let mut wt = [0 as Word; 160];
        let mut erp = [0 as Word; 40];

        for j in 0..4 {
            rpe_decoding(p.xmaxc[j], p.mc[j], &p.xmc[13 * j..13 * j + 13], &mut erp);
            long_term_synthesis(&mut self.nrp, p.nc[j], p.bc[j], &erp, &mut self.drp);
            wt[40 * j..40 * j + 40].copy_from_slice(&self.drp[120..160]);
        }

        synthesis_filter(&mut self.st, &p.larc, &wt, out);
        self.postprocess(out);
    }

    /// 4.3.5 Post-processing: de-emphasis, truncation and upscaling.
    fn postprocess(&mut self, s: &mut [Word; 160]) {
        let mut msr = self.msr;
        for x in s.iter_mut() {
            let tmp = mult_r(msr, 28180);
            msr = add(*x, tmp);
            *x = (add(msr, msr) as u16 & 0xFFF8) as Word;
        }
        self.msr = msr;
    }

    /// Decodes a standard 33-byte libgsm frame (`gsm_decode`).
    pub fn decode(
        &mut self,
        frame: &[u8; 33],
        out: &mut [i16; FRAME_SAMPLES],
    ) -> Result<(), DecodeError> {
        let p = FrameParams::unpack(frame).ok_or(DecodeError::BadMagic)?;
        self.decode_params(&p, out);
        Ok(())
    }

    /// Decodes one 65-byte WAV49 block into 320 samples. Every bit pattern
    /// is a valid block, so this cannot fail.
    pub fn decode_wav49(&mut self, block: &[u8; 65], out: &mut [i16; WAV49_SAMPLES]) {
        let (a, b) = FrameParams::unpack_wav49(block);
        let (oa, ob) = out.split_at_mut(FRAME_SAMPLES);
        self.decode_params(&a, oa.try_into().expect("160 samples"));
        self.decode_params(&b, ob.try_into().expect("160 samples"));
    }
}
