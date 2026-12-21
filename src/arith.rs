//! Fixed-point primitives from GSM 06.10 section 4.2 (libgsm `add.c` and the
//! macros in `private.h`).
//!
//! Type mapping, chosen so results match the C reference bit for bit:
//!
//! * `word` (C `short`) is [`Word`] = `i16`.
//! * `longword` (C `long`) is [`Longword`] = `i64`. On LP64 targets (Linux,
//!   macOS, Android arm64/x86_64) C `long` is 64 bits wide, and the reference
//!   build relies on that headroom in a few places. Saturation still happens at
//!   the 32-bit bounds, exactly like the C macros.
//!
//! Where C silently narrows an `int`/`long` result into a `word`, the port
//! uses an explicit `as Word` truncation. Those casts are intentional.

pub type Word = i16;
pub type Longword = i64;

pub const MIN_WORD: Word = i16::MIN;
pub const MAX_WORD: Word = i16::MAX;
pub const MIN_LONGWORD: Longword = i32::MIN as Longword;
pub const MAX_LONGWORD: Longword = i32::MAX as Longword;

#[inline(always)]
fn saturate(x: Longword) -> Word {
    if x < MIN_WORD as Longword {
        MIN_WORD
    } else if x > MAX_WORD as Longword {
        MAX_WORD
    } else {
        x as Word
    }
}

/// `GSM_ADD` / `gsm_add`: saturating 16-bit addition.
#[inline(always)]
pub fn add(a: Word, b: Word) -> Word {
    saturate(a as Longword + b as Longword)
}

/// `GSM_SUB` / `gsm_sub`: saturating 16-bit subtraction.
#[inline(always)]
pub fn sub(a: Word, b: Word) -> Word {
    saturate(a as Longword - b as Longword)
}

/// `GSM_MULT` macro: `(a * b) >> 15`, truncated to 16 bits. No special case
/// for `MIN_WORD * MIN_WORD` (callers never hit it).
#[inline(always)]
pub fn mult(a: Word, b: Word) -> Word {
    ((a as Longword * b as Longword) >> 15) as Word
}

/// `gsm_mult` function: like [`mult`] but `MIN_WORD * MIN_WORD` saturates.
#[inline(always)]
pub fn mult_sat(a: Word, b: Word) -> Word {
    if a == MIN_WORD && b == MIN_WORD {
        MAX_WORD
    } else {
        ((a as Longword * b as Longword) >> 15) as Word
    }
}

/// `GSM_MULT_R` macro: rounded `(a * b + 2^14) >> 15`, truncated to 16 bits.
#[inline(always)]
pub fn mult_r(a: Word, b: Word) -> Word {
    ((a as Longword * b as Longword + 16384) >> 15) as Word
}

/// `gsm_mult_r` function: like [`mult_r`] but `MIN_WORD * MIN_WORD`
/// saturates.
#[inline(always)]
pub fn mult_r_sat(a: Word, b: Word) -> Word {
    if a == MIN_WORD && b == MIN_WORD {
        MAX_WORD
    } else {
        ((a as Longword * b as Longword + 16384) >> 15) as Word
    }
}

/// `GSM_ABS` / `gsm_abs`: absolute value, `|MIN_WORD|` saturates.
#[inline(always)]
pub fn abs(a: Word) -> Word {
    if a < 0 {
        if a == MIN_WORD {
            MAX_WORD
        } else {
            -a
        }
    } else {
        a
    }
}

/// `gsm_L_mult`: `(a * b) << 1`.
#[inline(always)]
pub fn l_mult(a: Word, b: Word) -> Longword {
    (a as Longword * b as Longword) << 1
}

/// `GSM_L_ADD` / `gsm_L_add`: addition saturating at the 32-bit bounds.
#[inline(always)]
pub fn l_add(a: Longword, b: Longword) -> Longword {
    if a < 0 {
        if b >= 0 {
            a + b
        } else {
            let utmp = (-(a + 1)) as u64 + (-(b + 1)) as u64;
            if utmp >= MAX_LONGWORD as u64 {
                MIN_LONGWORD
            } else {
                -(utmp as Longword) - 2
            }
        }
    } else if b <= 0 {
        a + b
    } else {
        let utmp = a as u64 + b as u64;
        if utmp >= MAX_LONGWORD as u64 {
            MAX_LONGWORD
        } else {
            utmp as Longword
        }
    }
}

/// `gsm_L_sub`: subtraction saturating at the 32-bit bounds.
pub fn l_sub(a: Longword, b: Longword) -> Longword {
    if a >= 0 {
        if b >= 0 {
            a - b
        } else {
            let utmp = a as u64 + (-(b + 1)) as u64;
            if utmp >= MAX_LONGWORD as u64 {
                MAX_LONGWORD
            } else {
                utmp as Longword + 1
            }
        }
    } else if b <= 0 {
        a - b
    } else {
        let utmp = (-(a + 1)) as u64 + b as u64;
        if utmp >= MAX_LONGWORD as u64 {
            MIN_LONGWORD
        } else {
            -(utmp as Longword) - 1
        }
    }
}

const BITOFF: [u8; 256] = [
    8, 7, 6, 6, 5, 5, 5, 5, 4, 4, 4, 4, 4, 4, 4, 4, //
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, //
    2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, //
    2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, //
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, //
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, //
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, //
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, //
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, //
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, //
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, //
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, //
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, //
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, //
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, //
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, //
];

/// `gsm_norm`: number of left shifts needed to normalize a 32-bit value
/// into `[2^30, 2^31)` (or `[-2^31, -2^30]` for negatives).
///
/// Callers never pass 0; for 0 this returns 31, as the C code does when
/// built with `NDEBUG`.
#[inline]
pub fn norm(a: Longword) -> Word {
    let mut a = a;
    if a < 0 {
        if a <= -1_073_741_824 {
            return 0;
        }
        a = !a;
    }
    let r: i32 = if a & 0xffff_0000 != 0 {
        if a & 0xff00_0000 != 0 {
            -1 + BITOFF[(0xFF & (a >> 24)) as usize] as i32
        } else {
            7 + BITOFF[(0xFF & (a >> 16)) as usize] as i32
        }
    } else if a & 0xff00 != 0 {
        15 + BITOFF[(0xFF & (a >> 8)) as usize] as i32
    } else {
        23 + BITOFF[(0xFF & a) as usize] as i32
    };
    r as Word
}

/// `gsm_asl`: arithmetic shift left; negative `n` shifts right.
#[inline]
pub fn asl(a: Word, n: i32) -> Word {
    if n >= 16 {
        0
    } else if n <= -16 {
        -((a < 0) as Word)
    } else if n < 0 {
        asr(a, -n)
    } else {
        ((a as i32) << n) as Word
    }
}

/// `gsm_asr`: arithmetic shift right; negative `n` shifts left.
#[inline]
pub fn asr(a: Word, n: i32) -> Word {
    if n >= 16 {
        -((a < 0) as Word)
    } else if n <= -16 {
        0
    } else if n < 0 {
        ((a as i32) << -n) as Word
    } else {
        a >> n
    }
}

/// `gsm_L_asl`: arithmetic shift left on a longword.
pub fn l_asl(a: Longword, n: i32) -> Longword {
    if n >= 32 {
        0
    } else if n <= -32 {
        -((a < 0) as Longword)
    } else if n < 0 {
        l_asr(a, -n)
    } else {
        a << n
    }
}

/// `gsm_L_asr`: arithmetic shift right on a longword.
pub fn l_asr(a: Longword, n: i32) -> Longword {
    if n >= 32 {
        -((a < 0) as Longword)
    } else if n <= -32 {
        0
    } else if n < 0 {
        a << -n
    } else {
        a >> n
    }
}

/// `gsm_div`: 15-bit fractional division `num / denum` with
/// `0 <= num <= denum`. Returns 0 for `num == 0`.
#[inline]
pub fn div(num: Word, denum: Word) -> Word {
    debug_assert!(num >= 0 && denum >= num);
    if num == 0 {
        return 0;
    }
    let mut l_num = num as Longword;
    let l_denum = denum as Longword;
    let mut div: Word = 0;
    for _ in 0..15 {
        div <<= 1;
        l_num <<= 1;
        if l_num >= l_denum {
            l_num -= l_denum;
            div += 1;
        }
    }
    div
}
