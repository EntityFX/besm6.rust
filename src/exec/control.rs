//! Control-transfer instructions (opcodes 0220-0370).

use crate::arch::constants::Constants;
use crate::arch::opcode::Opcode;
use crate::arch::traits::IMemory;
use crate::cpu::ProcessorState;
use crate::error::CoreError;
use crate::exec::frame::{ExecutionFrame, InstructionOutcome};
use crate::exec::memory;

pub(crate) fn execute(
    state: &mut ProcessorState,
    memory: &mut dyn IMemory,
    frame: &mut ExecutionFrame,
) -> Result<InstructionOutcome, CoreError> {
    frame.registers_in_state = true;
    let reg = frame.instruction.register as usize;
    let addr = frame.address;
    match frame.instruction.opcode {
        Opcode::UTC => {
            let ea = Constants::normalize_address(addr.wrapping_add(state.m()[reg]));
            frame.set_effective_address(state, ea);
            frame.next_c = frame.effective_address;
        }
        Opcode::VTM => {
            frame.set_effective_address(state, addr);
            state.m[reg] = addr;
            state.m[0] = 0;
        }
        Opcode::UTM => {
            let ea = Constants::normalize_address(addr.wrapping_add(state.m()[reg]));
            frame.set_effective_address(state, ea);
            state.m[reg] = frame.effective_address;
            state.m[0] = 0;
        }
        Opcode::UJ => {
            let ea = Constants::normalize_address(addr.wrapping_add(state.m()[reg]));
            frame.set_effective_address(state, ea);
            branch(state, frame.effective_address);
        }
        Opcode::VLM => {
            frame.set_effective_address(state, addr);
            if state.m()[reg] != 0 {
                state.m[reg] = Constants::normalize_address(state.m()[reg].wrapping_add(1));
                branch(state, addr);
            }
        }
        Opcode::STOP => {
            frame.update_modification_register = false;
            return Ok(InstructionOutcome::Stop);
        }
        _ => return execute_other(state, memory, frame),
    }
    Ok(InstructionOutcome::Continue)
}

fn execute_other(
    state: &mut ProcessorState,
    memory: &mut dyn IMemory,
    frame: &mut ExecutionFrame,
) -> Result<InstructionOutcome, CoreError> {
    let reg = frame.instruction.register as usize;
    let addr = frame.address;
    match frame.instruction.opcode {
        Opcode::WTC => return memory::execute_wtc(state, memory, frame),
        Opcode::UZA => {
            frame.registers_in_state = false;
            let ea = Constants::normalize_address(addr.wrapping_add(state.m()[reg]));
            frame.set_effective_address(state, ea);
            frame.y = frame.a;
            let take_branch = if state.is_additive() {
                (frame.a & Constants::BIT_41) == 0
            } else if state.is_multiplicative() {
                (frame.a & Constants::BIT_48) != 0
            } else if state.is_logical() {
                frame.a == 0
            } else {
                false
            };
            if take_branch {
                branch(state, frame.effective_address);
            }
        }
        Opcode::U1A => {
            frame.registers_in_state = false;
            let ea = Constants::normalize_address(addr.wrapping_add(state.m()[reg]));
            frame.set_effective_address(state, ea);
            frame.y = frame.a;
            let take_branch = if state.is_additive() {
                (frame.a & Constants::BIT_41) != 0
            } else if state.is_multiplicative() {
                (frame.a & Constants::BIT_48) == 0
            } else if state.is_logical() {
                frame.a != 0
            } else {
                true
            };
            if take_branch {
                branch(state, frame.effective_address);
            }
        }
        Opcode::VJM => {
            frame.set_effective_address(state, addr);
            let return_word = state.k() + if state.is_right_half() { 1 } else { 0 };
            state.m[reg] = Constants::normalize_address(return_word);
            state.m[0] = 0;
            branch(state, addr);
        }
        Opcode::IJ => {
            return Err(CoreError::processor("Illegal instruction 320 ij/iret"));
        }
        Opcode::VZM => {
            frame.set_effective_address(state, addr);
            if state.m()[reg] == 0 {
                branch(state, addr);
            }
        }
        Opcode::V1M => {
            frame.set_effective_address(state, addr);
            if state.m()[reg] != 0 {
                branch(state, addr);
            }
        }
        Opcode::OP36 => {
            frame.set_effective_address(state, addr);
            if state.m()[reg] == 0 {
                branch(state, addr);
            }
        }
        _ => {
            return Err(CoreError::invalid_operation(format!(
                "Opcode {} is not a control instruction.",
                frame.instruction.opcode.0
            )));
        }
    }
    Ok(InstructionOutcome::Continue)
}

fn branch(state: &mut ProcessorState, address: u32) {
    state.k = address;
    state.is_right_half = false;
}
