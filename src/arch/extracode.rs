//! Extracode opcodes and guest vector routing.

use crate::arch::opcode::Opcode;
use crate::error::CoreError;

/// Routing rules for extracode instructions and supervisor vectors.
pub struct ExtracodeRouting;

impl ExtracodeRouting {
    /// Base of the guest extracode vector table (`0x140 + opcode`).
    pub const GUEST_VECTOR_BASE: u32 = 0x140;
    /// Vector for internal interrupts.
    pub const INTERNAL_INTERRUPT_VECTOR: u32 = 0x140;
    /// Vector for external interrupts.
    pub const EXTERNAL_INTERRUPT_VECTOR: u32 = 0x141;
    /// Vector for extracode 0200.
    pub const EXTRACODE_0X80_VECTOR: u32 = 0x170;
    /// Vector for extracode 0210.
    pub const EXTRACODE_0X88_VECTOR: u32 = 0x171;

    /// Whether an opcode is an extracode handled by the supervisor.
    pub fn can_execute(opcode: Opcode) -> bool {
        let value = opcode.0;
        (0x28..=0x3F).contains(&value) || value == 0x80 || value == 0x88
    }

    /// Guest vector for an extracode opcode.
    pub fn vector(opcode: u32) -> Result<u32, CoreError> {
        match opcode {
            0x28..=0x3F => Ok(Self::GUEST_VECTOR_BASE + opcode),
            0x80 => Ok(Self::EXTRACODE_0X80_VECTOR),
            0x88 => Ok(Self::EXTRACODE_0X88_VECTOR),
            _ => Err(CoreError::invalid_argument(format!(
                "Opcode {opcode:#x} is not a routable extracode."
            ))),
        }
    }
}
