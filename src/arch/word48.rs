//! 48-bit BESM-6 word with IEEE-754 double conversion.

use std::cmp::Ordering;
use std::fmt;

/// BESM-6 48-bit word.  The value is always stored in `[0, 2^48 - 1]`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Word48 {
    value: u64,
}

impl Word48 {
    pub const MASK48: u64 = (1u64 << 48) - 1;
    pub const ZERO: Word48 = Word48 { value: 0 };

    #[inline]
    pub const fn new(value: u64) -> Self {
        Self {
            value: value & Self::MASK48,
        }
    }

    #[inline]
    pub const fn value(self) -> u64 {
        self.value
    }

    /// Signed 48-bit interpretation.
    #[inline]
    pub const fn to_int48(self) -> i64 {
        if (self.value & (1u64 << 47)) != 0 {
            (self.value | !Self::MASK48) as i64
        } else {
            self.value as i64
        }
    }

    #[inline]
    pub const fn from_int48(value: u64) -> Self {
        Self::new(value)
    }

    /// Convert the BESM-6 word to IEEE-754 double.
    ///
    /// Bits 47..41 are the biased exponent (bias 64), bits 40..0 are the
    /// signed mantissa (sign at bit 40).
    pub fn to_double(self) -> f64 {
        let w = self.value;
        // Sign-extended 41-bit mantissa in the low 64 bits, shifted left 23.
        let shifted = (w << 23) as i64;
        let mantissa = shifted as f64;
        let exponent = (w >> 41) as i32;
        scale_b(mantissa, exponent - 64 - 63)
    }

    /// Convert an IEEE-754 double to the nearest BESM-6 word.
    pub fn from_double(value: f64) -> Self {
        if value.is_nan() || value.is_infinite() {
            return Self::new(0);
        }
        if value == 0.0 {
            return Self::new(0);
        }

        let ilog = ilogb(value);
        let mut exponent = ilog + 1;
        let mut m = scale_b(value, -exponent);
        m = scale_b(m, 40);

        let mut word: u64;
        if m > 0.0 {
            word = m as u64;
            if m - word as f64 >= 0.5 {
                word += 1;
                if word == (1u64 << 40) {
                    word >>= 1;
                    exponent += 1;
                }
            }
            if exponent > 63 {
                return Self::new(0xFEFFFFFFFFFF);
            }
        } else {
            if m == -((1u64 << 39) as f64) {
                if exponent == -64 {
                    return Self::new(0x0BFFFFFFFFFF);
                }
                m += m;
                exponent -= 1;
            }

            m += (1u64 << 40) as f64;
            word = m as u64;
            if m - word as f64 > 0.5 {
                word += 1;
                if word == (1u64 << 40) {
                    word >>= 1;
                    exponent += 1;
                }
            }
            if exponent > 63 {
                return Self::new(0xFF0000000000);
            }
            word |= 1u64 << 40;
        }

        if exponent < -64 {
            return Self::new(0);
        }

        word |= ((exponent + 64) as u64) << 41;
        Self::new(word)
    }

    /// Fixed-width 16-digit octal representation.
    pub fn to_octal(self) -> String {
        let mut val = self.value;
        let mut digits = ['0'; 16];
        for digit in digits.iter_mut().rev() {
            *digit = (b'0' + (val & 7) as u8) as char;
            val >>= 3;
        }
        digits.iter().collect()
    }

    /// Parse an octal string; only the last 16 digits are significant.
    pub fn from_octal(oct: &str) -> Self {
        let chars: Vec<char> = oct.chars().collect();
        let start = chars.len().saturating_sub(16);
        let mut val: u64 = 0;
        for c in &chars[start..] {
            let digit = (*c as u64).wrapping_sub('0' as u64);
            val = ((val << 3) | digit) & Self::MASK48;
        }
        Self::new(val)
    }
}

impl Ord for Word48 {
    fn cmp(&self, other: &Self) -> Ordering {
        self.value.cmp(&other.value)
    }
}

impl PartialOrd for Word48 {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Word48 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "0x{:012X}", self.value)
    }
}

impl fmt::Debug for Word48 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Word48(0x{:012X})", self.value)
    }
}

impl From<u64> for Word48 {
    fn from(value: u64) -> Self {
        Self::new(value)
    }
}

/// Exact `x * 2^n` matching .NET `Math.ScaleB` for finite values.
fn scale_b(x: f64, n: i32) -> f64 {
    if x == 0.0 || !x.is_finite() || n == 0 {
        return x;
    }

    let bits = x.to_bits();
    let sign = bits & (1u64 << 63);
    let exp_bits = ((bits >> 52) & 0x7FF) as i32;
    let frac = bits & ((1u64 << 52) - 1);

    let (mantissa, e): (u64, i32) = if exp_bits == 0 {
        if frac == 0 {
            return x;
        }
        let h = 63 - frac.leading_zeros() as i32; // 0..=51
        let shift = (52 - h) as u32;
        (frac << shift, -1074 - shift as i32)
    } else if exp_bits == 0x7FF {
        return x;
    } else {
        ((1u64 << 52) | frac, exp_bits - 1023)
    };

    // value = mantissa * 2^(e - 52), mantissa in [2^52, 2^53)
    let target_e = e + n;
    if target_e > 1023 {
        return f64::from_bits(sign | (0x7FFu64 << 52));
    }

    if target_e >= -1022 {
        let new_exp = (target_e + 1023) as u64;
        return f64::from_bits(sign | (new_exp << 52) | (mantissa & ((1u64 << 52) - 1)));
    }

    // Subnormal result: frac = mantissa * 2^(target_e + 1074 - 52).
    let k = target_e + 1074;
    if k < -1 {
        return f64::from_bits(sign);
    }
    if k == -1 {
        // frac in [0.5, 1): rounds to 1 iff strictly above the tie (ties to even 0).
        if mantissa > (1u64 << 52) {
            return f64::from_bits(sign | 1);
        }
        return f64::from_bits(sign);
    }

    let shift = (52 - k) as u32; // 1..=52
    let q = mantissa >> shift;
    let rem = mantissa & ((1u64 << shift) - 1);
    let half = 1u64 << (shift - 1);
    let mut frac = q;
    if rem > half || (rem == half && (q & 1) == 1) {
        frac += 1;
    }
    // frac == 2^52 naturally encodes the smallest normal.
    f64::from_bits(sign | frac)
}

/// `Math.ILogB`: exponent of the leading bit of a finite non-zero double.
fn ilogb(x: f64) -> i32 {
    let bits = x.to_bits();
    let exp = ((bits >> 52) & 0x7FF) as i32;
    let frac = bits & ((1u64 << 52) - 1);
    if exp == 0 {
        if frac == 0 {
            return i32::MIN;
        }
        let h = 63 - frac.leading_zeros() as i32;
        -1074 + h
    } else if exp == 0x7FF {
        i32::MAX
    } else {
        exp - 1023
    }
}
