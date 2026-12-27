//! Memory-reference instructions (opcodes 000-037).

use crate::arch::constants::Constants;
use crate::arch::opcode::Opcode;
use crate::arch::traits::IMemory;
use crate::arch::word48::Word48;
use crate::arith::bits::ProcessorBitOperations;
use crate::arith::Alu;
use crate::cpu::{ProcessorState, SupervisorControl};
use crate::error::CoreError;
use crate::exec::frame::{ExecutionFrame, InstructionOutcome};

pub(crate) fn supervisor_memory(
    memory: &mut dyn IMemory,
) -> Result<&mut dyn crate::arch::traits::ISupervisorMemory, CoreError> {
    memory.as_supervisor_memory().ok_or_else(|| {
        CoreError::invalid_argument("Supervisor profile requires supervisor-capable memory.")
    })
}

fn mem_load(memory: &mut dyn IMemory, address: u32) -> Result<u64, CoreError> {
    let a = Constants::normalize_address(address);
    if a == 0 {
        return Ok(0);
    }
    Ok(memory.read(a)?.value())
}

fn mem_store(memory: &mut dyn IMemory, address: u32, value: u64) -> Result<(), CoreError> {
    let a = Constants::normalize_address(address);
    if a == 0 {
        return Ok(());
    }
    memory.write(a, Word48::new(value))
}

fn prepare_stack(state: &mut ProcessorState, addr: u32, reg: usize) {
    if addr == 0 && reg == Constants::STACK_REG {
        state.m[Constants::STACK_REG] =
            Constants::normalize_address(state.m[Constants::STACK_REG].wrapping_sub(1));
    }
}

fn pop_data_stack(state: &mut ProcessorState) -> u32 {
    state.m[Constants::STACK_REG] =
        Constants::normalize_address(state.m[Constants::STACK_REG].wrapping_sub(1));
    state.m[Constants::STACK_REG]
}

fn begin_load(state: &mut ProcessorState, frame: &mut ExecutionFrame) -> u32 {
    let reg = frame.instruction.register as usize;
    prepare_stack(state, frame.address, reg);
    let address = Constants::normalize_address(frame.address.wrapping_add(state.m[reg]));
    frame.set_effective_address(state, address);
    address
}

fn begin_store(state: &mut ProcessorState, frame: &mut ExecutionFrame) -> u32 {
    let reg = frame.instruction.register as usize;
    let address = Constants::normalize_address(frame.address.wrapping_add(state.m[reg]));
    frame.set_effective_address(state, address);
    address
}

fn finish_load(state: &mut ProcessorState, frame: &mut ExecutionFrame, word: u64) {
    frame.a = word;
    state.set_logical();
}

fn finish_store(state: &mut ProcessorState, frame: &ExecutionFrame) {
    if frame.address == 0 && frame.instruction.register as usize == Constants::STACK_REG {
        state.m[Constants::STACK_REG] =
            Constants::normalize_address(state.m[Constants::STACK_REG].wrapping_add(1));
    }
}

fn finish(state: &mut ProcessorState, frame: &mut ExecutionFrame, additive: bool) {
    frame.registers_in_state = true;
    if additive {
        state.set_additive();
    } else {
        state.set_multiplicative();
    }
}

fn finish_cyclic(
    state: &mut ProcessorState,
    frame: &mut ExecutionFrame,
    word: u64,
    count: bool,
) {
    let a = if count {
        ProcessorBitOperations::besm6_count_ones(frame.a) as u64
    } else {
        frame.a
    };
    frame.a = cyclic_add(a, word);
    frame.y = 0;
    if count {
        state.set_logical();
    } else {
        state.set_multiplicative();
    }
}

fn cyclic_add(a: u64, b: u64) -> u64 {
    let result = a.wrapping_add(b);
    if (result & (1u64 << 48)) == 0 {
        result
    } else {
        result.wrapping_add(1) & Constants::BITS_48
    }
}

pub(crate) fn execute(
    state: &mut ProcessorState,
    memory: &mut dyn IMemory,
    _supervisor: Option<&mut SupervisorControl>,
    frame: &mut ExecutionFrame,
) -> Result<InstructionOutcome, CoreError> {
    let reg = frame.instruction.register as usize;
    let addr = frame.address;
    let opcode = frame.instruction.opcode;

    match opcode {
        Opcode::XTA => {
            let address = begin_load(state, frame);
            let word = mem_load(memory, address)?;
            finish_load(state, frame, word);
        }
        Opcode::ATX => {
            let address = begin_store(state, frame);
            mem_store(memory, address, frame.a)?;
            finish_store(state, frame);
        }
        Opcode::MOD => {
            return Err(CoreError::processor("Illegal instruction 002 reg/mod"));
        }
        Opcode::XTS => {
            let stack_value = state.m[Constants::STACK_REG];
            mem_store(memory, stack_value, frame.a)?;
            state.m[Constants::STACK_REG] =
                Constants::normalize_address(state.m[Constants::STACK_REG].wrapping_add(1));
            let address = begin_store(state, frame);
            let word = mem_load(memory, address)?;
            finish_load(state, frame, word);
        }
        Opcode::A_PLUS_X => return execute_add(state, memory, frame, false, false),
        Opcode::A_MINUS_X => return execute_add(state, memory, frame, false, true),
        Opcode::X_MINUS_A => return execute_add(state, memory, frame, true, false),
        Opcode::AMX => return execute_add(state, memory, frame, true, true),
        Opcode::A_MUL_X => return execute_multiply(state, memory, frame),
        Opcode::NTR => {
            let ea = Constants::normalize_address(addr.wrapping_add(state.m[reg]));
            frame.set_effective_address(state, ea);
            state.set_r(frame.effective_address & Constants::R_MASK);
            frame.registers_in_state = true;
        }
        Opcode::STX => {
            let address = begin_store(state, frame);
            mem_store(memory, address, frame.a)?;
            let pop = pop_data_stack(state);
            let word = mem_load(memory, pop)?;
            finish_load(state, frame, word);
        }
        Opcode::AAX => {
            prepare_stack(state, addr, reg);
            let ea = Constants::normalize_address(addr.wrapping_add(state.m[reg]));
            frame.set_effective_address(state, ea);
            let word = mem_load(memory, frame.effective_address)?;
            frame.a &= word;
            frame.y = 0;
            state.set_logical();
        }
        Opcode::AEX => {
            prepare_stack(state, addr, reg);
            let ea = Constants::normalize_address(addr.wrapping_add(state.m[reg]));
            frame.set_effective_address(state, ea);
            let previous_a = frame.a;
            let word = mem_load(memory, frame.effective_address)?;
            frame.a = previous_a ^ word;
            frame.y = previous_a;
            state.set_logical();
        }
        Opcode::ARX => {
            let address = begin_load(state, frame);
            let word = mem_load(memory, address)?;
            finish_cyclic(state, frame, word, false);
        }
        Opcode::AVX => {
            prepare_stack(state, addr, reg);
            let ea = Constants::normalize_address(addr.wrapping_add(state.m[reg]));
            frame.set_effective_address(state, ea);
            let word = mem_load(memory, frame.effective_address)?;
            let negate = ((word >> 40) & 1) != 0;
            Alu::new(state).change_sign(negate)?;
            finish(state, frame, true);
        }
        Opcode::AOX => {
            prepare_stack(state, addr, reg);
            let ea = Constants::normalize_address(addr.wrapping_add(state.m[reg]));
            frame.set_effective_address(state, ea);
            let word = mem_load(memory, frame.effective_address)?;
            frame.a |= word;
            frame.y = 0;
            state.set_logical();
        }
        Opcode::A_DIV_X => {
            prepare_stack(state, addr, reg);
            let ea = Constants::normalize_address(addr.wrapping_add(state.m[reg]));
            frame.set_effective_address(state, ea);
            let word = Word48::new(mem_load(memory, frame.effective_address)?);
            Alu::new(state).divide(word)?;
            finish(state, frame, false);
        }
        Opcode::APX => {
            prepare_stack(state, addr, reg);
            let ea = Constants::normalize_address(addr.wrapping_add(state.m()[reg]));
            frame.set_effective_address(state, ea);
            let word = mem_load(memory, frame.effective_address)?;
            frame.a = ProcessorBitOperations::pack(frame.a, word);
            frame.y = 0;
            state.set_logical();
        }
        Opcode::AUX => {
            prepare_stack(state, addr, reg);
            let ea = Constants::normalize_address(addr.wrapping_add(state.m()[reg]));
            frame.set_effective_address(state, ea);
            let word = mem_load(memory, frame.effective_address)?;
            frame.a = ProcessorBitOperations::unpack(frame.a, word);
            frame.y = 0;
            state.set_logical();
        }
        Opcode::ACX => {
            let address = begin_load(state, frame);
            let word = mem_load(memory, address)?;
            finish_cyclic(state, frame, word, true);
        }
        Opcode::ANX => {
            let address = begin_load(state, frame);
            if frame.a != 0 {
                let bit = ProcessorBitOperations::besm6_highest_bit(frame.a);
                Alu::new(state).shift(48 - bit)?;
                frame.y = state.y().value();
                frame.a = bit as u64;
            } else {
                frame.y = 0;
            }
            let word = mem_load(memory, address)?;
            frame.a = cyclic_add(frame.a, word);
            state.set_logical();
        }
        Opcode::E_PLUS_X => {
            execute_exponent_from_memory(state, memory, frame, 1)?;
        }
        Opcode::E_MINUS_X => {
            execute_exponent_from_memory(state, memory, frame, -1)?;
        }
        Opcode::ASX => {
            let address = begin_load(state, frame);
            let word = mem_load(memory, address)?;
            Alu::new(state).shift((word >> 41) as i32 - 64)?;
            frame.registers_in_state = true;
            state.set_logical();
        }
        Opcode::XTR => {
            let address = begin_load(state, frame);
            let word = mem_load(memory, address)?;
            state.set_r(((word >> 41) & Constants::R_MASK as u64) as u32);
        }
        Opcode::RTE => {
            let ea = Constants::normalize_address(addr.wrapping_add(state.m()[reg]));
            frame.set_effective_address(state, ea);
            frame.a =
                ((state.r() & frame.effective_address & Constants::EXPONENT_MASK) as u64) << 41;
            state.set_logical();
        }
        Opcode::YTA => {
            let ea = Constants::normalize_address(addr.wrapping_add(state.m()[reg]));
            frame.set_effective_address(state, ea);
            if state.is_logical() {
                frame.a = frame.y;
            } else {
                let saved_y = frame.y;
                frame.a = (frame.a & !Constants::BITS_41) | (frame.y & Constants::BITS_40);
                state.a = Word48::new(frame.a);
                let exponent = (frame.effective_address & Constants::EXPONENT_MASK) as i32 - 64;
                Alu::new(state).add_exponent(exponent)?;
                frame.a = state.a.value();
                frame.y = saved_y;
            }
        }
        Opcode::EXT => {
            return Err(CoreError::processor("Illegal instruction 032 ext"));
        }
        Opcode::OP33 => {
            return Err(CoreError::processor("Illegal instruction 033 op33"));
        }
        Opcode::E_PLUS_N => execute_exponent_immediate(state, frame, false)?,
        Opcode::E_MINUS_N => execute_exponent_immediate(state, frame, true)?,
        Opcode::ASN => {
            let ea = Constants::normalize_address(addr.wrapping_add(state.m()[reg]));
            frame.set_effective_address(state, ea);
            Alu::new(state)
                .shift((frame.effective_address & Constants::EXPONENT_MASK) as i32 - 64)?;
            frame.registers_in_state = true;
            state.set_logical();
        }
        _ => {
            return Err(CoreError::invalid_operation(format!(
                "Opcode {} is not a memory instruction.",
                opcode.0
            )));
        }
    }
    Ok(InstructionOutcome::Continue)
}

fn execute_add(
    state: &mut ProcessorState,
    memory: &mut dyn IMemory,
    frame: &mut ExecutionFrame,
    negate_accumulator: bool,
    negate_operand: bool,
) -> Result<InstructionOutcome, CoreError> {
    let reg = frame.instruction.register as usize;
    prepare_stack(state, frame.address, reg);
    let ea = Constants::normalize_address(frame.address.wrapping_add(state.m[reg]));
    frame.set_effective_address(state, ea);
    let word = Word48::new(mem_load(memory, frame.effective_address)?);
    Alu::new(state).add(word, negate_accumulator, negate_operand)?;
    finish(state, frame, true);
    Ok(InstructionOutcome::Continue)
}

fn execute_multiply(
    state: &mut ProcessorState,
    memory: &mut dyn IMemory,
    frame: &mut ExecutionFrame,
) -> Result<InstructionOutcome, CoreError> {
    let reg = frame.instruction.register as usize;
    prepare_stack(state, frame.address, reg);
    let ea = Constants::normalize_address(frame.address.wrapping_add(state.m[reg]));
    frame.set_effective_address(state, ea);
    let word = Word48::new(mem_load(memory, frame.effective_address)?);
    Alu::new(state).multiply(word)?;
    finish(state, frame, false);
    Ok(InstructionOutcome::Continue)
}

fn execute_exponent_from_memory(
    state: &mut ProcessorState,
    memory: &mut dyn IMemory,
    frame: &mut ExecutionFrame,
    direction: i32,
) -> Result<(), CoreError> {
    let reg = frame.instruction.register as usize;
    prepare_stack(state, frame.address, reg);
    let ea = Constants::normalize_address(frame.address.wrapping_add(state.m[reg]));
    frame.set_effective_address(state, ea);
    let word = mem_load(memory, frame.effective_address)?;
    let exponent = (word >> 41) as i32;
    Alu::new(state).add_exponent(if direction > 0 {
        exponent - 64
    } else {
        64 - exponent
    })?;
    finish(state, frame, false);
    Ok(())
}

fn execute_exponent_immediate(
    state: &mut ProcessorState,
    frame: &mut ExecutionFrame,
    subtract: bool,
) -> Result<(), CoreError> {
    let reg = frame.instruction.register as usize;
    let ea = Constants::normalize_address(frame.address.wrapping_add(state.m()[reg]));
    frame.set_effective_address(state, ea);
    let exponent = (frame.effective_address & Constants::EXPONENT_MASK) as i32;
    Alu::new(state).add_exponent(if subtract {
        64 - exponent
    } else {
        exponent - 64
    })?;
    finish(state, frame, false);
    Ok(())
}

/// STI (opcode 021): store index register from memory.
pub(crate) fn execute_sti(
    state: &mut ProcessorState,
    memory: &mut dyn IMemory,
    mut supervisor: Option<&mut SupervisorControl>,
    frame: &mut ExecutionFrame,
) -> Result<InstructionOutcome, CoreError> {
    let supervisor_mode = supervisor
        .as_deref()
        .map_or(false, |control| control.is_supervisor());
    let target = begin_store(state, frame)
        & if supervisor_mode {
            31
        } else {
            Constants::INDEX_MASK
        };
    if supervisor_mode {
        frame.set_effective_address(state, target);
    }
    let address = if target != Constants::STACK_REG as u32 {
        pop_data_stack(state)
    } else {
        Constants::normalize_address(frame.a as u32)
    };
    let word = mem_load(memory, address)?;

    let address_value = Constants::normalize_address(frame.a as u32);
    frame.a = word;
    state.set_logical();
    if supervisor_mode {
        let control = supervisor
            .as_deref_mut()
            .ok_or_else(|| CoreError::invalid_argument("Missing supervisor control."))?;
        let effective = frame.effective_address;
        let sup_memory = supervisor_memory(memory)?;
        control.write_modifier(state, sup_memory, effective as i32, address_value)?;
    } else {
        state.m[(frame.effective_address & Constants::INDEX_MASK) as usize] = address_value;
        state.m[0] = 0;
    }
    Ok(InstructionOutcome::Continue)
}

/// ITS (opcode 023): store index register / load it from stack.
pub(crate) fn execute_its(
    state: &mut ProcessorState,
    memory: &mut dyn IMemory,
    mut supervisor: Option<&mut SupervisorControl>,
    frame: &mut ExecutionFrame,
) -> Result<InstructionOutcome, CoreError> {
    let supervisor_mode = supervisor
        .as_deref()
        .map_or(false, |control| control.is_supervisor());
    let reg = frame.instruction.register as usize;
    let address = if supervisor_mode {
        let effective = frame.address.wrapping_add(state.m()[reg]) & 31;
        frame.set_effective_address(state, effective);
        state.m()[Constants::STACK_REG]
    } else {
        state.m()[Constants::STACK_REG]
    };
    mem_store(memory, address, frame.a)?;
    state.m[Constants::STACK_REG] =
        Constants::normalize_address(state.m()[Constants::STACK_REG].wrapping_add(1));
    if supervisor_mode {
        let control = supervisor
            .as_deref_mut()
            .ok_or_else(|| CoreError::invalid_argument("Missing supervisor control."))?;
        let effective = frame.effective_address;
        frame.a = control.read_modifier(state, effective as i32)? as u64;
    } else {
        let _ = begin_store(state, frame);
        let index = (frame.effective_address & Constants::INDEX_MASK) as usize;
        frame.a = Constants::normalize_address(state.m()[index]) as u64;
        state.m[0] = 0;
    }
    state.set_logical();
    Ok(InstructionOutcome::Continue)
}

/// WTC (opcode 0230): load word into C register.
pub(crate) fn execute_wtc(
    state: &mut ProcessorState,
    memory: &mut dyn IMemory,
    frame: &mut ExecutionFrame,
) -> Result<InstructionOutcome, CoreError> {
    frame.registers_in_state = false;
    let address = begin_load(state, frame);
    let word = mem_load(memory, address)?;
    frame.next_c = Constants::normalize_address(word as u32);
    Ok(InstructionOutcome::Continue)
}
