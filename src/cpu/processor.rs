//! BESM-6 processor facade.

use crate::arch::constants::Constants;
use crate::arch::flags::ProcessorProfile;
use crate::arch::instruction::{DecodedInstruction, InstructionCodec};
use crate::arch::opcode::Opcode;
use crate::arch::traits::{IRegisterOps, IRegisters};
use crate::arch::word48::Word48;
use crate::cpu::state::ProcessorState;
use crate::cpu::supervisor::SupervisorControl;
use crate::error::CoreError;
use crate::memory::MappedMemory;

/// BESM-6 processor: register state plus instruction execution.
pub struct Processor<M: crate::arch::traits::IMemory = MappedMemory> {
    state: ProcessorState,
    memory: M,
    profile: ProcessorProfile,
    supervisor: Option<SupervisorControl>,
}

impl<M: crate::arch::traits::IMemory> Processor<M> {
    /// Construct a processor around `memory` for `profile`.
    pub fn new(memory: M, profile: ProcessorProfile) -> Result<Self, CoreError> {
        let mut memory = memory;
        if profile == ProcessorProfile::Supervisor && memory.as_supervisor_memory().is_none() {
            return Err(CoreError::invalid_argument(
                "Supervisor profile requires supervisor-capable memory.",
            ));
        }
        let supervisor = if profile == ProcessorProfile::Supervisor {
            let supervisor_memory = memory
                .as_supervisor_memory()
                .expect("checked supervisor-capable memory");
            Some(SupervisorControl::new(supervisor_memory))
        } else {
            None
        };
        let mut processor = Self {
            state: ProcessorState::new(),
            memory,
            profile,
            supervisor,
        };
        processor.reset();
        Ok(processor)
    }

    #[inline]
    pub fn memory(&self) -> &M {
        &self.memory
    }

    #[inline]
    pub fn memory_mut(&mut self) -> &mut M {
        &mut self.memory
    }

    #[inline]
    pub fn profile(&self) -> ProcessorProfile {
        self.profile
    }

    #[inline]
    pub fn supervisor(&self) -> Option<&SupervisorControl> {
        self.supervisor.as_ref()
    }

    #[inline]
    pub fn supervisor_mut(&mut self) -> Option<&mut SupervisorControl> {
        self.supervisor.as_mut()
    }

    #[inline]
    pub fn state(&self) -> &ProcessorState {
        &self.state
    }

    #[inline]
    pub fn state_mut(&mut self) -> &mut ProcessorState {
        &mut self.state
    }

    pub fn reset(&mut self) {
        self.state.reset();
        if let Some(supervisor) = self.supervisor.as_mut() {
            let memory = self
                .memory
                .as_supervisor_memory()
                .expect("supervisor profile has supervisor-capable memory");
            supervisor.reset_cpu(memory);
        }
    }

    pub fn start_at(&mut self, address: u32) {
        self.state.k = Constants::normalize_address(address);
        self.state.is_right_half = false;
    }

    /// Execute one instruction; returns `Ok(true)` when STOP was executed.
    pub fn step(&mut self) -> Result<bool, CoreError> {
        crate::exec::execute_step(
            &mut self.state,
            &mut self.memory,
            self.supervisor.as_mut(),
        )
    }

    /// Peek at the opcode of the next instruction.
    pub fn peek_opcode(&mut self) -> Result<Opcode, CoreError> {
        let k = Constants::normalize_address(self.state.k);
        let word = self.memory.fetch(k)?;
        let half = InstructionCodec::select_half(word, self.state.is_right_half);
        let decoded: DecodedInstruction = InstructionCodec::decode_half(half);
        Ok(decoded.opcode)
    }

    #[inline]
    pub fn a(&self) -> Word48 {
        self.state.a
    }

    pub fn set_a(&mut self, value: Word48) {
        self.state.a = value;
    }

    #[inline]
    pub fn y(&self) -> Word48 {
        self.state.y
    }

    pub fn set_y(&mut self, value: Word48) {
        self.state.y = value;
    }

    #[inline]
    pub fn r(&self) -> u32 {
        self.state.r()
    }

    pub fn set_r(&mut self, value: u32) {
        self.state.set_r(value);
    }

    #[inline]
    pub fn c(&self) -> u32 {
        self.state.c
    }

    pub fn set_c(&mut self, value: u32) {
        self.state.c = value;
    }

    #[inline]
    pub fn c_active(&self) -> bool {
        self.state.c_active
    }

    pub fn set_c_active(&mut self, value: bool) {
        self.state.c_active = value;
    }

    #[inline]
    pub fn k(&self) -> u32 {
        self.state.k
    }

    pub fn set_k(&mut self, value: u32) {
        self.state.k = value;
    }

    #[inline]
    pub fn m(&self) -> &[u32; Constants::INDEX_REG_COUNT] {
        &self.state.m
    }

    #[inline]
    pub fn right_instruction(&self) -> bool {
        self.state.is_right_half
    }

    #[inline]
    pub fn effective_address(&self) -> u32 {
        self.state.effective_address
    }

    pub fn set_effective_address(&mut self, value: u32) {
        self.state.effective_address = value;
    }

    #[inline]
    pub fn intercept_count(&self) -> i32 {
        self.state.intercept_count
    }

    pub fn set_intercept_count(&mut self, value: i32) {
        self.state.intercept_count = value;
    }

    #[inline]
    pub fn intercept_address(&self) -> u32 {
        self.state.intercept_address
    }

    pub fn set_intercept_address(&mut self, value: u32) {
        self.state.intercept_address = value;
    }

    #[inline]
    pub fn get_m(&self, index: i32) -> u32 {
        self.state.get_m(index)
    }

    pub fn set_m(&mut self, index: i32, value: u32) {
        self.state.set_m(index, value);
    }

    pub fn set_a_value(&mut self, value: u64) {
        self.state.a = Word48::new(value & Word48::MASK48);
    }

    pub fn set_y_value(&mut self, value: u64) {
        self.state.y = Word48::new(value & Word48::MASK48);
    }

    pub fn intercept(&mut self, message: &str) -> bool {
        if self.state.intercept_count > 0
            && (message == "Arithmetic overflow" || message == "Division by zero")
        {
            self.state.intercept_count -= 1;
            self.state.k = Constants::normalize_address(self.state.intercept_address);
            self.state.is_right_half = false;
            self.state.c_active = false;
            self.state.c = 0;
            return true;
        }
        false
    }
}

impl<M: crate::arch::traits::IMemory> IRegisters for Processor<M> {
    fn a(&self) -> Word48 {
        self.state.a
    }

    fn set_a(&mut self, value: Word48) {
        self.state.a = value;
    }

    fn y(&self) -> Word48 {
        self.state.y
    }

    fn set_y(&mut self, value: Word48) {
        self.state.y = value;
    }

    fn r(&self) -> u32 {
        self.state.r()
    }

    fn set_r(&mut self, value: u32) {
        self.state.set_r(value);
    }
}

impl<M: crate::arch::traits::IMemory> IRegisterOps for Processor<M> {
    fn k(&self) -> u32 {
        self.state.k
    }

    fn set_k(&mut self, value: u32) {
        self.state.k = value;
    }

    fn intercept_count(&self) -> i32 {
        self.state.intercept_count
    }

    fn set_intercept_count(&mut self, value: i32) {
        self.state.intercept_count = value;
    }

    fn get_m(&self, index: i32) -> u32 {
        self.state.get_m(index)
    }

    fn set_m(&mut self, index: i32, value: u32) {
        self.state.set_m(index, value);
    }

    fn set_a_value(&mut self, value: u64) {
        Processor::set_a_value(self, value);
    }

    fn set_y_value(&mut self, value: u64) {
        Processor::set_y_value(self, value);
    }

    fn intercept(&mut self, message: &str) -> bool {
        Processor::intercept(self, message)
    }
}
