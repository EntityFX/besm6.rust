//! Bit manipulation helpers used by BESM-6 instructions.

use crate::arch::constants::Constants;

/// Processor bit operations (pack/unpack/highest bit/count ones).
pub struct ProcessorBitOperations;

impl ProcessorBitOperations {
    /// Normalize an address to 15 bits.
    pub const fn addr(x: u32) -> u32 {
        Constants::normalize_address(x)
    }

    /// Bit mask for 1-based bit number `n`.
    pub fn on_bit(n: i32) -> u64 {
        1u64.wrapping_shl((n - 1) as u32)
    }

    /// Highest set bit number in BESM-6 convention (`48` for zero).
    pub fn besm6_highest_bit(val: u64) -> i32 {
        if val == 0 {
            48
        } else {
            val.leading_zeros() as i32 - 15
        }
    }

    /// Number of set bits in a 48-bit word.
    pub fn besm6_count_ones(word: u64) -> i32 {
        word.count_ones() as i32
    }

    /// Pack bits selected by `mask` to the top of the word.
    pub fn pack(mut val: u64, mut mask: u64) -> u64 {
        let mut result: u64 = 0;
        while mask != 0 {
            if (mask & 1) != 0 {
                result >>= 1;
                if (val & 1) != 0 {
                    result |= Constants::BIT_48;
                }
            }
            mask >>= 1;
            val >>= 1;
        }
        result & Constants::BITS_48
    }

    /// Unpack bits from the top of the word according to `mask`.
    pub fn unpack(mut val: u64, mut mask: u64) -> u64 {
        let mut result: u64 = 0;
        for _ in 0..48 {
            result <<= 1;
            if (mask & Constants::BIT_48) != 0 {
                if (val & Constants::BIT_48) != 0 {
                    result |= 1;
                }
                val <<= 1;
            }
            mask <<= 1;
        }
        result & Constants::BITS_48
    }
}
