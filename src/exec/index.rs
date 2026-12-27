//! Index-register instructions (opcodes 040-047).

use crate::arch::constants::Constants;
use crate::arch::opcode::Opcode;
use crate::arch::traits::IMemory;
use crate::cpu::{ProcessorState, SupervisorControl};
use crate::error::CoreError;
use crate::exec::frame::{ExecutionFrame, InstructionOutcome};
use crate::exec::memory;

pub(crate) fn execute(
    state: &mut ProcessorState,
    memory: &mut dyn IMemory,
    supervisor: Option<&mut SupervisorControl>,
    frame: &mut ExecutionFrame,
) -> Result<InstructionOutcome, CoreError> {
    let reg = frame.instruction.register as usize;
    let opcode = frame.instruction.opcode;
    match opcode {
        Opcode::ATI => {
            frame.registers_in_state = true;
            let ea = Constants::normalize_address(frame.address.wrapping_add(state.m()[reg]));
            frame.set_effective_address(state, ea);
            let index = (frame.effective_address & Constants::INDEX_MASK) as usize;
            state.m[index] = Constants::normalize_address(frame.a as u32);
            state.m[0] = 0;
        }
        Opcode::STI => {
            return memory::execute_sti(state, memory, supervisor, frame);
        }
        Opcode::ITA => {
            let ea = Constants::normalize_address(frame.address.wrapping_add(state.m()[reg]));
            frame.set_effective_address(state, ea);
            let index = (frame.effective_address & Constants::INDEX_MASK) as usize;
            frame.a = Constants::normalize_address(state.m()[index]) as u64;
            state.set_logical();
        }
        Opcode::ITS => {
            return memory::execute_its(state, memory, supervisor, frame);
        }
        Opcode::MTJ => {
            frame.registers_in_state = true;
            let addr = frame.address;
            frame.set_effective_address(state, addr);
            let index = (frame.effective_address & Constants::INDEX_MASK) as usize;
            state.m[index] = state.m()[reg];
            state.m[0] = 0;
        }
        Opcode::J_PLUS_M => {
            frame.registers_in_state = true;
            let addr = frame.address;
            frame.set_effective_address(state, addr);
            let index = (frame.effective_address & Constants::INDEX_MASK) as usize;
            state.m[index] = Constants::normalize_address(
                state.m()[index].wrapping_add(state.m()[reg]),
            );
            state.m[0] = 0;
        }
        Opcode::OP46 => {
            return Err(CoreError::processor("Illegal instruction 046"));
        }
        Opcode::OP47 => {
            return Err(CoreError::processor("Illegal instruction 047"));
        }
        _ => {
            return Err(CoreError::invalid_operation(format!(
                "Opcode {} is not an index instruction.",
                opcode.0
            )));
        }
    }
    Ok(InstructionOutcome::Continue)
}
