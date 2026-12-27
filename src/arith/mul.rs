//! Multiplicative ALU operations and the documented 42-step division.

use crate::arch::constants::Constants;
use crate::arch::mantissa_exponent::MantissaExponent;
use crate::arch::traits::IRegisters;
use crate::arch::word48::Word48;
use crate::arith::normalize::{normalize_and_round, publish_zero};
use crate::error::CoreError;

const AU_BITS42: u64 = (1u64 << 42) - 1;
const AU_LO: u64 = ((1u64 << 40) - 1) >> 2;
const AU_LO39: u64 = ((1u64 << 40) - 1) >> 1;

pub(crate) fn multiply<R: IRegisters + ?Sized>(
    regs: &mut R,
    val: Word48,
) -> Result<(), CoreError> {
    if regs.a().value() == 0 || val.value() == 0 {
        publish_zero(regs);
        return Ok(());
    }

    let mut a = MantissaExponent::from_word(regs.a());
    let word = MantissaExponent::from_word(val);

    let y = a.multiply(word.mantissa) as u64;
    a.exponent = a
        .exponent
        .wrapping_add(word.exponent)
        .wrapping_sub(64);

    if a.is_denormal() {
        a.normalize_to_the_right();
    }

    normalize_and_round(regs, a, y, y != 0)
}

pub(crate) fn divide<R: IRegisters + ?Sized>(
    regs: &mut R,
    val: Word48,
) -> Result<(), CoreError> {
    if ((val.value() ^ (val.value() << 1)) & Constants::BIT_41) == 0 {
        return Err(CoreError::processor("Division by zero"));
    }

    let dividend = MantissaExponent::from_word(regs.a());
    let divisor = MantissaExponent::from_word(val);

    let mut quotient = au_divide(
        (dividend.mantissa as u64) & AU_BITS42,
        (divisor.mantissa as u64) & AU_BITS42,
    );
    let mut exponent = dividend
        .exponent
        .wrapping_sub(divisor.exponent)
        .wrapping_add(64u32);
    if (((quotient >> 1) ^ quotient) & Constants::BIT_41) != 0 {
        quotient = (quotient >> 1) | (quotient & Constants::BIT_42);
        exponent = exponent.wrapping_add(1);
    }
    normalize_and_round(
        regs,
        MantissaExponent::new(exponent, quotient as i64),
        0,
        false,
    )
}

/// Bit-level model of the documented 42-iteration non-restoring division
/// (TO-3 part IV, 4.16, table 4.4).
pub(crate) fn au_divide(x: u64, y: u64) -> u64 {
    let yneg = ((y >> 40) & 1) as i32;
    let mut s2 = x & AU_LO39;
    let mut c2: u64 = 0;
    let mut sud = ((((x >> 41) & 1) << 2) | (((x >> 40) & 1) << 1) | ((x >> 39) & 1)) as i32;
    let mut pud: i32 = 0;
    let mut rud = ((((x >> 40) & 1) << 1) | ((x >> 39) & 1)) as i32;
    let mut zu_plus = if ((x >> 40) & 1) == 0 && yneg != 0 {
        1
    } else {
        0
    };
    let y_mask = (!y) & AU_BITS42;
    let lo39_mask = AU_LO39;
    let lo_mask = AU_LO;
    let lo_hi_mask = AU_LO >> 1;
    let mut pos: u64 = 0;
    let mut neg: u64 = 0;

    for _ in 0..42 {
        let act: i32;
        if (sud & 4) == 0 {
            act = if zu_plus != 0 { 0 } else { 1 };
        } else {
            let selection = (sud & 3) + pud;
            act = if selection == 3 {
                2
            } else {
                let high = if selection >= 4 { 1 } else { 0 };
                if high != yneg {
                    1
                } else {
                    0
                }
            };
        }
        zu_plus = if act == 0 { 1 } else { 0 };
        pos = (pos << 1) | if act == 1 { 1 } else { 0 };
        neg = (neg << 1) | if act == 0 { 1 } else { 0 };

        let lo_s: u64;
        let lo_c: u64;
        if act == 2 {
            let mut a = ((s2 >> 38) & 1) as i32;
            let b = ((c2 >> 38) & 1) as i32;
            sud = 6 | (a ^ b);
            pud = (a & b) << 1;
            a = ((s2 >> 37) & 1) as i32;
            let b2 = ((c2 >> 37) & 1) as i32;
            pud |= a & b2;
            lo_s = (s2 & lo_hi_mask) | (((a ^ b2) as u64) << 37);
            lo_c = c2 & lo_hi_mask;
        } else {
            let yv = if act == 0 { y } else { y_mask };
            let sm = s2 ^ c2 ^ (yv & lo39_mask);
            let y_low = yv & lo39_mask;
            let mut cr = ((s2 & c2) | (s2 & y_low) | (c2 & y_low)) << 1;
            if act == 1 {
                cr |= 1;
            }
            let t39 = rud & 1;
            let t40 = rud >> 1;
            let y41 = ((yv >> 40) & 1) as i32;
            let y40 = ((yv >> 39) & 1) as i32;
            sud = ((t40 ^ y41 ^ (t39 & y40)) << 2)
                | ((t39 ^ y40) << 1)
                | (((sm >> 38) & 1) as i32);
            pud = ((((cr >> 39) & 1) as i32) << 1) | (((cr >> 38) & 1) as i32);
            lo_s = sm & lo_mask;
            lo_c = cr & lo_mask;
        }
        rud = ((sud & 3) + pud) & 3;
        s2 = lo_s << 1;
        c2 = lo_c << 1;
    }

    let pe = (pos & 1) as i32;
    let ne = (neg & 1) as i32;
    pos >>= 1;
    neg >>= 1;
    let p1 = (pos & 1) as i32;
    let n1 = (neg & 1) as i32;
    let dpr = i32::from(pe != 0 || (ne == 0 && pe == 0) || (p1 == 0 && ne != 0 && n1 == 0));
    let r1 = i32::from(pe != 0 && (n1 != 0 || p1 != 0));
    (pos.wrapping_add((!neg) & AU_BITS42).wrapping_add(dpr as u64).wrapping_add(r1 as u64))
        & AU_BITS42
}
