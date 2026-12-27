//! Supervisor-mode execution: external interrupt entry, privileged
//! instruction dispatch, and guest fault translation.

use crate::arch::constants::Constants;
use crate::arch::flags::{ControlUnitFlags, SupervisorMode};
use crate::arch::opcode::Opcode;
use crate::arch::traits::IMemory;
use crate::arch::word48::Word48;
use crate::cpu::{ProcessorState, SupervisorControl};
use crate::error::CoreError;
use crate::exec::extracode;
use crate::exec::frame::{ExecutionFrame, InstructionOutcome};
use crate::exec::memory;

pub(crate) struct SupervisorFailureDescription {
    pub signal: u64,
    pub return_word: u32,
    pub flags: u32,
}

pub(crate) fn execute_supervisor(
    state: &mut ProcessorState,
    memory: &mut dyn IMemory,
    supervisor: &mut SupervisorControl,
) -> Result<bool, CoreError> {
    let result = execute_supervisor_inner(state, memory, supervisor);
    if let Some(mapped) = memory.as_mapped_supervisor_memory() {
        let right = state.is_right_half();
        mapped.set_instruction_right_half(right);
    }
    result
}

fn execute_supervisor_inner(
    state: &mut ProcessorState,
    memory: &mut dyn IMemory,
    supervisor: &mut SupervisorControl,
) -> Result<bool, CoreError> {
    let pending_external = if let Some(io) = supervisor.io() {
        (io.pending_external_interrupts() != 0 || io.pending_peripheral_interrupt())
            && !state.is_right_half()
            && (supervisor.status().flags().0
                & ControlUnitFlags::EXTERNAL_INTERRUPTS_BLOCKED.0)
                == 0
            && supervisor.accepts_external_interrupt()
    } else {
        false
    };
    if pending_external {
        let sup_memory = memory::supervisor_memory(memory)?;
        supervisor.enter_external(state, sup_memory);
    }

    let start = state.k();
    let right = state.is_right_half();
    let stack_before = state.m()[Constants::STACK_REG];
    if let Some(mapped) = memory.as_mapped_supervisor_memory() {
        mapped.set_instruction_right_half(right);
    }

    let result = super::execute_core(state, memory, Some(&mut *supervisor));
    match result {
        Ok(stopped) => {
            supervisor.completed_instruction();
            Ok(stopped)
        }
        Err(err) if is_supervisor_guest_failure(&err) => {
            state.m[Constants::STACK_REG] = stack_before;
            let fault = describe_supervisor_failure(&err, state, supervisor, start, right)?;
            let sup_memory = memory::supervisor_memory(memory)?;
            supervisor.accept_internal_interrupt(
                state,
                sup_memory,
                fault.signal,
                fault.return_word,
                fault.flags,
            )?;
            Ok(false)
        }
        Err(err) => Err(err),
    }
}

fn is_supervisor_guest_failure(err: &CoreError) -> bool {
    match err {
        CoreError::MemoryProtection(_) | CoreError::MemoryControl(_) => true,
        CoreError::Processor(pe) => {
            pe.message.starts_with("Illegal instruction")
                || pe.message.starts_with("Unknown instruction")
                || pe.message == "Division by zero"
                || pe.message == "Arithmetic overflow"
        }
        _ => false,
    }
}

fn describe_supervisor_failure(
    err: &CoreError,
    state: &ProcessorState,
    supervisor: &SupervisorControl,
    start: u32,
    right: bool,
) -> Result<SupervisorFailureDescription, CoreError> {
    match err {
        CoreError::MemoryProtection(failure) => {
            if env_flag("BESM6_TRACE_FAULTS") {
                eprintln!(
                    "[mprot] K={:X} right={} mode={} pb={} ab={} raw={:06X} op={:X} addr={:X} page={:X} kind={} M15={:X} A={:012X} nextK={:X}",
                    start,
                    right,
                    supervisor.mode(),
                    supervisor.status().protection_blocked(),
                    supervisor.status().assignment_blocked(),
                    state.raw_instruction(),
                    (state.raw_instruction() >> 12) & 0x3F,
                    failure.mathematical_address,
                    failure.mathematical_page(),
                    failure.access_kind,
                    state.m()[15],
                    state.a().value(),
                    state.k()
                );
            }
            let command = matches!(
                failure.access_kind,
                crate::arch::MemoryAccessKind::InstructionLeft
                    | crate::arch::MemoryAccessKind::InstructionRight
            );
            let signal = if command {
                1u64 << 13
            } else {
                (1u64 << 19) | ((failure.mathematical_page() as u64) << 4)
            };
            let saved = if command {
                if right {
                    0x200u32
                } else {
                    0x300u32
                }
            } else if right {
                0x300u32
            } else {
                0x200u32
            };
            let return_word = if command && !right {
                start
            } else {
                Constants::normalize_address(start.wrapping_add(1))
            };
            Ok(SupervisorFailureDescription {
                signal,
                return_word,
                flags: saved,
            })
        }
        CoreError::MemoryControl(failure) => {
            let command = matches!(
                failure.access_kind,
                crate::arch::MemoryAccessKind::InstructionLeft
                    | crate::arch::MemoryAccessKind::InstructionRight
            );
            let register_read = ((state.raw_instruction() >> 12) & 0x3F)
                == Opcode::MOD.0 as u32
                && (state.effective_address() & 0x7F) < 8;
            let detail = if register_read {
                (failure.physical_address & 7) as u64
            } else {
                8u64 | ((failure.physical_address & 7) as u64)
            };
            let signal = if command {
                1u64 << 14
            } else {
                (1u64 << 20) | detail
            };
            let return_word = if right {
                Constants::normalize_address(start.wrapping_add(1))
            } else {
                start
            };
            let flags = if right { 0 } else { 0x100 };
            Ok(SupervisorFailureDescription {
                signal,
                return_word,
                flags,
            })
        }
        CoreError::Processor(failure) => {
            if env_flag("BESM6_TRACE_FAULTS") {
                eprintln!(
                    "[pex] K={:X} right={} raw={:06X} op={:X} msg={} M15={:X} A={:012X} nextK={:X}",
                    start,
                    right,
                    state.raw_instruction(),
                    (state.raw_instruction() >> 12) & 0x3F,
                    failure.message,
                    state.m()[15],
                    state.a().value(),
                    state.k()
                );
            }
            let signal = if failure.message == "Division by zero" {
                (7u64 << 20) | 0x8
            } else if failure.message == "Arithmetic overflow" {
                (3u64 << 20) | 0x8
            } else {
                1u64 << 12
            };
            let return_word = if right {
                Constants::normalize_address(start.wrapping_add(1))
            } else {
                start
            };
            let flags = if right { 0 } else { 0x100 };
            Ok(SupervisorFailureDescription {
                signal,
                return_word,
                flags,
            })
        }
        _ => Err(CoreError::invalid_argument(
            "Not a supervisor guest failure.",
        )),
    }
}

pub(crate) fn dispatch_supervisor(
    supervisor: &mut SupervisorControl,
    state: &mut ProcessorState,
    memory: &mut dyn IMemory,
    frame: &mut ExecutionFrame,
) -> Result<InstructionOutcome, CoreError> {
    let opcode = frame.instruction.opcode;
    let reg = frame.instruction.register as usize;
    let ea = Constants::normalize_address(frame.address.wrapping_add(state.m()[reg]));

    if extracode::can_execute(opcode) {
        let return_word = Constants::normalize_address(
            state.k() + if state.is_right_half() { 1 } else { 0 },
        );
        {
            let sup_memory = memory::supervisor_memory(memory)?;
            supervisor.enter_extracode(state, sup_memory, opcode.0 as u32, ea, return_word)?;
        }
        frame.set_effective_address(state, ea);
        frame.registers_in_state = true;
        frame.update_modification_register = false;
        return Ok(InstructionOutcome::Continue);
    }

    let privileged = supervisor.mode() != SupervisorMode::MATHEMATICAL;
    if opcode == Opcode::STOP && !privileged {
        if (supervisor.status().flags().0 & ControlUnitFlags::STOP_ON_CONTROL_INTERRUPT.0) == 0 {
            let return_word = Constants::normalize_address(
                state.k() + if state.is_right_half() { 1 } else { 0 },
            );
            let sup_memory = memory::supervisor_memory(memory)?;
            supervisor.enter_extracode(state, sup_memory, 0x33, ea, return_word)?;
            frame.update_modification_register = false;
        }
        frame.registers_in_state = true;
        return Ok(InstructionOutcome::Continue);
    }

    if matches!(
        opcode,
        Opcode::MOD | Opcode::EXT | Opcode::OP33 | Opcode::IJ
    ) {
        if !privileged {
            return Err(CoreError::processor(
                "Illegal instruction: supervisor command in mathematical mode",
            ));
        }
        state.effective_address = ea;
        match opcode {
            Opcode::MOD => {
                if (ea & 0x80) != 0 {
                    let value = {
                        let sup_memory = memory::supervisor_memory(memory)?;
                        supervisor.read_register(state, sup_memory, ea)?
                    };
                    frame.a = value.value();
                    state.set_logical();
                } else {
                    let sup_memory = memory::supervisor_memory(memory)?;
                    supervisor.write_register(sup_memory, ea, Word48::new(frame.a))?;
                }
            }
            Opcode::EXT => {
                let io = supervisor.io_mut().ok_or_else(|| {
                    CoreError::not_supported("No supervisor peripheral controller.")
                })?;
                if !io.ext32_enabled() {
                    let write = (state.raw_instruction() & (1u32 << 18)) != 0;
                    if write {
                        let dks_address = Constants::normalize_address(
                            (frame.address & 0xFFF).wrapping_add(state.m()[reg]),
                        );
                        io.write_kadopam(dks_address, Word48::new(frame.a));
                    } else {
                        frame.a = io.read_kadopam(ea).value();
                        state.set_logical();
                    }
                } else if (ea & 0x800) != 0 {
                    frame.a = io.read_device(ea).value();
                    state.set_logical();
                } else {
                    if env_flag("BESM6_TRACE_IOACC")
                        && (ea & 0x8FF) >= 64
                        && (ea & 0x8FF) <= 95
                    {
                        eprintln!(
                            "[ioacc] K={:X} ea={:X} A={:X}",
                            state.k(),
                            ea,
                            state.a().value()
                        );
                    }
                    io.write_device(ea, Word48::new(frame.a));
                }
            }
            Opcode::OP33 => {
                let io = supervisor.io_mut().ok_or_else(|| {
                    CoreError::not_supported("No supervisor peripheral controller.")
                })?;
                if (ea & 0x800) != 0 {
                    frame.a = io.read_device(ea).value();
                    state.set_logical();
                } else {
                    if env_flag("BESM6_TRACE_IOACC")
                        && (ea & 0x8FF) >= 64
                        && (ea & 0x8FF) <= 95
                    {
                        eprintln!(
                            "[ioacc33] K={:X} ea={:X} A={:X}",
                            state.k(),
                            ea,
                            state.a().value()
                        );
                    }
                    io.write_device(ea, Word48::new(frame.a));
                }
            }
            Opcode::IJ => {
                let sup_memory = memory::supervisor_memory(memory)?;
                supervisor.return_from_interrupt(state, sup_memory, reg as u32)?;
                frame.registers_in_state = true;
                frame.update_modification_register = false;
            }
            _ => unreachable!(),
        }
        return Ok(InstructionOutcome::Continue);
    }

    if matches!(opcode, Opcode::OP46 | Opcode::OP47) {
        if !privileged {
            return Err(CoreError::processor(
                "Illegal instruction: unused command in mathematical mode",
            ));
        }
        let target = (frame.address & 15) as usize;
        let mut value = frame.address;
        if opcode == Opcode::OP47 {
            value = value.wrapping_add(state.m()[target]);
        }
        state.m[target] = Constants::normalize_address(value);
        state.m[0] = 0;
        state.effective_address = frame.address;
        frame.registers_in_state = true;
        return Ok(InstructionOutcome::Continue);
    }

    if privileged && reg == 0 && matches!(opcode, Opcode::VTM | Opcode::UTM) {
        let status = supervisor
            .status()
            .with_supervisor_address_controls(frame.address)?;
        let sup_memory = memory::supervisor_memory(memory)?;
        supervisor.set_status(sup_memory, status);
        frame.registers_in_state = true;
        return Ok(InstructionOutcome::Continue);
    }

    if privileged
        && matches!(
            opcode,
            Opcode::ATI
                | Opcode::STI
                | Opcode::ITA
                | Opcode::ITS
                | Opcode::MTJ
                | Opcode::J_PLUS_M
        )
    {
        if opcode == Opcode::STI {
            return memory::execute_sti(state, memory, Some(&mut *supervisor), frame);
        }
        if opcode == Opcode::ITS {
            return memory::execute_its(state, memory, Some(&mut *supervisor), frame);
        }
        let target = (if matches!(opcode, Opcode::MTJ | Opcode::J_PLUS_M) {
            frame.address
        } else {
            ea
        }) & 31;
        state.effective_address = target;
        if opcode == Opcode::ATI {
            let value = Constants::normalize_address(frame.a as u32);
            let sup_memory = memory::supervisor_memory(memory)?;
            supervisor.write_modifier(state, sup_memory, target as i32, value)?;
        } else if opcode == Opcode::ITA {
            frame.a = supervisor.read_modifier(state, target as i32)? as u64;
            state.set_logical();
        } else {
            let mut value = state.m()[reg];
            if opcode == Opcode::J_PLUS_M && target < 16 {
                value = value.wrapping_add(supervisor.read_modifier(state, target as i32)?);
            }
            let sup_memory = memory::supervisor_memory(memory)?;
            supervisor.write_modifier(
                state,
                sup_memory,
                target as i32,
                Constants::normalize_address(value),
            )?;
        }
        return Ok(InstructionOutcome::Continue);
    }

    super::dispatch(state, memory, Some(&mut *supervisor), frame)
}

fn env_flag(name: &str) -> bool {
    std::env::var_os(name).is_some()
}
