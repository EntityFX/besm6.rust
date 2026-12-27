//! Additive ALU operations.

use crate::arch::constants::Constants;
use crate::arch::mantissa_exponent::MantissaExponent;
use crate::arch::traits::IRegisters;
use crate::arch::word48::Word48;
use crate::arith::normalize::{clear_low_register, normalize_and_round};
use crate::error::CoreError;

const BITS40: u64 = Constants::BITS_40;
const BITS42: u64 = Constants::BITS_42;

pub(crate) fn add<R: IRegisters + ?Sized>(
    regs: &mut R,
    val: Word48,
    negate_a: bool,
    negate_val: bool,
) -> Result<(), CoreError> {
    let mut a = MantissaExponent::from_word(regs.a());
    let mut word = MantissaExponent::from_word(val);

    if !negate_a {
        if negate_val {
            word.negate();
        }
    } else if !negate_val {
        a.negate();
    } else {
        if a.is_negative() {
            a.negate();
        }
        if !word.is_negative() {
            word.negate();
        }
    }

    let mut diff = a.exponent.wrapping_sub(word.exponent) as i32;
    let mut a1: MantissaExponent;
    let a2: MantissaExponent;
    if diff < 0 {
        diff = -diff;
        a1 = a;
        a2 = word;
    } else {
        a1 = word;
        a2 = a;
    }

    let mut y = Word48::ZERO;
    let neg = a1.is_negative();
    let mut round_flag = false;

    if diff == 0 {
        // nothing
    } else if diff <= 40 {
        y = Word48::new(((a1.mantissa << (40 - diff)) as u64) & BITS40);
        round_flag = y.value() != 0;
        let shifted = a1.mantissa >> diff;
        let fill = if neg {
            (!0i64) << (40 - diff)
        } else {
            0
        };
        a1.mantissa = (((shifted | fill) as u64) & BITS42) as i64;
    } else if diff <= 80 {
        let d2 = diff - 40;
        round_flag = a1.mantissa != 0;
        let fill = if neg { (!0i64) << (40 - d2) } else { 0 };
        y = Word48::new((((a1.mantissa >> d2) | fill) as u64) & BITS40);
        a1.mantissa = if neg { BITS42 as i64 } else { 0 };
    } else {
        round_flag = a1.mantissa != 0;
        if neg {
            y = Word48::new(BITS40);
            a1.mantissa = BITS42 as i64;
        } else {
            y = Word48::ZERO;
            a1.mantissa = 0;
        }
    }

    a.exponent = a2.exponent;
    a.mantissa = a1.mantissa.wrapping_add(a2.mantissa);

    if a.is_denormal() {
        round_flag |= (a.mantissa & 1) != 0;
        y = Word48::new((y.value() >> 1) | (((a.mantissa & 1) as u64) << 39));
        a.normalize_to_the_right();
    }

    normalize_and_round(regs, a, y.value(), round_flag)
}

pub(crate) fn add_exponent<R: IRegisters + ?Sized>(
    regs: &mut R,
    val: i32,
) -> Result<(), CoreError> {
    let mut a = MantissaExponent::from_word(regs.a());
    a.exponent = a.exponent.wrapping_add(val as u32);
    clear_low_register(regs);
    normalize_and_round(regs, a, 0, false)
}

pub(crate) fn change_sign<R: IRegisters + ?Sized>(
    regs: &mut R,
    negate_a: bool,
) -> Result<(), CoreError> {
    let mut a = MantissaExponent::from_word(regs.a());
    if negate_a {
        a.negate();
        if a.is_denormal() {
            a.normalize_to_the_right();
        }
    }
    clear_low_register(regs);
    normalize_and_round(regs, a, 0, false)
}
