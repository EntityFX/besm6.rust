//! Normalization and rounding of ALU results (Dubna model).

use crate::arch::constants::Constants;
use crate::arch::flags::RFlags;
use crate::arch::mantissa_exponent::MantissaExponent;
use crate::arch::traits::IRegisters;
use crate::arch::word48::Word48;
use crate::error::CoreError;

const R_NORM_DISABLE: u32 = RFlags::NORM_DISABLE.0 as u32;
const R_ROUND_DISABLE: u32 = RFlags::ROUND_DISABLE.0 as u32;
const R_OVF_DISABLE: u32 = RFlags::OVF_DISABLE.0 as u32;

const BITS40: u64 = Constants::BITS_40;
const BITS41: u64 = Constants::BITS_41;
const BIT41: u64 = Constants::BIT_41;

/// Result of evaluation before publishing into A/Y.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NormalizedArithmeticResult {
    pub unrounded_a: Word48,
    pub y: Word48,
    pub round_on_output: bool,
    pub overflow: bool,
}

impl NormalizedArithmeticResult {
    pub fn a(&self) -> Word48 {
        if self.round_on_output {
            Word48::new(self.unrounded_a.value() | 1)
        } else {
            self.unrounded_a
        }
    }
}

pub(crate) fn publish<R: IRegisters + ?Sized>(
    regs: &mut R,
    result: NormalizedArithmeticResult,
) -> Result<(), CoreError> {
    regs.set_a(result.a());
    regs.set_y(result.y);
    if result.overflow {
        return Err(CoreError::processor("Arithmetic overflow"));
    }
    Ok(())
}

pub(crate) fn publish_zero<R: IRegisters + ?Sized>(regs: &mut R) {
    regs.set_a(Word48::ZERO);
    let y = Word48::new(regs.y().value() & !BITS40);
    regs.set_y(y);
}

pub(crate) fn clear_low_register<R: IRegisters + ?Sized>(regs: &mut R) {
    regs.set_y(Word48::ZERO);
}

pub(crate) fn normalize_and_round<R: IRegisters + ?Sized>(
    regs: &mut R,
    a: MantissaExponent,
    y: u64,
    round_flag: bool,
) -> Result<(), CoreError> {
    let result = evaluate(a, y, round_flag, regs.r(), regs.y());
    publish(regs, result)
}

/// Evaluate normalization and rounding without mutating registers.
pub(crate) fn evaluate(
    mut a: MantissaExponent,
    mut y: u64,
    mut round_flag: bool,
    r: u32,
    previous_y: Word48,
) -> NormalizedArithmeticResult {
    let mut rr: u64 = 0;

    if (r & R_NORM_DISABLE) == 0 {
        let i = ((a.mantissa >> 39) & 3) as i32;
        if i == 0 {
            let mut normalized_bits = (a.mantissa as u64) & BITS40;
            if normalized_bits != 0 {
                let cnt = 39 - MantissaExponent::highest_bit(normalized_bits as i64);
                normalized_bits = normalized_bits.wrapping_shl(cnt as u32);
                rr = y >> (40 - cnt) as u32;
                a.mantissa = (normalized_bits | rr) as i64;
                y = y.wrapping_shl(cnt as u32);
                a.exponent = a.exponent.wrapping_sub(cnt as u32);
            } else {
                let mut normalized_bits2 = y & BITS40;
                if normalized_bits2 != 0 {
                    let cnt = 39 - MantissaExponent::highest_bit(normalized_bits2 as i64);
                    rr = y;
                    normalized_bits2 = normalized_bits2.wrapping_shl(cnt as u32);
                    a.mantissa = normalized_bits2 as i64;
                    y = 0;
                    a.exponent = a.exponent.wrapping_sub(40u32.wrapping_add(cnt as u32));
                } else {
                    return zero_result(previous_y);
                }
            }
        } else if i == 3 {
            let mut normalized_bits = (!(a.mantissa as u64)) & BITS40;
            if normalized_bits != 0 {
                let cnt = 39 - MantissaExponent::highest_bit(normalized_bits as i64);
                normalized_bits =
                    (normalized_bits.wrapping_shl(cnt as u32)) | ((1u64 << cnt) - 1);
                rr = y >> (40 - cnt) as u32;
                a.mantissa = (BIT41 | ((!normalized_bits) & BITS40) | rr) as i64;
                y = y.wrapping_shl(cnt as u32);
                a.exponent = a.exponent.wrapping_sub(cnt as u32);
            } else {
                let mut normalized_bits2 = (!y) & BITS40;
                if normalized_bits2 != 0 {
                    let cnt = 39 - MantissaExponent::highest_bit(normalized_bits2 as i64);
                    rr = y;
                    normalized_bits2 =
                        (normalized_bits2.wrapping_shl(cnt as u32)) | ((1u64 << cnt) - 1);
                    a.mantissa = (BIT41 | ((!normalized_bits2) & BITS40)) as i64;
                    y = 0;
                    a.exponent = a.exponent.wrapping_sub(40u32.wrapping_add(cnt as u32));
                } else {
                    rr = 1;
                    a.mantissa = BIT41 as i64;
                    y = 0;
                    a.exponent = a.exponent.wrapping_sub(80);
                }
            }
        }
        // i == 1 or 2: already normalized; fall through.
        if rr != 0 {
            round_flag = false;
        }
    }

    if (a.exponent & 0x8000) != 0 {
        return zero_result(previous_y);
    }

    let round_on_output = (r & R_ROUND_DISABLE) == 0 && round_flag;
    let unrounded_mantissa = a.mantissa;
    if round_on_output {
        a.mantissa |= 1;
    }

    if a.mantissa == 0 && (r & R_NORM_DISABLE) == 0 {
        return zero_result(previous_y);
    }

    NormalizedArithmeticResult {
        unrounded_a: Word48::new(
            (((a.exponent & 0x7F) as u64) << 41) | ((unrounded_mantissa as u64) & BITS41),
        ),
        y: Word48::new((previous_y.value() & !BITS40) | (y & BITS40)),
        round_on_output,
        overflow: (a.exponent & 0x80) != 0 && (r & R_OVF_DISABLE) == 0,
    }
}

fn zero_result(previous_y: Word48) -> NormalizedArithmeticResult {
    NormalizedArithmeticResult {
        unrounded_a: Word48::ZERO,
        y: Word48::new(previous_y.value() & !BITS40),
        round_on_output: false,
        overflow: false,
    }
}
