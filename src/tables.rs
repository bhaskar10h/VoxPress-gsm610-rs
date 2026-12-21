//! Tables from GSM 06.10 section 4.4 (libgsm `table.c`).
//!
//! The LAR quantizer tables (4.1, 4.2) and the weighting filter (4.4) are
//! inlined at their point of use, as in the C reference.

use crate::arith::Word;

/// Table 4.3a: decision levels of the LTP gain quantizer.
pub const DLB: [Word; 4] = [6554, 16384, 26214, 32767];

/// Table 4.3b: quantization levels of the LTP gain quantizer.
pub const QLB: [Word; 4] = [3277, 11469, 21299, 32767];

/// Table 4.5: normalized inverse mantissa used to compute xM/xmax.
pub const NRFAC: [Word; 8] = [29128, 26215, 23832, 21846, 20165, 18725, 17476, 16384];

/// Table 4.6: normalized direct mantissa used to compute xM/xmax.
pub const FAC: [Word; 8] = [18431, 20479, 22527, 24575, 26623, 28671, 30719, 32767];
