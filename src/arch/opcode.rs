//! BESM-6 opcodes and opcode families.

/// BESM-6 operation code.
///
/// Unlike a Rust enum this is a newtype over `u16` so that every bit pattern
/// produced by `InstructionCodec::decode_half` (including unused/extracode
/// opcodes) can be represented exactly like a C# enum cast.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Opcode(pub u16);

impl Opcode {
    // 000-037 (short format)
    pub const ATX: Opcode = Opcode(0x00);
    pub const STX: Opcode = Opcode(0x01);
    pub const MOD: Opcode = Opcode(0x02);
    pub const XTS: Opcode = Opcode(0x03);
    pub const A_PLUS_X: Opcode = Opcode(0x04);
    pub const A_MINUS_X: Opcode = Opcode(0x05);
    pub const X_MINUS_A: Opcode = Opcode(0x06);
    pub const AMX: Opcode = Opcode(0x07);
    pub const XTA: Opcode = Opcode(0x08);
    pub const AAX: Opcode = Opcode(0x09);
    pub const AEX: Opcode = Opcode(0x0A);
    pub const ARX: Opcode = Opcode(0x0B);
    pub const AVX: Opcode = Opcode(0x0C);
    pub const AOX: Opcode = Opcode(0x0D);
    pub const A_DIV_X: Opcode = Opcode(0x0E);
    pub const A_MUL_X: Opcode = Opcode(0x0F);
    pub const APX: Opcode = Opcode(0x10);
    pub const AUX: Opcode = Opcode(0x11);
    pub const ACX: Opcode = Opcode(0x12);
    pub const ANX: Opcode = Opcode(0x13);
    pub const E_PLUS_X: Opcode = Opcode(0x14);
    pub const E_MINUS_X: Opcode = Opcode(0x15);
    pub const ASX: Opcode = Opcode(0x16);
    pub const XTR: Opcode = Opcode(0x17);
    pub const RTE: Opcode = Opcode(0x18);
    pub const YTA: Opcode = Opcode(0x19);
    pub const EXT: Opcode = Opcode(0x1A);
    pub const OP33: Opcode = Opcode(0x1B);
    pub const E_PLUS_N: Opcode = Opcode(0x1C);
    pub const E_MINUS_N: Opcode = Opcode(0x1D);
    pub const ASN: Opcode = Opcode(0x1E);
    pub const NTR: Opcode = Opcode(0x1F);

    // 040-047 (index register operations)
    pub const ATI: Opcode = Opcode(0x20);
    pub const STI: Opcode = Opcode(0x21);
    pub const ITA: Opcode = Opcode(0x22);
    pub const ITS: Opcode = Opcode(0x23);
    pub const MTJ: Opcode = Opcode(0x24);
    pub const J_PLUS_M: Opcode = Opcode(0x25);
    pub const OP46: Opcode = Opcode(0x26);
    pub const OP47: Opcode = Opcode(0x27);

    // Long format (0220-0370)
    pub const UTC: Opcode = Opcode(0x90);
    pub const WTC: Opcode = Opcode(0x98);

    pub const VTM: Opcode = Opcode(0xA0);
    pub const UTM: Opcode = Opcode(0xA8);

    pub const UZA: Opcode = Opcode(0xB0);
    pub const U1A: Opcode = Opcode(0xB8);

    pub const UJ: Opcode = Opcode(0xC0);
    pub const VJM: Opcode = Opcode(0xC8);

    pub const IJ: Opcode = Opcode(0xD0);
    pub const STOP: Opcode = Opcode(0xD8);

    pub const VZM: Opcode = Opcode(0xE0);
    pub const V1M: Opcode = Opcode(0xE8);

    pub const OP36: Opcode = Opcode(0xF0);
    pub const VLM: Opcode = Opcode(0xF8);

    #[inline]
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    #[inline]
    pub const fn value(self) -> u16 {
        self.0
    }
}

impl From<u16> for Opcode {
    fn from(value: u16) -> Self {
        Self(value)
    }
}

impl From<Opcode> for u16 {
    fn from(value: Opcode) -> Self {
        value.0
    }
}

/// Instruction families used for dispatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpcodeFamily {
    Memory,
    Index,
    Extracode,
    Control,
    Unknown,
}

/// Determine the instruction family of an opcode.
pub fn opcode_family(opcode: Opcode) -> OpcodeFamily {
    let value = opcode.0;
    if value <= Opcode::NTR.0 {
        OpcodeFamily::Memory
    } else if value <= Opcode::OP47.0 {
        OpcodeFamily::Index
    } else if value <= 0x3F || value == 0x80 || value == 0x88 {
        OpcodeFamily::Extracode
    } else if value >= Opcode::UTC.0 {
        OpcodeFamily::Control
    } else {
        OpcodeFamily::Unknown
    }
}

impl OpcodeFamily {
    pub fn of(opcode: Opcode) -> Self {
        opcode_family(opcode)
    }
}
