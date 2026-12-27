//! Minimal BESM-6 "Hardcore" emulator core (Rust port of the C# core).
//!
//! The crate contains architecture types (48/50-bit words, instruction codec,
//! flags, faults), the ALU, CPU/supervisor state, instruction execution,
//! mapped memory, and the deterministic hardware timeline.  Device models,
//! program loading and the OS boot session are intentionally out of scope for
//! this crate.

pub mod arch;
pub mod arith;
pub mod cpu;
pub mod error;
pub mod exec;
pub mod memory;
pub mod timing;

pub use arch::*;
pub use arith::{Alu, ProcessorBitOperations};
pub use cpu::{Processor, ProcessorState, SupervisorControl};
pub use error::{
    CoreError, CoreResult, ProcessorException, SupervisorHaltException,
};
pub use exec::execute_step;
pub use memory::{MappedMemory, PhysicalMemory};
pub use timing::{
    Besm6Timing, HardwareCallbackException, HardwareDuration, HardwareEventToken,
    HardwareInstant, HardwareTimeline,
};
