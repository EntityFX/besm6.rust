//! Error types shared by the emulator core.
//!
//! The C# implementation uses exceptions (`ProcessorException`,
//! `MemoryProtectionException`, `MemoryControlException`,
//! `SupervisorHaltException`).  The Rust port exposes them as regular values
//! inside [`CoreError`].

use std::fmt;

use crate::arch::memory_faults::{MemoryControlException, MemoryProtectionException};
use crate::timing::HardwareCallbackException;

/// CPU-level guest error (C# `ProcessorException`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessorException {
    pub message: String,
}

impl ProcessorException {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for ProcessorException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ProcessorException {}

/// Supervisor CPU stopped on an internal hardware signal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupervisorHaltException {
    pub signal: u64,
}

impl SupervisorHaltException {
    pub fn new(signal: u64) -> Self {
        Self { signal }
    }
}

impl fmt::Display for SupervisorHaltException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Supervisor CPU stopped on an internal hardware signal (signal {:#x}).", self.signal)
    }
}

impl std::error::Error for SupervisorHaltException {}

/// Unified error type returned by fallible core operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreError {
    Processor(ProcessorException),
    MemoryProtection(MemoryProtectionException),
    MemoryControl(MemoryControlException),
    SupervisorHalt(SupervisorHaltException),
    NotSupported(String),
    InvalidArgument(String),
    InvalidOperation(String),
    HardwareCallback(HardwareCallbackException),
}

impl CoreError {
    pub fn processor(message: impl Into<String>) -> Self {
        CoreError::Processor(ProcessorException::new(message))
    }

    pub fn invalid_argument(message: impl Into<String>) -> Self {
        CoreError::InvalidArgument(message.into())
    }

    pub fn not_supported(message: impl Into<String>) -> Self {
        CoreError::NotSupported(message.into())
    }

    pub fn invalid_operation(message: impl Into<String>) -> Self {
        CoreError::InvalidOperation(message.into())
    }

    pub fn is_processor_message(&self, expected: &str) -> bool {
        matches!(self, CoreError::Processor(e) if e.message == expected)
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CoreError::Processor(e) => write!(f, "{e}"),
            CoreError::MemoryProtection(e) => write!(f, "{e}"),
            CoreError::MemoryControl(e) => write!(f, "{e}"),
            CoreError::SupervisorHalt(e) => write!(f, "{e}"),
            CoreError::NotSupported(m) => write!(f, "{m}"),
            CoreError::InvalidArgument(m) => write!(f, "{m}"),
            CoreError::InvalidOperation(m) => write!(f, "{m}"),
            CoreError::HardwareCallback(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for CoreError {}

impl From<ProcessorException> for CoreError {
    fn from(value: ProcessorException) -> Self {
        CoreError::Processor(value)
    }
}

impl From<MemoryProtectionException> for CoreError {
    fn from(value: MemoryProtectionException) -> Self {
        CoreError::MemoryProtection(value)
    }
}

impl From<MemoryControlException> for CoreError {
    fn from(value: MemoryControlException) -> Self {
        CoreError::MemoryControl(value)
    }
}

impl From<SupervisorHaltException> for CoreError {
    fn from(value: SupervisorHaltException) -> Self {
        CoreError::SupervisorHalt(value)
    }
}

impl From<HardwareCallbackException> for CoreError {
    fn from(value: HardwareCallbackException) -> Self {
        CoreError::HardwareCallback(value)
    }
}

/// Convenience result alias.
pub type CoreResult<T> = Result<T, CoreError>;
