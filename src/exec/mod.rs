//! Instruction fetch/decode/dispatch/finalize.

pub(crate) mod control;
pub(crate) mod extracode;
pub(crate) mod frame;
pub(crate) mod index;
pub(crate) mod memory;
pub(crate) mod supervisor;

use crate::arch::constants::Constants;
use crate::arch::instruction::InstructionCodec;
use crate::arch::opcode::opcode_family;
use crate::arch::traits::IMemory;
use crate::arch::word48::Word48;
use crate::arch::OpcodeFamily;
use crate::cpu::{ProcessorState, SupervisorControl};
use crate::error::CoreError;
use crate::exec::frame::{ExecutionFrame, InstructionOutcome};

/// Execute one instruction. Returns `true` if STOP was executed.
pub fn execute_step(
    state: &mut ProcessorState,
    memory: &mut dyn IMemory,
    supervisor: Option<&mut SupervisorControl>,
) -> Result<bool, CoreError> {
    match supervisor {
        Some(control) => supervisor::execute_supervisor(state, memory, control),
        None => execute_core(state, memory, None),
    }
}

pub(crate) fn execute_core(
    state: &mut ProcessorState,
    memory: &mut dyn IMemory,
    mut supervisor: Option<&mut SupervisorControl>,
) -> Result<bool, CoreError> {
    state.k = Constants::normalize_address(state.k);
    let raw_word = memory.fetch(state.k)?;
    let raw_instruction = InstructionCodec::select_half(raw_word, state.is_right_half);
    let instruction = InstructionCodec::decode_half(raw_instruction);
    state.raw_instruction = raw_instruction;
    let mut frame = ExecutionFrame::new(
        instruction,
        instruction.address as u32,
        state.effective_address,
        state.a.value(),
        state.y.value(),
    );

    advance_instruction_half(state);
    frame.address = modified_instruction_address(state, frame.address);

    let dispatch_result = if let Some(control) = supervisor.as_deref_mut() {
        supervisor::dispatch_supervisor(control, state, memory, &mut frame)
    } else {
        dispatch(state, memory, None, &mut frame)
    };

    let outcome = match dispatch_result {
        Ok(outcome) => outcome,
        Err(err) => {
            if let CoreError::Processor(pe) = &err {
                if pe.message.is_empty() {
                    finalize_instruction(state, &frame, false);
                    return Err(err);
                }
            }
            return Err(err);
        }
    };

    finalize_instruction(state, &frame, true);
    Ok(outcome == InstructionOutcome::Stop)
}

pub(crate) fn dispatch(
    state: &mut ProcessorState,
    memory: &mut dyn IMemory,
    supervisor: Option<&mut SupervisorControl>,
    frame: &mut ExecutionFrame,
) -> Result<InstructionOutcome, CoreError> {
    let opcode = frame.instruction.opcode;
    match opcode_family(opcode) {
        OpcodeFamily::Memory => memory::execute(state, memory, supervisor, frame),
        OpcodeFamily::Index => index::execute(state, memory, supervisor, frame),
        OpcodeFamily::Control => control::execute(state, memory, frame),
        OpcodeFamily::Extracode => extracode::execute(state, frame),
        OpcodeFamily::Unknown => Err(CoreError::processor(format!(
            "Unknown instruction {}",
            opcode.0
        ))),
    }
}

fn advance_instruction_half(state: &mut ProcessorState) {
    if state.is_right_half {
        state.k = Constants::normalize_address(state.k.wrapping_add(1));
        state.is_right_half = false;
    } else {
        state.is_right_half = true;
    }
}

fn modified_instruction_address(state: &ProcessorState, address: u32) -> u32 {
    if state.c_active {
        Constants::normalize_address(address.wrapping_add(state.c))
    } else {
        address
    }
}

fn finalize_instruction(state: &mut ProcessorState, frame: &ExecutionFrame, update: bool) {
    if !update {
        return;
    }
    if frame.update_modification_register {
        if frame.next_c != 0 {
            state.c = frame.next_c;
            state.c_active = true;
        } else {
            state.c_active = false;
        }
    }
    if !frame.registers_in_state {
        state.a = Word48::new(frame.a);
        state.y = Word48::new(frame.y);
    }
}
