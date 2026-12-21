//! Frame parameters and bitstream packing.
//!
//! Two packings are supported, both bit-exact with libgsm:
//!
//! * Standard libgsm frames: 33 bytes, a `0xD` magic nibble followed by the
//!   260 parameter bits, most significant bit first (`gsm_encode` /
//!   `gsm_decode` without `GSM_OPT_WAV49`).
//! * Microsoft "WAV49" (`WAVE_FORMAT_GSM610`, format tag 0x0031): two frames
//!   packed into 65 bytes, least significant bit first, no magic.

use crate::arith::Word;

/// Bit widths of the eight coded log-area ratios.
const LARC_BITS: [u32; 8] = [6, 6, 5, 5, 4, 4, 3, 3];
/// The magic nibble that starts every standard libgsm frame.
pub const GSM_MAGIC: u8 = 0xD;

/// The 76 coded parameters of one 20 ms GSM 06.10 frame (260 bits).
///
/// This is the layer between the codec and the bitstream, like libgsm's
/// `gsm_explode` / `gsm_implode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FrameParams {
    /// Coded log-area ratios `LARc[1..8]` (6, 6, 5, 5, 4, 4, 3, 3 bits).
    pub larc: [Word; 8],
    /// LTP lag per sub-segment (7 bits, valid range 40..=120).
    pub nc: [Word; 4],
    /// Coded LTP gain per sub-segment (2 bits).
    pub bc: [Word; 4],
    /// RPE grid position per sub-segment (2 bits).
    pub mc: [Word; 4],
    /// Coded block maximum per sub-segment (6 bits).
    pub xmaxc: [Word; 4],
    /// Normalized RPE pulses, 13 per sub-segment (3 bits each).
    pub xmc: [Word; 52],
}

impl Default for FrameParams {
    fn default() -> Self {
        Self {
            larc: [0; 8],
            nc: [0; 4],
            bc: [0; 4],
            mc: [0; 4],
            xmaxc: [0; 4],
            xmc: [0; 52],
        }
    }
}

impl FrameParams {
    /// Visits every field in bitstream order with its width in bits.
    fn visit(&mut self, mut f: impl FnMut(&mut Word, u32)) {
        for (v, &bits) in self.larc.iter_mut().zip(LARC_BITS.iter()) {
            f(v, bits);
        }
        for sub in 0..4 {
            f(&mut self.nc[sub], 7);
            f(&mut self.bc[sub], 2);
            f(&mut self.mc[sub], 2);
            f(&mut self.xmaxc[sub], 6);
            for x in &mut self.xmc[sub * 13..sub * 13 + 13] {
                f(x, 3);
            }
        }
    }

    /// Returns a copy with every field masked to its bit width, i.e. what a
    /// pack/unpack round trip would produce.
    pub fn masked(&self) -> Self {
        let mut p = *self;
        p.visit(|v, bits| *v = (*v as u16 & ((1u16 << bits) - 1)) as Word);
        p
    }

    /// Packs into a standard 33-byte libgsm frame.
    pub fn pack(&self) -> [u8; 33] {
        let mut out = [0u8; 33];
        let mut w = MsbWriter::new(&mut out);
        w.put(GSM_MAGIC as u32, 4);
        let mut p = *self;
        p.visit(|v, bits| w.put(*v as u16 as u32, bits));
        out
    }

    /// Unpacks a standard 33-byte libgsm frame. Returns `None` if the magic
    /// nibble is not `0xD`.
    pub fn unpack(frame: &[u8; 33]) -> Option<Self> {
        if frame[0] >> 4 != GSM_MAGIC {
            return None;
        }
        let mut r = MsbReader { buf: frame, pos: 4 };
        let mut p = Self::default();
        p.visit(|v, bits| *v = r.get(bits) as Word);
        Some(p)
    }

    /// Packs two frames into one 65-byte WAV49 block.
    pub fn pack_wav49(first: &Self, second: &Self) -> [u8; 65] {
        let mut out = [0u8; 65];
        let mut w = LsbWriter {
            buf: &mut out,
            pos: 0,
        };
        for f in [first, second] {
            let mut p = *f;
            p.visit(|v, bits| w.put(*v as u16 as u32, bits));
        }
        out
    }

    /// Unpacks a 65-byte WAV49 block into its two frames.
    pub fn unpack_wav49(block: &[u8; 65]) -> (Self, Self) {
        let mut r = LsbReader { buf: block, pos: 0 };
        let mut a = Self::default();
        let mut b = Self::default();
        a.visit(|v, bits| *v = r.get(bits) as Word);
        b.visit(|v, bits| *v = r.get(bits) as Word);
        (a, b)
    }
}

struct MsbWriter<'a> {
    buf: &'a mut [u8],
    pos: usize,
}

impl<'a> MsbWriter<'a> {
    fn new(buf: &'a mut [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn put(&mut self, value: u32, bits: u32) {
        for i in (0..bits).rev() {
            if (value >> i) & 1 != 0 {
                self.buf[self.pos / 8] |= 0x80 >> (self.pos % 8);
            }
            self.pos += 1;
        }
    }
}

struct MsbReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl MsbReader<'_> {
    fn get(&mut self, bits: u32) -> u32 {
        let mut v = 0;
        for _ in 0..bits {
            let bit = (self.buf[self.pos / 8] >> (7 - self.pos % 8)) & 1;
            v = (v << 1) | bit as u32;
            self.pos += 1;
        }
        v
    }
}

struct LsbWriter<'a> {
    buf: &'a mut [u8],
    pos: usize,
}

impl LsbWriter<'_> {
    fn put(&mut self, value: u32, bits: u32) {
        for i in 0..bits {
            if (value >> i) & 1 != 0 {
                self.buf[self.pos / 8] |= 1 << (self.pos % 8);
            }
            self.pos += 1;
        }
    }
}

struct LsbReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl LsbReader<'_> {
    fn get(&mut self, bits: u32) -> u32 {
        let mut v = 0;
        for i in 0..bits {
            let bit = (self.buf[self.pos / 8] >> (self.pos % 8)) & 1;
            v |= (bit as u32) << i;
            self.pos += 1;
        }
        v
    }
}
