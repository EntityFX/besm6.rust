//! Supervisor control unit (TO-8 sections 3.55-3.60, 6.16, 6.35, 7.5-7.21).

use crate::arch::extracode::ExtracodeRouting;
use crate::arch::flags::{
    ControlUnitFlags, ControlUnitStatus, SupervisorMode,
};
use crate::arch::traits::{ISupervisorControl, ISupervisorIo, ISupervisorMemory};
use crate::arch::supervisor_types::SupervisorSnapshot;
use crate::arch::word48::Word48;
use crate::cpu::state::ProcessorState;
use crate::error::{CoreError, SupervisorHaltException};

/// State and behavior of the supervisor control unit.
pub struct SupervisorControl {
    special: [u32; 32],
    status: ControlUnitStatus,
    mode: SupervisorMode,
    instruction_watch_delay: i32,
    instruction_watch_active: bool,
    operand_watch_active: bool,
    internal_interrupt_guard: bool,
    internal_interrupts: u64,
    arithmetic_stop_blocked: bool,
    panel_stop_enabled: bool,
    io: Option<Box<dyn ISupervisorIo>>,
    entry_trace: Option<Box<dyn FnMut(&str)>>,
    internal_interrupt_accepted: Vec<Box<dyn FnMut(u64, u32, u32)>>,
}

impl SupervisorControl {
    pub const SAVED_FLAGS_MASK: u32 = 0x73F;
    pub const SAVED_RIGHT_HALF: u32 = 0x100;
    pub const SAVED_NEXT_INSTRUCTION: u32 = 0x200;
    pub const SAVED_ADDRESS_MODIFICATION: u32 = 0x10;
    pub const EXTRACODE_STATUS: u32 = 0x407;

    pub fn new(memory: &mut dyn ISupervisorMemory) -> Self {
        let mut control = Self {
            special: [0; 32],
            status: ControlUnitStatus::default(),
            mode: SupervisorMode::MATHEMATICAL,
            instruction_watch_delay: 0,
            instruction_watch_active: false,
            operand_watch_active: false,
            internal_interrupt_guard: false,
            internal_interrupts: 0,
            arithmetic_stop_blocked: true,
            panel_stop_enabled: true,
            io: None,
            entry_trace: None,
            internal_interrupt_accepted: Vec::new(),
        };
        control.reset_cpu(memory);
        control
    }

    #[inline]
    pub fn io(&self) -> Option<&(dyn ISupervisorIo + '_)> {
        self.io.as_deref()
    }

    #[inline]
    pub fn io_mut(&mut self) -> Option<&mut (dyn ISupervisorIo + '_)> {
        match self.io.as_mut() {
            Some(io) => Some(&mut **io),
            None => None,
        }
    }

    pub fn set_io(&mut self, io: Option<Box<dyn ISupervisorIo>>) {
        self.io = io;
    }

    pub fn set_entry_trace(&mut self, trace: Option<Box<dyn FnMut(&str)>>) {
        self.entry_trace = trace;
    }

    pub fn on_internal_interrupt_accepted<F: FnMut(u64, u32, u32) + 'static>(&mut self, handler: F) {
        self.internal_interrupt_accepted.push(Box::new(handler));
    }

    #[inline]
    pub fn internal_interrupts(&self) -> u64 {
        self.internal_interrupts
    }

    #[inline]
    pub fn saved_flags(&self) -> u32 {
        self.special[23]
    }

    #[inline]
    pub fn is_supervisor(&self) -> bool {
        self.mode != SupervisorMode::MATHEMATICAL
    }

    #[inline]
    pub fn arithmetic_stop_blocked(&self) -> bool {
        self.arithmetic_stop_blocked
    }

    #[inline]
    pub fn accepts_external_interrupt(&self) -> bool {
        !self.internal_interrupt_guard
    }

    #[inline]
    pub fn panel_stop_enabled(&self) -> bool {
        self.panel_stop_enabled
    }

    pub fn set_panel_stop_enabled(&mut self, value: bool) {
        self.panel_stop_enabled = value;
    }

    #[inline]
    pub fn fast_instruction_watch_active(&self) -> bool {
        self.instruction_watch_active
    }

    #[inline]
    pub fn fast_operand_watch_active(&self) -> bool {
        self.operand_watch_active
    }

    #[inline]
    pub fn fast_instruction_watch_delay(&self) -> i32 {
        self.instruction_watch_delay
    }

    /// Reset the supervisor CPU state (called on Processor::reset).
    pub fn reset_cpu(&mut self, memory: &mut dyn ISupervisorMemory) {
        self.special = [0; 32];
        self.internal_interrupts = 0;
        self.arithmetic_stop_blocked = true;
        self.internal_interrupt_guard = false;
        self.instruction_watch_active = false;
        self.operand_watch_active = false;
        self.instruction_watch_delay = 0;
        self.set_status(
            memory,
            ControlUnitStatus::from_known_flags(ControlUnitFlags(0x40F)),
        );
        self.special[23] = 0x407;
        self.set_mode(memory, SupervisorMode::EXTRACODE)
            .expect("EXTRACODE is a valid supervisor mode");
        memory.set_invert_left_store_control(false);
        memory.set_invert_right_store_control(false);
    }

    #[inline]
    pub fn status(&self) -> ControlUnitStatus {
        self.status
    }

    pub fn set_status(&mut self, memory: &mut dyn ISupervisorMemory, status: ControlUnitStatus) {
        self.status = status;
        memory.apply_control_status(status);
    }

    #[inline]
    pub fn mode(&self) -> SupervisorMode {
        self.mode
    }

    pub fn set_mode(
        &mut self,
        memory: &mut dyn ISupervisorMemory,
        mode: SupervisorMode,
    ) -> Result<(), CoreError> {
        if (mode.0 & !(SupervisorMode::EXTRACODE.0 | SupervisorMode::INTERRUPT.0)) != 0 {
            return Err(CoreError::invalid_argument(
                "Unknown supervisor mode flags.",
            ));
        }
        self.mode = mode;
        memory.set_supervisor(mode != SupervisorMode::MATHEMATICAL);
        Ok(())
    }

    pub fn read_modifier(
        &self,
        state: &ProcessorState,
        register: i32,
    ) -> Result<u32, CoreError> {
        validate_register(register)?;
        if register < 16 {
            return Ok(if register == 0 {
                0
            } else {
                state.m[(register & 0xF) as usize]
            });
        }
        self.require_supervisor()?;
        if register == 16 {
            return Ok(state.c());
        }
        if matches!(register, 17 | 28 | 29) {
            return Err(CoreError::processor(
                "Illegal instruction: special modifier is write-only (TO-8 7.8, 7.19, 7.21).",
            ));
        }
        if matches!(register, 23 | 26 | 27) {
            return Ok(self.special[register as usize]);
        }
        Err(CoreError::not_supported(format!(
            "Special modifier {register} is not implemented."
        )))
    }

    pub fn write_modifier(
        &mut self,
        state: &mut ProcessorState,
        memory: &mut dyn ISupervisorMemory,
        register: i32,
        value: u32,
    ) -> Result<(), CoreError> {
        validate_register(register)?;
        let value = value & 0x7FFF;
        if register < 16 {
            if register != 0 {
                state.m[register as usize] = value;
            }
            return Ok(());
        }
        self.require_supervisor()?;
        match register {
            16 => {
                state.c = value;
            }
            17 => {
                let status = ControlUnitStatus::from_known_flags(ControlUnitFlags(
                    value & ControlUnitStatus::KNOWN_MASK,
                ));
                self.set_status(memory, status);
            }
            23 => {
                self.special[23] = value & Self::SAVED_FLAGS_MASK;
            }
            26 | 27 => {
                self.special[register as usize] = value;
            }
            28 | 29 => {
                self.special[register as usize] = value
                    | if self.status.assignment_blocked() {
                        0x8000
                    } else {
                        0
                    };
                if register == 28 {
                    self.instruction_watch_active = true;
                    self.instruction_watch_delay = 5;
                } else {
                    self.operand_watch_active = true;
                }
            }
            _ => {
                return Err(CoreError::not_supported(format!(
                    "Special modifier {register} is not implemented."
                )));
            }
        }
        Ok(())
    }

    pub fn get_comparison_address(&self, register: i32) -> Result<u32, CoreError> {
        if !matches!(register, 28 | 29) {
            return Err(CoreError::invalid_argument(
                "Comparison address is defined only for registers 28 and 29.",
            ));
        }
        Ok(self.special[register as usize])
    }

    pub fn completed_instruction(&mut self) {
        self.internal_interrupt_guard = false;
        if self.instruction_watch_delay > 0 {
            self.instruction_watch_delay -= 1;
        }
    }

    pub fn snapshot(&self, state: &ProcessorState) -> SupervisorSnapshot {
        let mut registers = [0u32; 16];
        registers.copy_from_slice(&self.special[16..32]);
        registers[0] = state.c();
        registers[1] = self.status.encoded_controls();
        SupervisorSnapshot {
            status: self.status,
            mode: self.mode,
            internal_interrupts: self.internal_interrupts,
            special_registers: registers,
            arithmetic_stop_blocked: self.arithmetic_stop_blocked,
            panel_stop_enabled: self.panel_stop_enabled,
            instruction_watch_active: self.instruction_watch_active,
            operand_watch_active: self.operand_watch_active,
            instruction_watch_delay: self.instruction_watch_delay,
        }
    }

    pub fn enter_extracode(
        &mut self,
        state: &mut ProcessorState,
        memory: &mut dyn ISupervisorMemory,
        opcode: u32,
        effective_address: u32,
        return_word: u32,
    ) -> Result<(), CoreError> {
        self.trace_entry(state, "extracode", opcode, 0);
        if env_flag("BESM6_TRACE_XC") {
            eprintln!("[xc] {:02X}", opcode);
            if env_flag("BESM6_TRACE_E57") && opcode == 0x2F {
                eprintln!(
                    "[e57] A={:X} ea={:X} rw={:X} M13={:X} M15={:X} K={:X}",
                    state.a().value(),
                    effective_address,
                    return_word,
                    state.m[13],
                    state.m[15],
                    state.k()
                );
            }
        }
        let vector = ExtracodeRouting::vector(opcode)?;
        self.special[23] = self.capture_status_and_supervisor();
        self.special[26] = return_word & 0x7FFF;
        state.m[14] = effective_address & 0x7FFF;
        self.enter(state, memory, vector, SupervisorMode::EXTRACODE, true);
        Ok(())
    }

    pub fn enter_external(
        &mut self,
        state: &mut ProcessorState,
        memory: &mut dyn ISupervisorMemory,
    ) {
        if let Some(io) = self.io.as_mut() {
            if io.pending_peripheral_interrupt() {
                io.latch_peripheral_interrupt();
            }
        }
        self.trace_entry(state, "external", 0, 0);
        self.special[23] = self.capture_status_and_supervisor()
            | if state.c_active() {
                Self::SAVED_ADDRESS_MODIFICATION
            } else {
                0
            };
        self.special[27] = state.k() & 0x7FFF;
        self.enter(state, memory, 0x141, SupervisorMode::INTERRUPT, false);
    }

    pub fn latch_internal_cause(&mut self, interrupt_flags: u64) {
        self.internal_interrupts |= interrupt_flags & Word48::MASK48;
    }

    pub fn accept_internal_interrupt(
        &mut self,
        state: &mut ProcessorState,
        memory: &mut dyn ISupervisorMemory,
        signal: u64,
        return_word: u32,
        saved_flags: u32,
    ) -> Result<(), CoreError> {
        for handler in &mut self.internal_interrupt_accepted {
            handler(signal, return_word, saved_flags);
        }
        let arithmetic = (signal & (3u64 << 21)) != 0;
        let control = (signal & ((1u64 << 20) | (1u64 << 14))) != 0;
        let operand_protection = (signal & (1u64 << 19)) != 0 && (signal & (1u64 << 20)) == 0;
        let stop = if arithmetic {
            ControlUnitFlags::STOP_ON_INTERNAL_INTERRUPT | ControlUnitFlags::STOP_ON_CONTROL_INTERRUPT
        } else if control {
            ControlUnitFlags::STOP_ON_CONTROL_INTERRUPT
        } else {
            ControlUnitFlags::STOP_ON_INTERNAL_INTERRUPT
        };
        if !operand_protection
            && (!arithmetic || !self.arithmetic_stop_blocked)
            && (self.status.flags().0 & stop.0) != 0
        {
            return Err(CoreError::SupervisorHalt(SupervisorHaltException::new(
                signal,
            )));
        }
        let double_interrupt = self.internal_interrupt_guard;
        self.internal_interrupt_guard = true;
        self.enter_internal(state, memory, signal, return_word, saved_flags);
        if double_interrupt {
            return Err(CoreError::processor("Double interrupt"));
        }
        Ok(())
    }

    pub fn enter_internal(
        &mut self,
        state: &mut ProcessorState,
        memory: &mut dyn ISupervisorMemory,
        interrupt_flags: u64,
        return_word: u32,
        saved_flags: u32,
    ) {
        self.trace_entry(state, "internal", return_word, interrupt_flags);
        if env_flag("BESM6_TRACE_INT") {
            eprintln!(
                "[enter-int] sig={:X} rw={:X} sf={:X} mode={} K={:X} right={}",
                interrupt_flags,
                return_word,
                saved_flags,
                self.mode,
                state.k(),
                if state.is_right_half() { 1 } else { 0 }
            );
        }
        self.latch_internal_cause(interrupt_flags);
        self.special[23] = (self.capture_flags(state)
            & !(Self::SAVED_RIGHT_HALF | Self::SAVED_NEXT_INSTRUCTION))
            | (saved_flags & (Self::SAVED_RIGHT_HALF | Self::SAVED_NEXT_INSTRUCTION | 0x30));
        self.special[27] = return_word & 0x7FFF;
        self.enter(state, memory, 0x140, SupervisorMode::INTERRUPT, false);
    }

    pub fn return_from_interrupt(
        &mut self,
        state: &mut ProcessorState,
        memory: &mut dyn ISupervisorMemory,
        instruction_register: u32,
    ) -> Result<(), CoreError> {
        if !self.is_supervisor() {
            return Err(CoreError::processor(
                "Return from interrupt requires supervisor mode.",
            ));
        }
        let saved = self.special[23];
        let status_bits = (self.status.encoded_controls()
            & ControlUnitFlags::MATCH_WRITE_ADDRESS.0)
            | (saved & ControlUnitStatus::ADDRESS_CONTROL_MASK);
        self.set_status(
            memory,
            ControlUnitStatus::from_known_flags(ControlUnitFlags(status_bits)),
        );
        let mode = SupervisorMode((saved >> 2) & 3);
        self.set_mode(memory, mode)?;
        state.k = self.special[24 + ((instruction_register & 3) as usize)];
        state.is_right_half = (saved & Self::SAVED_RIGHT_HALF) != 0;
        state.c_active = (saved & Self::SAVED_ADDRESS_MODIFICATION) != 0 && state.c != 0;
        if env_flag("BESM6_TRACE_INT") {
            eprintln!(
                "[iret] reg={} saved={:X} -> K={:X} right={} mode={} C={:X} Cact={}",
                instruction_register & 3,
                saved,
                state.k,
                if state.is_right_half { 1 } else { 0 },
                self.mode,
                state.c,
                if state.c_active { 1 } else { 0 }
            );
        }
        Ok(())
    }

    pub fn read_register(
        &mut self,
        state: &ProcessorState,
        memory: &mut dyn ISupervisorMemory,
        address: u32,
    ) -> Result<Word48, CoreError> {
        self.require_supervisor()?;
        let register = address & 0x7F;
        if register < 8 {
            return Ok(memory
                .read_operand_buffer_register(register as usize)?
                .data());
        }
        if register == 0x1F {
            let io_value = if let Some(io) = self.io.as_mut() {
                io.read_register(register).value()
            } else {
                0
            };
            return Ok(Word48::new(self.internal_interrupts | io_value));
        }
        Ok(state.a())
    }

    pub fn write_register(
        &mut self,
        memory: &mut dyn ISupervisorMemory,
        address: u32,
        value: Word48,
    ) -> Result<(), CoreError> {
        self.require_supervisor()?;
        let register = address & 0x7F;
        if register < 8 {
            memory.write_operand_buffer_register(register as usize, value)?;
            return Ok(());
        }
        if (0x10..=0x17).contains(&register) {
            let group = register & 7;
            memory.validate_import_assignment_group(group, value)?;
            memory.guest_assignment_changing();
            memory.import_assignment_group(group, value)?;
            return Ok(());
        }
        if (0x18..=0x1B).contains(&register) {
            memory.import_protection_group(register & 3, value)?;
            return Ok(());
        }
        if (0x40..=0x5F).contains(&register) {
            self.arithmetic_stop_blocked = (register & 1) != 0;
            memory.set_invert_right_store_control((register & 2) != 0);
            memory.set_invert_left_store_control((register & 4) != 0);
            return Ok(());
        }
        if register == 0x1F {
            self.internal_interrupts &= value.value();
            if let Some(io) = self.io.as_mut() {
                io.write_register(register, value);
            }
            return Ok(());
        }
        if register == 0x1D || register == 0x1E {
            if let Some(io) = self.io.as_mut() {
                io.write_register(register, value);
            }
            return Ok(());
        }
        Ok(())
    }

    fn capture_status_and_supervisor(&self) -> u32 {
        (self.status.encoded_controls() & ControlUnitStatus::ADDRESS_CONTROL_MASK)
            | (self.mode.0 << 2)
    }

    fn capture_flags(&self, state: &ProcessorState) -> u32 {
        self.capture_status_and_supervisor()
            | if state.c_active() {
                Self::SAVED_ADDRESS_MODIFICATION
            } else {
                0
            }
            | if state.is_right_half() {
                Self::SAVED_RIGHT_HALF
            } else {
                0
            }
    }

    fn trace_entry(&mut self, state: &ProcessorState, kind: &str, tag: u32, signal: u64) {
        let line = format!(
            "{} tag=0o{:o} sig=0o{:o} K=0o{:o} H={} PSW=0o{:o} SPSW=0o{:o} mode={} CA={}",
            kind,
            tag,
            signal,
            state.k(),
            if state.is_right_half() { 1 } else { 0 },
            self.status.encoded_controls(),
            self.special[23],
            self.mode,
            if state.c_active() { 1 } else { 0 }
        );
        if let Some(trace) = self.entry_trace.as_mut() {
            trace(&line);
        }
    }

    fn enter(
        &mut self,
        state: &mut ProcessorState,
        memory: &mut dyn ISupervisorMemory,
        vector: u32,
        mode: SupervisorMode,
        halt_on_entry: bool,
    ) {
        let new_status = if halt_on_entry {
            ControlUnitStatus::from_known_flags(ControlUnitFlags(Self::EXTRACODE_STATUS))
        } else {
            ControlUnitStatus::from_known_flags(ControlUnitFlags(
                self.status.encoded_controls() | ControlUnitStatus::ADDRESS_CONTROL_MASK,
            ))
        };
        self.set_status(memory, new_status);
        self.set_mode(memory, mode)
            .expect("internal supervisor mode is valid");
        state.k = vector;
        state.is_right_half = false;
        state.c_active = false;
    }

    fn require_supervisor(&self) -> Result<(), CoreError> {
        if !self.is_supervisor() {
            return Err(CoreError::processor(
                "Illegal instruction: register access requires supervisor mode.",
            ));
        }
        Ok(())
    }
}

impl ISupervisorControl for SupervisorControl {
    fn arithmetic_stop_blocked(&self) -> bool {
        SupervisorControl::arithmetic_stop_blocked(self)
    }

    fn accepts_external_interrupt(&self) -> bool {
        SupervisorControl::accepts_external_interrupt(self)
    }

    fn internal_interrupts(&self) -> u64 {
        SupervisorControl::internal_interrupts(self)
    }

    fn is_supervisor(&self) -> bool {
        SupervisorControl::is_supervisor(self)
    }

    fn mode(&self) -> SupervisorMode {
        SupervisorControl::mode(self)
    }

    fn panel_stop_enabled(&self) -> bool {
        SupervisorControl::panel_stop_enabled(self)
    }

    fn saved_flags(&self) -> u32 {
        SupervisorControl::saved_flags(self)
    }

    fn status(&self) -> ControlUnitStatus {
        SupervisorControl::status(self)
    }

    fn set_panel_stop_enabled(&mut self, value: bool) {
        SupervisorControl::set_panel_stop_enabled(self, value)
    }

    fn completed_instruction(&mut self) {
        SupervisorControl::completed_instruction(self)
    }

    fn latch_internal_cause(&mut self, interrupt_flags: u64) {
        SupervisorControl::latch_internal_cause(self, interrupt_flags)
    }

    fn reset_cpu(&mut self, memory: &mut dyn ISupervisorMemory) {
        SupervisorControl::reset_cpu(self, memory)
    }

    fn set_mode(
        &mut self,
        memory: &mut dyn ISupervisorMemory,
        mode: SupervisorMode,
    ) -> Result<(), CoreError> {
        SupervisorControl::set_mode(self, memory, mode)
    }

    fn set_status(&mut self, memory: &mut dyn ISupervisorMemory, status: ControlUnitStatus) {
        SupervisorControl::set_status(self, memory, status)
    }

    fn get_comparison_address(&self, register: i32) -> Result<u32, CoreError> {
        SupervisorControl::get_comparison_address(self, register)
    }

    fn read_modifier(&self, state: &ProcessorState, register: i32) -> Result<u32, CoreError> {
        SupervisorControl::read_modifier(self, state, register)
    }

    fn write_modifier(
        &mut self,
        state: &mut ProcessorState,
        memory: &mut dyn ISupervisorMemory,
        register: i32,
        value: u32,
    ) -> Result<(), CoreError> {
        SupervisorControl::write_modifier(self, state, memory, register, value)
    }

    fn snapshot(&self, state: &ProcessorState) -> SupervisorSnapshot {
        SupervisorControl::snapshot(self, state)
    }

    fn enter_extracode(
        &mut self,
        state: &mut ProcessorState,
        memory: &mut dyn ISupervisorMemory,
        opcode: u32,
        effective_address: u32,
        return_word: u32,
    ) -> Result<(), CoreError> {
        SupervisorControl::enter_extracode(
            self,
            state,
            memory,
            opcode,
            effective_address,
            return_word,
        )
    }

    fn enter_external(&mut self, state: &mut ProcessorState, memory: &mut dyn ISupervisorMemory) {
        SupervisorControl::enter_external(self, state, memory)
    }

    fn accept_internal_interrupt(
        &mut self,
        state: &mut ProcessorState,
        memory: &mut dyn ISupervisorMemory,
        signal: u64,
        return_word: u32,
        saved_flags: u32,
    ) -> Result<(), CoreError> {
        SupervisorControl::accept_internal_interrupt(
            self,
            state,
            memory,
            signal,
            return_word,
            saved_flags,
        )
    }

    fn enter_internal(
        &mut self,
        state: &mut ProcessorState,
        memory: &mut dyn ISupervisorMemory,
        interrupt_flags: u64,
        return_word: u32,
        saved_flags: u32,
    ) {
        SupervisorControl::enter_internal(
            self,
            state,
            memory,
            interrupt_flags,
            return_word,
            saved_flags,
        )
    }

    fn return_from_interrupt(
        &mut self,
        state: &mut ProcessorState,
        memory: &mut dyn ISupervisorMemory,
        instruction_register: u32,
    ) -> Result<(), CoreError> {
        SupervisorControl::return_from_interrupt(self, state, memory, instruction_register)
    }

    fn read_register(
        &mut self,
        state: &ProcessorState,
        memory: &mut dyn ISupervisorMemory,
        address: u32,
    ) -> Result<Word48, CoreError> {
        SupervisorControl::read_register(self, state, memory, address)
    }

    fn write_register(
        &mut self,
        memory: &mut dyn ISupervisorMemory,
        address: u32,
        value: Word48,
    ) -> Result<(), CoreError> {
        SupervisorControl::write_register(self, memory, address, value)
    }
}

fn validate_register(register: i32) -> Result<(), CoreError> {
    if !(0..=31).contains(&register) {
        return Err(CoreError::invalid_argument(
            "Supervisor modifier register must be in range 0-31.",
        ));
    }
    Ok(())
}

fn env_flag(name: &str) -> bool {
    std::env::var_os(name).is_some()
}
