//! Test-only safe wrapper around the vendored libgsm C reference.
//!
//! This crate is the oracle for `gsm610`'s differential tests and
//! benchmarks. It is the only place in the repository that uses `unsafe`.

use std::os::raw::{c_int, c_long, c_short, c_uchar};
use std::ptr::NonNull;

#[repr(C)]
struct GsmState {
    _private: [u8; 0],
}

const GSM_OPT_WAV49: c_int = 4;

extern "C" {
    fn gsm_create() -> *mut GsmState;
    fn gsm_destroy(g: *mut GsmState);
    fn gsm_option(g: *mut GsmState, opt: c_int, val: *mut c_int) -> c_int;
    fn gsm_encode(g: *mut GsmState, source: *const c_short, c: *mut c_uchar);
    fn gsm_decode(g: *mut GsmState, c: *const c_uchar, target: *mut c_short) -> c_int;
    fn gsm_explode(g: *mut GsmState, c: *const c_uchar, target: *mut c_short) -> c_int;
    fn gsm_implode(g: *mut GsmState, source: *const c_short, c: *mut c_uchar);

    fn gsm_add(a: c_short, b: c_short) -> c_short;
    fn gsm_sub(a: c_short, b: c_short) -> c_short;
    fn gsm_mult(a: c_short, b: c_short) -> c_short;
    fn gsm_mult_r(a: c_short, b: c_short) -> c_short;
    fn gsm_abs(a: c_short) -> c_short;
    fn gsm_L_mult(a: c_short, b: c_short) -> c_long;
    fn gsm_L_add(a: c_long, b: c_long) -> c_long;
    fn gsm_L_sub(a: c_long, b: c_long) -> c_long;
    fn gsm_norm(a: c_long) -> c_short;
    fn gsm_asl(a: c_short, n: c_int) -> c_short;
    fn gsm_asr(a: c_short, n: c_int) -> c_short;
    fn gsm_L_asl(a: c_long, n: c_int) -> c_long;
    fn gsm_L_asr(a: c_long, n: c_int) -> c_long;
    fn gsm_div(num: c_short, denum: c_short) -> c_short;
}

/// One libgsm handle (`struct gsm_state`), freed on drop.
pub struct Gsm(NonNull<GsmState>);

// SAFETY: the handle owns its state exclusively; libgsm has no globals.
unsafe impl Send for Gsm {}

impl Gsm {
    /// `gsm_create()`.
    pub fn new() -> Self {
        // SAFETY: gsm_create returns a fresh heap allocation or NULL.
        let p = unsafe { gsm_create() };
        Gsm(NonNull::new(p).expect("gsm_create returned NULL"))
    }

    /// `gsm_create()` followed by `gsm_option(GSM_OPT_WAV49, 1)`.
    pub fn new_wav49() -> Self {
        let g = Self::new();
        let mut one: c_int = 1;
        // SAFETY: valid handle, valid pointer to an int.
        unsafe { gsm_option(g.0.as_ptr(), GSM_OPT_WAV49, &mut one) };
        g
    }

    /// `gsm_encode`: 160 samples to a 33-byte frame.
    pub fn encode(&mut self, pcm: &[i16; 160]) -> [u8; 33] {
        let mut out = [0u8; 33];
        // SAFETY: buffers have the sizes libgsm reads/writes (160 / 33).
        unsafe { gsm_encode(self.0.as_ptr(), pcm.as_ptr(), out.as_mut_ptr()) };
        out
    }

    /// `gsm_decode`: 33-byte frame to 160 samples. Returns libgsm's status
    /// (0 = ok, -1 = bad magic).
    pub fn decode(&mut self, frame: &[u8; 33], out: &mut [i16; 160]) -> i32 {
        // SAFETY: buffers have the sizes libgsm reads/writes (33 / 160).
        unsafe { gsm_decode(self.0.as_ptr(), frame.as_ptr(), out.as_mut_ptr()) }
    }

    /// WAV49 encode of two frames, called the way libgsm's `toast` does:
    /// the second call writes from byte 32, overlapping the half byte.
    /// Requires a handle from [`Gsm::new_wav49`].
    pub fn encode_wav49(&mut self, pcm: &[i16; 320]) -> [u8; 65] {
        let mut out = [0u8; 66];
        // SAFETY: each call writes at most 33 bytes: [0..33) and [32..65).
        unsafe {
            gsm_encode(self.0.as_ptr(), pcm.as_ptr(), out.as_mut_ptr());
            gsm_encode(
                self.0.as_ptr(),
                pcm.as_ptr().add(160),
                out.as_mut_ptr().add(32),
            );
        }
        out[..65].try_into().unwrap()
    }

    /// WAV49 decode of a 65-byte block, called the way `toast` does: the
    /// first call reads 33 bytes, the second starts at byte 33.
    pub fn decode_wav49(&mut self, block: &[u8; 65], out: &mut [i16; 320]) {
        let mut buf = [0u8; 66];
        buf[..65].copy_from_slice(block);
        // SAFETY: reads stay within [0..33) and [33..65); outputs are 160 each.
        unsafe {
            gsm_decode(self.0.as_ptr(), buf.as_ptr(), out.as_mut_ptr());
            gsm_decode(
                self.0.as_ptr(),
                buf.as_ptr().add(33),
                out.as_mut_ptr().add(160),
            );
        }
    }

    /// `gsm_explode`: frame to its 76 parameters.
    pub fn explode(&mut self, frame: &[u8; 33]) -> Option<[i16; 76]> {
        let mut out = [0i16; 76];
        // SAFETY: libgsm writes exactly 76 shorts.
        let r = unsafe { gsm_explode(self.0.as_ptr(), frame.as_ptr(), out.as_mut_ptr()) };
        (r == 0).then_some(out)
    }

    /// `gsm_implode`: 76 parameters to a frame.
    pub fn implode(&mut self, params: &[i16; 76]) -> [u8; 33] {
        let mut out = [0u8; 33];
        // SAFETY: libgsm reads 76 shorts and writes 33 bytes.
        unsafe { gsm_implode(self.0.as_ptr(), params.as_ptr(), out.as_mut_ptr()) };
        out
    }
}

impl Default for Gsm {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Gsm {
    fn drop(&mut self) {
        // SAFETY: pointer came from gsm_create and is dropped once.
        unsafe { gsm_destroy(self.0.as_ptr()) }
    }
}

/// libgsm's arithmetic primitives from `add.c`.
pub mod arith {
    use super::*;

    macro_rules! wrap {
        ($name:ident => $c:ident ( $($a:ident : $t:ty),* ) -> $r:ty) => {
            #[allow(missing_docs)]
            pub fn $name($($a: $t),*) -> $r {
                // SAFETY: pure functions on plain integers.
                unsafe { $c($($a),*) }
            }
        };
    }

    wrap!(add => gsm_add(a: i16, b: i16) -> i16);
    wrap!(sub => gsm_sub(a: i16, b: i16) -> i16);
    wrap!(mult => gsm_mult(a: i16, b: i16) -> i16);
    wrap!(mult_r => gsm_mult_r(a: i16, b: i16) -> i16);
    wrap!(abs => gsm_abs(a: i16) -> i16);
    wrap!(l_mult => gsm_L_mult(a: i16, b: i16) -> c_long);
    wrap!(l_add => gsm_L_add(a: c_long, b: c_long) -> c_long);
    wrap!(l_sub => gsm_L_sub(a: c_long, b: c_long) -> c_long);
    wrap!(norm => gsm_norm(a: c_long) -> i16);
    wrap!(asl => gsm_asl(a: i16, n: i32) -> i16);
    wrap!(asr => gsm_asr(a: i16, n: i32) -> i16);
    wrap!(l_asl => gsm_L_asl(a: c_long, n: i32) -> c_long);
    wrap!(l_asr => gsm_L_asr(a: c_long, n: i32) -> c_long);
    wrap!(div => gsm_div(num: i16, denum: i16) -> i16);
}
