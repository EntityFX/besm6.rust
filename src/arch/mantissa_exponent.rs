//! Floating-point mantissa/exponent pair used by the ALU.

use crate::arch::constants::Constants;
use crate::arch::word48::Word48;

/// Floating-point pair: 7-bit biased exponent and 41-bit signed mantissa
/// sign-extended to `i64`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MantissaExponent {
    pub exponent: u32,
    pub mantissa: i64,
}

impl MantissaExponent {
    pub fn from_word(word: Word48) -> Self {
        let val = word.value();
        let exponent = ((val >> Constants::EXPONENT_START_BIT) & 0x7F) as u32;
        let mantissa = (val & Constants::BITS_41) as i64;
        // Sign extend 41-bit signed value (bit 40 is the sign).
        let mantissa = (mantissa << 23) >> 23;
        Self {
            exponent,
            mantissa,
        }
    }

    pub const fn new(exponent: u32, mantissa: i64) -> Self {
        Self {
            exponent,
            mantissa,
        }
    }

    pub fn negate(&mut self) {
        self.mantissa = self.mantissa.wrapping_neg();
    }

    /// Sign of the mantissa: bit 42 (1-based) is set for negative values.
    pub fn is_negative(&self) -> bool {
        (self.mantissa & Constants::BIT_42 as i64) != 0
    }

    /// A word is denormal when bits 41 and 40 disagree.
    pub fn is_denormal(&self) -> bool {
        (((self.mantissa >> 40) ^ (self.mantissa >> Constants::EXPONENT_START_BIT)) & 1) != 0
    }

    /// Arithmetic right shift with sign fill; exponent is incremented.
    pub fn normalize_to_the_right(&mut self) {
        self.mantissa >>= 1;
        self.exponent = self.exponent.wrapping_add(1);
    }

    /// Multiply the 41-bit mantissa by `x`, returning the low 40-bit
    /// extension stored in the Y register.
    pub fn multiply(&mut self, mut x: i64) -> i64 {
        let mut negative = 0i32;
        if self.mantissa < 0 {
            self.mantissa = self.mantissa.wrapping_neg();
            negative ^= 1;
        }
        if x < 0 {
            x = x.wrapping_neg();
            negative ^= 1;
        }

        let a = x >> 20;
        let b = x & 0xFFFFF;

        let mut mr = self.mantissa.wrapping_mul(b);
        self.mantissa = self.mantissa.wrapping_mul(a);
        mr = mr.wrapping_add((self.mantissa & 0xFFFFF) << 20);
        self.mantissa >>= 20;
        self.mantissa = self.mantissa.wrapping_add(mr >> 40);
        mr &= Constants::BITS_40 as i64;

        if negative != 0 {
            self.mantissa = !self.mantissa;
            mr ^= Constants::BITS_40 as i64;
            mr = mr.wrapping_add(1);
            self.mantissa = self.mantissa.wrapping_add(mr >> 40);
            mr &= Constants::BITS_40 as i64;
        }
        mr
    }

    /// Highest set bit index of `value` as an unsigned 64-bit pattern
    /// (`-1` for zero), matching `BitOperations.LeadingZeroCount`.
    pub fn highest_bit(value: i64) -> i32 {
        if value == 0 {
            -1
        } else {
            63 - (value as u64).leading_zeros() as i32
        }
    }
}
