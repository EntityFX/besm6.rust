//! Extracode execution for the non-supervisor (Dubna) profile.

use crate::arch::constants::Constants;
use crate::arch::extracode::ExtracodeRouting;
use crate::arch::opcode::Opcode;
use crate::cpu::ProcessorState;
use crate::error::CoreError;
use crate::exec::frame::{ExecutionFrame, InstructionOutcome};

pub(crate) fn execute(
    state: &mut ProcessorState,
    frame: &mut ExecutionFrame,
) -> Result<InstructionOutcome, CoreError> {
    let reg = frame.instruction.register as usize;
    let effective_address =
        Constants::normalize_address(frame.address.wrapping_add(state.m()[reg]));
    frame.set_effective_address(state, effective_address);
    state.m[Constants::EXCHANGE_REG] = effective_address;

    let was_right_half = !state.is_right_half();
    if state.is_right_half() {
        state.k = Constants::normalize_address(state.k().wrapping_add(1));
        state.is_right_half = false;
    }

    Err(CoreError::processor(format!(
        "Extracode {} not implemented (profile is not Supervisor, rightHalf={})",
        frame.instruction.opcode.0,
        if was_right_half { "True" } else { "False" }
    )))
}

pub(crate) fn can_execute(opcode: Opcode) -> bool {
    ExtracodeRouting::can_execute(opcode)
}
