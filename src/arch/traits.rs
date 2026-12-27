//! Architectural abstractions (Rust counterparts of the C# interfaces).

use crate::arch::flags::{ControlUnitStatus, SupervisorMode};
use crate::arch::mantissa_exponent::MantissaExponent;
use crate::arch::memory_word50::MemoryWord50;
use crate::arch::supervisor_types::SupervisorSnapshot;
use crate::arch::word48::Word48;
use crate::cpu::ProcessorState;
use crate::error::CoreError;

/// Accumulator / low-register / control-register state visible to the ALU.
pub trait IRegisters {
    fn a(&self) -> Word48;
    fn set_a(&mut self, value: Word48);
    fn y(&self) -> Word48;
    fn set_y(&mut self, value: Word48);
    fn r(&self) -> u32;
    fn set_r(&mut self, value: u32);
}

/// Processor register operations.
pub trait IRegisterOps: IRegisters {
    fn k(&self) -> u32;
    fn set_k(&mut self, value: u32);
    fn intercept_count(&self) -> i32;
    fn set_intercept_count(&mut self, value: i32);
    fn get_m(&self, index: i32) -> u32;
    fn set_m(&mut self, index: i32, value: u32);
    fn set_a_value(&mut self, value: u64);
    fn set_y_value(&mut self, value: u64);
    fn intercept(&mut self, message: &str) -> bool;
}

/// Arithmetic logic unit.
pub trait IAlu {
    fn add(&mut self, val: Word48, negate_a: bool, negate_val: bool) -> Result<(), CoreError>;
    fn add_exponent(&mut self, val: i32) -> Result<(), CoreError>;
    fn change_sign(&mut self, negate_a: bool) -> Result<(), CoreError>;
    fn multiply(&mut self, val: Word48) -> Result<(), CoreError>;
    fn divide(&mut self, val: Word48) -> Result<(), CoreError>;
    fn shift(&mut self, nbits: i32) -> Result<(), CoreError>;
    fn normalize_and_round(
        &mut self,
        a: MantissaExponent,
        y: u64,
        round_flag: bool,
    ) -> Result<(), CoreError>;
}

/// Address space interface used by the CPU.
pub trait IMemory {
    fn size(&self) -> usize;
    fn read(&mut self, address: u32) -> Result<Word48, CoreError>;
    fn write(&mut self, address: u32, word: Word48) -> Result<(), CoreError>;
    fn fetch(&mut self, address: u32) -> Result<u64, CoreError>;

    /// Downcast hook for supervisor-capable memories.
    fn as_supervisor_memory(&mut self) -> Option<&mut dyn ISupervisorMemory> {
        None
    }

    /// Downcast hook for mapped/fault-aware supervisor memories.
    fn as_mapped_supervisor_memory(&mut self) -> Option<&mut dyn IMappedSupervisorMemory> {
        None
    }
}

/// Supervisor address-translation/protection memory operations.
pub trait ISupervisorMemory: IMemory {
    fn supervisor(&self) -> bool;
    fn set_supervisor(&mut self, value: bool);
    fn assignment_blocked(&self) -> bool;
    fn set_assignment_blocked(&mut self, value: bool);
    fn protection_blocked(&self) -> bool;
    fn set_protection_blocked(&mut self, value: bool);
    fn invert_left_store_control(&self) -> bool;
    fn set_invert_left_store_control(&mut self, value: bool);
    fn invert_right_store_control(&self) -> bool;
    fn set_invert_right_store_control(&mut self, value: bool);
    fn operand_protection_mask(&self) -> u32;

    fn apply_control_status(&mut self, status: ControlUnitStatus);
    fn read_operand_buffer_register(&self, register: usize) -> Result<MemoryWord50, CoreError>;
    fn write_operand_buffer_register(
        &mut self,
        register: usize,
        value: Word48,
    ) -> Result<(), CoreError>;
    fn validate_import_assignment_group(
        &self,
        group: u32,
        accumulator: Word48,
    ) -> Result<(), CoreError>;
    fn import_assignment_group(
        &mut self,
        group: u32,
        accumulator: Word48,
    ) -> Result<(), CoreError>;
    fn import_protection_group(&mut self, group: u32, accumulator: Word48)
        -> Result<(), CoreError>;
    fn guest_assignment_changing(&mut self);
}

/// Mapped, fault-aware supervisor memory (instruction/operand paths).
pub trait IMappedSupervisorMemory: ISupervisorMemory {
    fn instruction_right_half(&self) -> bool;
    fn set_instruction_right_half(&mut self, value: bool);
    fn reset_assignment_and_protection(&mut self);
    fn fetch_instruction(&mut self, address: u32, right_half: bool)
        -> Result<Word48, CoreError>;
    fn read_operand(&mut self, address: u32) -> Result<Word48, CoreError>;
    fn write_operand(&mut self, address: u32, word: Word48) -> Result<(), CoreError>;
}

/// Supervisor peripheral controller interface (implementation lives in
/// the devices layer, not in the core crate).
pub trait ISupervisorIo {
    fn read_register(&mut self, register: u32) -> Word48;
    fn write_register(&mut self, register: u32, value: Word48);
    fn read_device(&mut self, address: u32) -> Word48;
    fn write_device(&mut self, address: u32, value: Word48);
    fn pending_external_interrupts(&self) -> u64;
    fn pending_peripheral_interrupt(&self) -> bool;
    fn latch_peripheral_interrupt(&mut self);

    fn ext32_enabled(&self) -> bool {
        true
    }
    fn read_kadopam(&mut self, _address: u32) -> Word48 {
        Word48::ZERO
    }
    fn write_kadopam(&mut self, _address: u32, _value: Word48) {}
}

/// Supervisor control unit interface.
pub trait ISupervisorControl {
    fn arithmetic_stop_blocked(&self) -> bool;
    fn accepts_external_interrupt(&self) -> bool;
    fn internal_interrupts(&self) -> u64;
    fn is_supervisor(&self) -> bool;
    fn mode(&self) -> SupervisorMode;
    fn panel_stop_enabled(&self) -> bool;
    fn saved_flags(&self) -> u32;
    fn status(&self) -> ControlUnitStatus;

    fn set_panel_stop_enabled(&mut self, value: bool);

    fn completed_instruction(&mut self);
    fn latch_internal_cause(&mut self, interrupt_flags: u64);
    fn reset_cpu(&mut self, memory: &mut dyn ISupervisorMemory);
    fn set_mode(&mut self, memory: &mut dyn ISupervisorMemory, mode: SupervisorMode)
        -> Result<(), CoreError>;
    fn set_status(&mut self, memory: &mut dyn ISupervisorMemory, status: ControlUnitStatus);
    fn get_comparison_address(&self, register: i32) -> Result<u32, CoreError>;
    fn read_modifier(&self, state: &ProcessorState, register: i32) -> Result<u32, CoreError>;
    fn write_modifier(
        &mut self,
        state: &mut ProcessorState,
        memory: &mut dyn ISupervisorMemory,
        register: i32,
        value: u32,
    ) -> Result<(), CoreError>;
    fn snapshot(&self, state: &ProcessorState) -> SupervisorSnapshot;
    fn enter_extracode(
        &mut self,
        state: &mut ProcessorState,
        memory: &mut dyn ISupervisorMemory,
        opcode: u32,
        effective_address: u32,
        return_word: u32,
    ) -> Result<(), CoreError>;
    fn enter_external(&mut self, state: &mut ProcessorState, memory: &mut dyn ISupervisorMemory);
    fn accept_internal_interrupt(
        &mut self,
        state: &mut ProcessorState,
        memory: &mut dyn ISupervisorMemory,
        signal: u64,
        return_word: u32,
        saved_flags: u32,
    ) -> Result<(), CoreError>;
    fn enter_internal(
        &mut self,
        state: &mut ProcessorState,
        memory: &mut dyn ISupervisorMemory,
        interrupt_flags: u64,
        return_word: u32,
        saved_flags: u32,
    );
    fn return_from_interrupt(
        &mut self,
        state: &mut ProcessorState,
        memory: &mut dyn ISupervisorMemory,
        instruction_register: u32,
    ) -> Result<(), CoreError>;
    fn read_register(
        &mut self,
        state: &ProcessorState,
        memory: &mut dyn ISupervisorMemory,
        address: u32,
    ) -> Result<Word48, CoreError>;
    fn write_register(
        &mut self,
        memory: &mut dyn ISupervisorMemory,
        address: u32,
        value: Word48,
    ) -> Result<(), CoreError>;
}
