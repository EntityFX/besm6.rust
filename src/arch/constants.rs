//! BESM-6 architectural constants (1-based bit numbering in names).
//!
//! In the C# sources 1-based bit `n` is `1 << (n - 1)`; the Rust port keeps
//! the same numeric values and names them with underscores for readability.

pub struct Constants;

impl Constants {
    /// 40th bit (1-based) — sign of the mantissa.
    pub const BIT_40: u64 = 1u64 << 39;
    /// 41st bit — mantissa sign / extra bit.
    pub const BIT_41: u64 = 1u64 << 40;
    /// 42nd bit — double-bit / sign extension bit.
    pub const BIT_42: u64 = 1u64 << 41;
    /// 48th bit.
    pub const BIT_48: u64 = 1u64 << 47;

    pub const BITS_40: u64 = (1u64 << 40) - 1;
    pub const BITS_41: u64 = (1u64 << 41) - 1;
    pub const BITS_42: u64 = (1u64 << 42) - 1;
    pub const BITS_48: u64 = (1u64 << 48) - 1;

    /// Maximum address (15 bits).
    pub const ADDR_MASK: u32 = 0x7FFF;
    /// 6-bit register field R.
    pub const R_MASK: u32 = 0x3F;
    /// 4-bit index register number.
    pub const INDEX_MASK: u32 = 0xF;
    /// 7-bit exponent field.
    pub const EXPONENT_MASK: u32 = 0x7F;

    /// Index register count.
    pub const INDEX_REG_COUNT: usize = 16;
    /// Stack pointer register.
    pub const STACK_REG: usize = 15;
    /// Exchange register used for extracodes.
    pub const EXCHANGE_REG: usize = 14;
    /// First bit of the exponent field.
    pub const EXPONENT_START_BIT: u32 = 41;

    /// Exponent bias.
    pub const EXPONENT_BIAS: i32 = 64;
    /// Word count in a mathematical 32K address space.
    pub const WORD_COUNT: u32 = 32768;

    /// Mask an address to the lower 15 bits.
    pub const fn normalize_address(a: u32) -> u32 {
        a & Self::ADDR_MASK
    }
}
