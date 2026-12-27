//! Composition root: supervisor CPU, 128K mapped memory, hardware timeline
//! and native supervisor I/O controller.

use std::cell::RefCell;
use std::rc::Rc;

use crate::arch::constants::Constants;
use crate::arch::flags::{ProcessorProfile, SupervisorMode};
use crate::arch::instruction::InstructionCodec;
use crate::arch::opcode::Opcode;
use crate::cpu::Processor;
use crate::devices::supervisor_io::FUNCTIONAL_TICK_NS;
use crate::devices::{SharedSupervisorIo, SupervisorIoController};
use crate::error::CoreError;
use crate::memory::MappedMemory;
use crate::timing::{HardwareInstant, HardwareTimeline};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunExitCode { Stopped, LimitExceeded, Error }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunResult {
    pub exit_code: RunExitCode,
    pub instructions: i64,
    pub final_k: u32,
    pub error: Option<String>,
}

pub struct HardcoreMachine {
    cpu: Processor<MappedMemory>,
    timeline: HardwareTimeline,
    io: Rc<RefCell<SupervisorIoController>>,
    halted: bool,
    instructions_executed: i64,
    instruction_cost_ns: u64,
}

impl HardcoreMachine {
    pub fn new_with_memory(memory: MappedMemory) -> Result<Self, CoreError> {
        let capacity = memory.size() as u32;
        let io = Rc::new(RefCell::new(SupervisorIoController::new(capacity)));
        let mut cpu = Processor::new(memory, ProcessorProfile::Supervisor)?;
        if let Some(supervisor) = cpu.supervisor_mut() {
            supervisor.set_io(Some(Box::new(SharedSupervisorIo::new(io.clone()))));
        }
        Ok(Self {
            cpu,
            timeline: HardwareTimeline::new(),
            io,
            halted: false,
            instructions_executed: 0,
            instruction_cost_ns: FUNCTIONAL_TICK_NS,
        })
    }

    pub fn create_native_os() -> Result<Self, CoreError> {
        let memory = MappedMemory::with_physical_words(128 * 1024)?;
        Self::new_with_memory(memory)
    }

    pub fn cpu(&self) -> &Processor<MappedMemory> { &self.cpu }
    pub fn cpu_mut(&mut self) -> &mut Processor<MappedMemory> { &mut self.cpu }
    pub fn memory(&self) -> &MappedMemory { self.cpu.memory() }
    pub fn memory_mut(&mut self) -> &mut MappedMemory { self.cpu.memory_mut() }
    pub fn io(&self) -> Rc<RefCell<SupervisorIoController>> { self.io.clone() }
    pub fn timeline(&self) -> &HardwareTimeline { &self.timeline }
    pub fn halted(&self) -> bool { self.halted }
    pub fn instructions_executed(&self) -> i64 { self.instructions_executed }
    pub fn profile(&self) -> ProcessorProfile { self.cpu.profile() }

    /// Modeled nanoseconds per executed instruction (reference: 250 ns).
    pub fn instruction_cost_ns(&self) -> u64 { self.instruction_cost_ns }

    /// Scale CPU speed while keeping peripheral/timer timing in reference
    /// nanoseconds. Factor 1 is the reference machine; >1 is overclock.
    pub fn set_overclock(&mut self, factor: u32) -> Result<(), CoreError> {
        if factor == 0 {
            return Err(CoreError::invalid_argument("Overclock factor must be positive."));
        }
        self.instruction_cost_ns = (FUNCTIONAL_TICK_NS / factor as u64).max(1);
        Ok(())
    }

    pub fn reset(&mut self) {
        self.halted = false;
        self.instructions_executed = 0;
        self.cpu.reset();
    }

    fn try_get_native_idle_target(&mut self) -> Option<(u32, u64)> {
        const DISPATCHER_IDLE_ADDRESS: u32 = 0x920;
        const DISPATCHER_IDLE_COUNTER: i32 = 13;
        if self.profile() != ProcessorProfile::Supervisor { return None; }
        let sup = self.cpu.supervisor()?;
        if sup.mode() == SupervisorMode::EXTRACODE
            && sup.arithmetic_stop_blocked()
            && !self.cpu.right_instruction()
            && !self.cpu.c_active()
            && self.cpu.k() == DISPATCHER_IDLE_ADDRESS
        {
            return Some((DISPATCHER_IDLE_ADDRESS, self.cpu.get_m(DISPATCHER_IDLE_COUNTER) as u64));
        }
        if self.cpu.right_instruction() { return None; }
        let pc = self.cpu.k();
        let word = self.cpu.memory_mut().fetch(pc).ok()?;
        let branch = InstructionCodec::decode_half((word >> 24) as u32);
        if branch.opcode != Opcode::U1A { return None; }
        let reg_value = self.cpu.get_m((branch.register & 0xF) as i32);
        let candidate = Constants::normalize_address(branch.address as u32 + reg_value);
        if pc != Constants::normalize_address(candidate + 2) { return None; }
        let w1 = self.cpu.memory_mut().fetch(candidate).ok()?;
        let w2 = self.cpu.memory_mut().fetch(Constants::normalize_address(candidate + 1)).ok()?;
        let a = InstructionCodec::decode_half((w1 >> 24) as u32);
        let b = InstructionCodec::decode_half(w1 as u32);
        let c = InstructionCodec::decode_half((w2 >> 24) as u32);
        let d = InstructionCodec::decode_half(w2 as u32);
        if a.opcode != Opcode::XTA || b.opcode != Opcode::ARX || c.opcode != Opcode::ATX || d.opcode != Opcode::AEX {
            return None;
        }
        if b.address != 0x1EF || a.address != c.address
            || (a.register | b.register | c.register | d.register) != 0 { return None; }
        Some((candidate, 0))
    }

    pub fn run(&mut self, instruction_limit: i64) -> RunResult {
        self.halted = false;
        loop {
            if instruction_limit > 0 && self.instructions_executed >= instruction_limit {
                return RunResult { exit_code: RunExitCode::LimitExceeded,
                    instructions: self.instructions_executed, final_k: self.cpu.k(), error: None };
            }
            let now = self.timeline.now().nanoseconds;
            self.io.borrow_mut().set_now(now);
            let cost = self.instruction_cost_ns;
            let idle_candidate = self.try_get_native_idle_target();
            let stop = match self.cpu.step() {
                Ok(stop) => stop,
                Err(err) => {
                    if let CoreError::Processor(pe) = &err {
                        if pe.message.is_empty() {
                            self.halted = true;
                            return RunResult { exit_code: RunExitCode::Stopped,
                                instructions: self.instructions_executed, final_k: self.cpu.k(), error: None };
                        }
                        if self.cpu.intercept(&pe.message) { continue; }
                    }
                    self.halted = true;
                    let message = match err {
                        CoreError::SupervisorHalt(e) => e.to_string(),
                        CoreError::HardwareCallback(e) => format!("HardwareCallbackException: {}", e.cause),
                        other => other.to_string(),
                    };
                    return RunResult { exit_code: RunExitCode::Error,
                        instructions: self.instructions_executed, final_k: self.cpu.k(), error: Some(message) };
                }
            };
            let io = self.io.clone();
            let dma = io.borrow_mut().apply_pending_dma(self.cpu.memory_mut());
            if let Err(err) = dma {
                self.halted = true;
                return RunResult { exit_code: RunExitCode::Error,
                    instructions: self.instructions_executed, final_k: self.cpu.k(), error: Some(err.to_string()) };
            }
            if let Some(err) = io.borrow_mut().take_error() {
                self.halted = true;
                return RunResult { exit_code: RunExitCode::Error,
                    instructions: self.instructions_executed, final_k: self.cpu.k(), error: Some(err) };
            }
            self.instructions_executed += 1;
            let idle = match idle_candidate {
                Some((target, counter)) => {
                    !self.cpu.right_instruction() && self.cpu.k() == target
                        && (target != 0x920 || self.cpu.get_m(13) as u64 == (counter + 1) & Constants::ADDR_MASK as u64)
                }
                None => false,
            };
            let target_time = if idle {
                if let Err(err) = io.borrow_mut().check_initial_setup(self.cpu.memory_mut()) {
                    self.halted = true;
                    return RunResult { exit_code: RunExitCode::Error,
                        instructions: self.instructions_executed, final_k: self.cpu.k(), error: Some(err.to_string()) };
                }
                let next = io.borrow().next_scheduled_nanoseconds();
                if let Some(next) = next {
                    if next > self.timeline.now().nanoseconds { next }
                    else { self.timeline.now().nanoseconds.saturating_add(cost) }
                } else { self.timeline.now().nanoseconds.saturating_add(cost) }
            } else { self.timeline.now().nanoseconds.saturating_add(cost) };
            let _ = self.timeline.advance_to(HardwareInstant::new(target_time));
            io.borrow_mut().dispatch_events_until(target_time);
            if let Some(err) = io.borrow_mut().take_error() {
                self.halted = true;
                return RunResult { exit_code: RunExitCode::Error,
                    instructions: self.instructions_executed, final_k: self.cpu.k(), error: Some(err) };
            }
            if stop {
                self.halted = true;
                return RunResult { exit_code: RunExitCode::Stopped,
                    instructions: self.instructions_executed, final_k: self.cpu.k(), error: None };
            }
        }
    }
}

