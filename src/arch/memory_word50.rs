//! 50-bit memory word: 48 data bits plus left/right control parity bits.

use crate::arch::word48::Word48;
use crate::error::CoreError;

/// 48 data bits and two control bits (bit 49 left, bit 48 right).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MemoryWord50 {
    raw_value: u64,
}

impl MemoryWord50 {
    pub const MASK50: u64 = (1u64 << 50) - 1;
    const HALF_MASK: u64 = (1u64 << 24) - 1;

    /// Construct from a raw 50-bit value, rejecting values above 50 bits.
    pub fn new(raw_value: u64) -> Result<Self, CoreError> {
        if raw_value > Self::MASK50 {
            return Err(CoreError::invalid_argument(format!(
                "Raw memory word {raw_value:#x} exceeds 50 bits."
            )));
        }
        Ok(Self { raw_value })
    }

    pub(crate) const fn from_known(raw_value: u64) -> Self {
        Self {
            raw_value: raw_value & Self::MASK50,
        }
    }

    #[inline]
    pub const fn raw_value(self) -> u64 {
        self.raw_value
    }

    #[inline]
    pub const fn data(self) -> Word48 {
        Word48::new(self.raw_value)
    }

    #[inline]
    pub const fn left_control_bit(self) -> bool {
        (self.raw_value & (1u64 << 49)) != 0
    }

    #[inline]
    pub const fn right_control_bit(self) -> bool {
        (self.raw_value & (1u64 << 48)) != 0
    }

    /// Form a memory word with PKL/PKP parity control bits.
    ///
    /// `invert_left`/`invert_right` correspond to the store-control flags.
    pub fn form(data: Word48, invert_left: bool, invert_right: bool) -> Self {
        let value = data.value();
        let mut left = ((value >> 24).count_ones() & 1) as u64;
        let mut right = (1 ^ ((value & Self::HALF_MASK).count_ones() & 1)) as u64;
        if invert_left {
            left ^= 1;
        }
        if invert_right {
            right ^= 1;
        }
        Self::from_known(value | (left << 49) | (right << 48))
    }

    /// Check instruction parity for the requested half of the word.
    pub fn has_valid_instruction_control(&self, right_half: bool) -> bool {
        if right_half {
            let ones = (self.raw_value & Self::HALF_MASK).count_ones()
                + self.right_control_bit() as u32;
            (ones as u64 & 1) == 1
        } else {
            let ones = (self.data().value() >> 24).count_ones() + self.left_control_bit() as u32;
            (ones as u64 & 1) == 0
        }
    }

    /// Check operand parity (odd number of one bits in the whole 50-bit word).
    pub fn has_valid_operand_control(&self) -> bool {
        (self.raw_value.count_ones() & 1) == 1
    }
}
