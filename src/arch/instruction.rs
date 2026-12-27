//! Instruction formats, decoded instruction, and 24/48-bit codec.

use crate::arch::constants::Constants;
use crate::arch::opcode::Opcode;
use crate::error::CoreError;

/// BESM-6 instruction format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InstructionFormat {
    /// Bit 20 = 0: 12-bit address range (with X extension), 6-bit opcode.
    Short,
    /// Bit 20 = 1: 15-bit address, long opcode.
    Long,
}

/// Decoded 24-bit instruction half-word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DecodedInstruction {
    pub register: u8,
    pub opcode: Opcode,
    pub address: u16,
    pub format: InstructionFormat,
}

impl DecodedInstruction {
    pub const fn new(
        register: u8,
        opcode: Opcode,
        address: u16,
        format: InstructionFormat,
    ) -> Self {
        Self {
            register,
            opcode,
            address,
            format,
        }
    }
}

/// Instruction half-word and word encoder/decoder.
pub struct InstructionCodec;

impl InstructionCodec {
    const HALF_MASK: u32 = 0xFFFFFF;
    const WORD_MASK: u64 = 0xFFFFFFFFFFFF;

    /// Select the left or right 24-bit half of a 48-bit word.
    pub const fn select_half(word: u64, right_half: bool) -> u32 {
        let half = if right_half {
            word as u32
        } else {
            (word >> 24) as u32
        };
        half & Self::HALF_MASK
    }

    /// Decode a 24-bit instruction half-word.
    pub const fn decode_half(half_word: u32) -> DecodedInstruction {
        let half = half_word & Self::HALF_MASK;
        let register = ((half >> 20) & 0xF) as u8;
        let is_long = (half & (1u32 << 19)) != 0;
        let opcode = if is_long {
            Opcode(((half >> 12) & 0xF8) as u16)
        } else {
            Opcode(((half >> 12) & 0x3F) as u16)
        };
        let mut address = (half & if is_long { 0x7FFF } else { 0xFFF }) as u16;
        if !is_long && (half & (1u32 << 18)) != 0 {
            address |= 0x7000;
        }
        DecodedInstruction {
            register,
            opcode,
            address,
            format: if is_long {
                InstructionFormat::Long
            } else {
                InstructionFormat::Short
            },
        }
    }

    /// Encode a decoded instruction into a 24-bit half-word.
    pub fn encode_half(instruction: DecodedInstruction) -> Result<u32, CoreError> {
        if instruction.register as usize >= Constants::INDEX_REG_COUNT {
            return Err(CoreError::invalid_argument(
                "Instruction register must be in range 0-15.",
            ));
        }
        if instruction.address as u32 > Constants::ADDR_MASK {
            return Err(CoreError::invalid_argument(
                "Instruction address must fit in 15 bits.",
            ));
        }

        let register = (instruction.register as u32) << 20;
        let opcode = instruction.opcode.0 as u32;
        let address = instruction.address as u32;

        if instruction.format == InstructionFormat::Long {
            if !(0x80..=0xF8).contains(&opcode) || (opcode & 0x7) != 0 {
                return Err(CoreError::invalid_argument(
                    "Long format opcode must be in 0200-0370 and a multiple of 010.",
                ));
            }
            return Ok((register | (opcode << 12) | address) & Self::HALF_MASK);
        }

        if opcode > 0x3F {
            return Err(CoreError::invalid_argument(
                "Short format opcode must be in range 000-077.",
            ));
        }
        if address > 0xFFF && address < 0x7000 {
            return Err(CoreError::invalid_argument(
                "Short format address must be in range 000000-007777 or 070000-077777.",
            ));
        }

        let extension = if address >= 0x7000 { 1u32 << 18 } else { 0 };
        Ok((register | extension | (opcode << 12) | (address & 0xFFF)) & Self::HALF_MASK)
    }

    /// Decode both instruction halves of a 48-bit word.
    pub const fn decode_word(word: u64) -> (DecodedInstruction, DecodedInstruction) {
        let w = word & Self::WORD_MASK;
        (
            Self::decode_half((w >> 24) as u32),
            Self::decode_half(w as u32),
        )
    }

    /// Encode both instruction halves into a 48-bit word.
    pub fn encode_word(
        left: DecodedInstruction,
        right: DecodedInstruction,
    ) -> Result<u64, CoreError> {
        let left = Self::encode_half(left)? as u64;
        let right = Self::encode_half(right)? as u64;
        Ok(((left << 24) | right) & Self::WORD_MASK)
    }
}
