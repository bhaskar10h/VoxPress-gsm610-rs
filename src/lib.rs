//! # gsm610
//!
//! A safe, `no_std`, allocation-free Rust port of
//! [libgsm](https://www.quut.com/gsm/), the reference C implementation of the
//! ETSI GSM 06.10 full-rate speech codec (RPE-LTP, 13 kbit/s).
//!
//! The port follows libgsm 1.0.19 function by function and is verified to
//! produce **bit-identical** output to the C library (built with its default
//! `-DSASR -DWAV49` configuration) for encoding, decoding and both bitstream
//! packings. See the `tests/` directory for the differential test suite.
//!
//! ```
//! use gsm610::{Decoder, Encoder, FRAME_SAMPLES};
//!
//! let mut enc = Encoder::new();
//! let mut dec = Decoder::new();
//!
//! // 20 ms of a 440 Hz tone at 8 kHz.
//! let pcm: [i16; FRAME_SAMPLES] = core::array::from_fn(|i| {
//!     let t = i as f32 / 8000.0;
//!     (8000.0 * (2.0 * core::f32::consts::PI * 440.0 * t).sin()) as i16
//! });
//!
//! let frame: [u8; 33] = enc.encode(&pcm);
//! let mut out = [0i16; FRAME_SAMPLES];
//! dec.decode(&frame, &mut out).unwrap();
//! ```
//!
//! ## Signal format
//!
//! Input and output are 8 kHz mono samples in `i16`. The codec works on
//! 13-bit linear PCM, so the encoder ignores the lowest 3 bits of each input
//! sample and the decoder always returns them as zero.

#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[cfg(feature = "std")]
extern crate std;

#[allow(missing_docs)]
mod arith;
mod codec;
mod long_term;
mod lpc;
mod params;
mod preprocess;
mod rpe;
mod short_term;
mod tables;

pub use codec::{Decoder, Encoder};
pub use params::{FrameParams, GSM_MAGIC};

/// Samples per frame (20 ms at 8 kHz).
pub const FRAME_SAMPLES: usize = 160;
/// Bytes per standard libgsm frame.
pub const FRAME_BYTES: usize = 33;
/// Samples per WAV49 block (two frames).
pub const WAV49_SAMPLES: usize = 2 * FRAME_SAMPLES;
/// Bytes per WAV49 block (two frames).
pub const WAV49_BYTES: usize = 65;

/// Error returned when decoding a standard libgsm frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// The frame does not start with the `0xD` magic nibble.
    BadMagic,
}

impl core::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            DecodeError::BadMagic => f.write_str("not a GSM 06.10 frame (bad magic nibble)"),
        }
    }
}

#[cfg(feature = "std")]
impl std::error::Error for DecodeError {}

/// Fixed-point primitives, exported for the arithmetic test vectors.
#[doc(hidden)]
pub mod __arith {
    pub use crate::arith::*;
}
