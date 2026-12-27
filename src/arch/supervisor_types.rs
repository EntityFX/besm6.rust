//! Supervisor snapshot record.

use crate::arch::flags::{ControlUnitStatus, SupervisorMode};

/// Snapshot of supervisor CPU state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupervisorSnapshot {
    pub status: ControlUnitStatus,
    pub mode: SupervisorMode,
    pub internal_interrupts: u64,
    pub special_registers: [u32; 16],
    pub arithmetic_stop_blocked: bool,
    pub panel_stop_enabled: bool,
    pub instruction_watch_active: bool,
    pub operand_watch_active: bool,
    pub instruction_watch_delay: i32,
}
