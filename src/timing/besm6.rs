//! BESM-6 instruction timing model (100 ns clock).

use crate::arch::opcode::Opcode;

/// Table-based instruction timings matching the C# `Besm6Timing`.
pub struct Besm6Timing;

impl Besm6Timing {
    pub const CYCLE_NS: u64 = 100;
    pub const DEFAULT_COST_NS: u64 = 2 * Self::CYCLE_NS;
    pub const EXTRACODE_COST_NS: u64 = 7 * Self::CYCLE_NS;

    pub fn cost_ns(opcode: Opcode) -> u64 {
        let code = opcode.0 as u32;
        if (0x28..=0x3F).contains(&code) || code == 0x80 || code == 0x88 {
            return Self::EXTRACODE_COST_NS;
        }

        let cycles: u64 = match opcode {
            Opcode::ATX | Opcode::STX | Opcode::XTS | Opcode::XTA => 2,
            Opcode::A_PLUS_X
            | Opcode::A_MINUS_X
            | Opcode::X_MINUS_A
            | Opcode::AMX => 2,
            Opcode::AVX => 1,
            Opcode::A_DIV_X => 12,
            Opcode::A_MUL_X => 7,
            Opcode::E_PLUS_X | Opcode::E_MINUS_X | Opcode::E_PLUS_N | Opcode::E_MINUS_N => 4,
            Opcode::AAX | Opcode::AEX | Opcode::AOX => 1,
            Opcode::ARX | Opcode::ACX | Opcode::ANX => 4,
            Opcode::APX | Opcode::AUX | Opcode::ASX | Opcode::ASN => 2,
            Opcode::ATI | Opcode::STI | Opcode::ITA | Opcode::ITS | Opcode::MTJ
            | Opcode::J_PLUS_M => 1,
            Opcode::MOD => 2,
            Opcode::XTR | Opcode::RTE | Opcode::YTA | Opcode::NTR => 1,
            Opcode::EXT | Opcode::OP33 => 3,
            Opcode::OP46 | Opcode::OP47 => 2,
            Opcode::UTC | Opcode::WTC | Opcode::VTM | Opcode::UTM => 1,
            Opcode::UZA
            | Opcode::U1A
            | Opcode::UJ
            | Opcode::VJM
            | Opcode::IJ
            | Opcode::VZM
            | Opcode::V1M
            | Opcode::VLM => 2,
            Opcode::STOP => 7,
            Opcode::OP36 => 7,
            _ => 2,
        };
        cycles * Self::CYCLE_NS
    }
}
