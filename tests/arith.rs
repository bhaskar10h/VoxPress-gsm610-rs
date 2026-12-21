//! Fixed-point primitives: libgsm's own `add-test` vectors, plus a random
//! differential run against the C functions in `add.c`.

mod common;

use common::Rng;
use gsm610::__arith as rs;
use gsm_ref::arith as c;

const VECTORS: &str = include_str!("../gsm-ref/libgsm/add-test/add_test.dta");

fn value(s: &str) -> i64 {
    match s {
        "-" => i16::MIN as i64,
        "+" => i16::MAX as i64,
        "--" => i32::MIN as i64,
        "++" => i32::MAX as i64,
        _ => {
            let (neg, body) = s.strip_prefix('-').map_or((false, s), |b| (true, b));
            let v = if let Some(h) = body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) {
                i64::from_str_radix(h, 16).unwrap()
            } else {
                body.parse::<i64>().unwrap()
            };
            if neg {
                -v
            } else {
                v
            }
        }
    }
}

/// Runs every non-macro (`M_*`) line of `add_test.dta`. Word operands are
/// truncated to 16 bits and longword results compared on their low 32
/// bits, as libgsm's own `add_test.c` does.
#[test]
fn libgsm_add_test_vectors() {
    let mut checked = 0;
    for line in VECTORS.lines() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with([';', '\'', '"']) {
            continue;
        }
        let (lhs, expect) = match line.split_once('=') {
            Some((l, e)) => (l, value(e.trim())),
            None => continue,
        };
        let mut it = lhs
            .split(|ch: char| ch.is_whitespace() || ch == ',' || ch == '(' || ch == ')')
            .filter(|t| !t.is_empty());
        let op = it.next().unwrap();
        let l1 = it.next().map(value).unwrap_or(0);
        let l2 = it.next().map(value).unwrap_or(0);
        let (w1, w2) = (l1 as i16, l2 as i16);
        let word = |got: i16| assert_eq!(got, expect as i16, "{line}");
        let long = |got: i64| assert_eq!(got as i32, expect as i32, "{line}");
        match op {
            "add" => word(rs::add(w1, w2)),
            "sub" => word(rs::sub(w1, w2)),
            "mult" => word(rs::mult_sat(w1, w2)),
            "mult_r" => word(rs::mult_r_sat(w1, w2)),
            "abs" => word(rs::abs(w1)),
            "div" => word(rs::div(w1, w2)),
            "norm" => word(rs::norm(l1)),
            "<<" => word(rs::asl(w1, w2 as i32)),
            ">>" => word(rs::asr(w1, w2 as i32)),
            "L_mult" => long(rs::l_mult(w1, w2)),
            "L_add" => long(rs::l_add(l1, l2)),
            "L_sub" => long(rs::l_sub(l1, l2)),
            "L_<<" => long(rs::l_asl(l1, l2 as i32)),
            "L_>>" => long(rs::l_asr(l1, l2 as i32)),
            _ if op.starts_with("M_") => continue,
            other => panic!("unknown op {other}"),
        }
        checked += 1;
    }
    assert!(checked > 200, "only {checked} vectors parsed");
}

#[test]
fn primitives_match_c_on_random_inputs() {
    let mut rng = Rng::new(9);
    let edge = [
        i16::MIN,
        i16::MIN + 1,
        -16384,
        -1,
        0,
        1,
        16384,
        i16::MAX - 1,
        i16::MAX,
    ];
    let w = |rng: &mut Rng| {
        if rng.below(4) == 0 {
            edge[rng.below(9) as usize]
        } else {
            rng.i16()
        }
    };
    for _ in 0..1_000_000 {
        let (a, b) = (w(&mut rng), w(&mut rng));
        assert_eq!(rs::add(a, b), c::add(a, b), "add {a} {b}");
        assert_eq!(rs::sub(a, b), c::sub(a, b), "sub {a} {b}");
        assert_eq!(rs::mult_sat(a, b), c::mult(a, b), "mult {a} {b}");
        assert_eq!(rs::mult_r_sat(a, b), c::mult_r(a, b), "mult_r {a} {b}");
        assert_eq!(rs::abs(a), c::abs(a), "abs {a}");
        if !(a == i16::MIN && b == i16::MIN) {
            assert_eq!(rs::l_mult(a, b), c::l_mult(a, b) as i64, "L_mult {a} {b}");
        }
        let n = rng.below(40) as i32 - 20;
        assert_eq!(rs::asl(a, n), c::asl(a, n), "asl {a} {n}");
        assert_eq!(rs::asr(a, n), c::asr(a, n), "asr {a} {n}");
        let (num, den) = (
            a.unsigned_abs().min(b.unsigned_abs()),
            a.unsigned_abs().max(b.unsigned_abs()),
        );
        if den <= i16::MAX as u16 {
            assert_eq!(
                rs::div(num as i16, den as i16),
                c::div(num as i16, den as i16),
                "div {num} {den}"
            );
        }
        let la = (rng.next_u64() as i32) as i64;
        let lb = (rng.next_u64() as i32) as i64;
        assert_eq!(
            rs::l_add(la, lb),
            c::l_add(la as _, lb as _) as i64,
            "L_add {la} {lb}"
        );
        assert_eq!(
            rs::l_sub(la, lb),
            c::l_sub(la as _, lb as _) as i64,
            "L_sub {la} {lb}"
        );
        if la != 0 {
            assert_eq!(rs::norm(la), c::norm(la as _), "norm {la}");
        }
        let n = rng.below(80) as i32 - 40;
        let small = la >> 16;
        assert_eq!(
            rs::l_asl(small, n),
            c::l_asl(small as _, n) as i64,
            "L_asl {small} {n}"
        );
        assert_eq!(
            rs::l_asr(la, n),
            c::l_asr(la as _, n) as i64,
            "L_asr {la} {n}"
        );
    }
}
