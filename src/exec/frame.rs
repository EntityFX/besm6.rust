//! Per-instruction execution frame.

use crate::arch::instruction::DecodedInstruction;
use crate::cpu::ProcessorState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InstructionOutcome {
    Continue,
    Stop,
}

/// Scratch registers of a single instruction (the C# `ExecutionFrame`).
pub(crate) struct ExecutionFrame {
    pub instruction: DecodedInstruction,
    pub address: u32,
    pub effective_address: u32,
    pub a: u64,
    pub y: u64,
    pub next_c: u32,
    pub registers_in_state: bool,
    pub update_modification_register: bool,
}

impl ExecutionFrame {
    pub fn new(
        instruction: DecodedInstruction,
        address: u32,
        effective_address: u32,
        a: u64,
        y: u64,
    ) -> Self {
        Self {
            instruction,
            address,
            effective_address,
            a,
            y,
            next_c: 0,
            registers_in_state: false,
            update_modification_register: true,
        }
    }

    #[inline]
    pub fn set_effective_address(&mut self, state: &mut ProcessorState, value: u32) {
        self.effective_address = value;
        state.effective_address = value;
    }
}
