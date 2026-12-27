//! Mode/control flags, PSW (M17), and processor profile.

use std::fmt;
use std::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign};

use crate::error::CoreError;

/// R register control bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct RFlags(pub u8);

impl RFlags {
    pub const NORM_DISABLE: RFlags = RFlags(0b000001);
    pub const ROUND_DISABLE: RFlags = RFlags(0b000010);
    pub const LOG: RFlags = RFlags(0b000100);
    pub const MULT: RFlags = RFlags(0b001000);
    pub const ADD: RFlags = RFlags(0b010000);
    pub const OVF_DISABLE: RFlags = RFlags(0b100000);
    pub const MODE: RFlags = RFlags(0b011100);
}

impl BitOr for RFlags {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        RFlags(self.0 | rhs.0)
    }
}

impl BitAnd for RFlags {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        RFlags(self.0 & rhs.0)
    }
}

/// Processor profiles: legacy Dubna ALU-only vs supervisor-capable CPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ProcessorProfile {
    #[default]
    Dubna,
    Supervisor,
}

/// Flags of the control unit status register M17 (PSW).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ControlUnitFlags(pub u32);

impl ControlUnitFlags {
    pub const NONE: ControlUnitFlags = ControlUnitFlags(0);
    pub const ASSIGNMENT_BLOCKED: ControlUnitFlags = ControlUnitFlags(0x001);
    pub const PROTECTION_BLOCKED: ControlUnitFlags = ControlUnitFlags(0x002);
    pub const STOP_ON_INTERNAL_INTERRUPT: ControlUnitFlags = ControlUnitFlags(0x004);
    pub const STOP_ON_CONTROL_INTERRUPT: ControlUnitFlags = ControlUnitFlags(0x008);
    pub const MATCH_WRITE_ADDRESS: ControlUnitFlags = ControlUnitFlags(0x010);
    pub const EXTERNAL_INTERRUPTS_BLOCKED: ControlUnitFlags = ControlUnitFlags(0x400);
    pub const AUTOMATIC_B: ControlUnitFlags = ControlUnitFlags(0x800);
}

impl BitOr for ControlUnitFlags {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        ControlUnitFlags(self.0 | rhs.0)
    }
}

impl BitOrAssign for ControlUnitFlags {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl BitAnd for ControlUnitFlags {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        ControlUnitFlags(self.0 & rhs.0)
    }
}

impl BitAndAssign for ControlUnitFlags {
    fn bitand_assign(&mut self, rhs: Self) {
        self.0 &= rhs.0;
    }
}

/// Control unit status register M17 (PSW) per TO-8 section 7.7.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ControlUnitStatus {
    flags: ControlUnitFlags,
}

impl ControlUnitStatus {
    pub const REGISTER_NUMBER: u32 = 17;
    pub const KNOWN_MASK: u32 = 0xC1F;
    pub const ADDRESS_CONTROL_MASK: u32 = 0x403;

    pub fn new(flags: ControlUnitFlags) -> Result<Self, CoreError> {
        if (flags.0 & !Self::KNOWN_MASK) != 0 {
            return Err(CoreError::invalid_argument(
                "Unknown host control flag; not a guest hardware fault.",
            ));
        }
        Ok(Self { flags })
    }

    pub const fn from_known_flags(flags: ControlUnitFlags) -> Self {
        Self {
            flags: ControlUnitFlags(flags.0 & Self::KNOWN_MASK),
        }
    }

    #[inline]
    pub const fn flags(self) -> ControlUnitFlags {
        self.flags
    }

    #[inline]
    pub const fn encoded_controls(self) -> u32 {
        self.flags.0
    }

    #[inline]
    pub const fn assignment_blocked(self) -> bool {
        (self.flags.0 & ControlUnitFlags::ASSIGNMENT_BLOCKED.0) != 0
    }

    #[inline]
    pub const fn protection_blocked(self) -> bool {
        (self.flags.0 & ControlUnitFlags::PROTECTION_BLOCKED.0) != 0
    }

    /// PA/SA in register 00: replace address controls with `address`.
    pub fn with_supervisor_address_controls(self, address: u32) -> Result<Self, CoreError> {
        if address > 0x7FFF {
            return Err(CoreError::invalid_argument(
                "Supervisor address control must be 15-bit.",
            ));
        }
        let bits = (self.encoded_controls() & !Self::ADDRESS_CONTROL_MASK)
            | (address & Self::ADDRESS_CONTROL_MASK);
        Ok(Self::from_known_flags(ControlUnitFlags(bits)))
    }
}

/// Supervisor mode / active interrupt arbitration state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct SupervisorMode(pub u32);

impl SupervisorMode {
    pub const MATHEMATICAL: SupervisorMode = SupervisorMode(0);
    pub const EXTRACODE: SupervisorMode = SupervisorMode(1);
    pub const INTERRUPT: SupervisorMode = SupervisorMode(2);

    #[inline]
    pub const fn bits(self) -> u32 {
        self.0
    }

    #[inline]
    pub const fn is_supervisor(self) -> bool {
        self.0 != 0
    }
}

impl BitOr for SupervisorMode {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        SupervisorMode(self.0 | rhs.0)
    }
}

impl fmt::Display for SupervisorMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            0 => f.write_str("Mathematical"),
            1 => f.write_str("Extracode"),
            2 => f.write_str("Interrupt"),
            3 => f.write_str("Extracode, Interrupt"),
            other => write!(f, "{other}"),
        }
    }
}
