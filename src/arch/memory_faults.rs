//! Memory fault descriptors and exception types (TO-8 4.19-4.28).

use std::fmt;

use crate::arch::constants::Constants;
use crate::error::CoreError;

/// Kind of memory access that may fault.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MemoryAccessKind {
    InstructionLeft,
    InstructionRight,
    OperandRead,
    OperandWrite,
}

impl fmt::Display for MemoryAccessKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            MemoryAccessKind::InstructionLeft => "InstructionLeft",
            MemoryAccessKind::InstructionRight => "InstructionRight",
            MemoryAccessKind::OperandRead => "OperandRead",
            MemoryAccessKind::OperandWrite => "OperandWrite",
        })
    }
}

/// 15-bit mathematical address plus a "physical" bit in bit 15.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MemoryRequestAddress {
    address: u32,
    is_physical: bool,
}

impl MemoryRequestAddress {
    pub fn new(address: u32, is_physical: bool) -> Result<Self, CoreError> {
        if address >= Constants::WORD_COUNT {
            return Err(CoreError::invalid_argument(format!(
                "Memory request address {address:#x} is outside 32K."
            )));
        }
        Ok(Self {
            address,
            is_physical,
        })
    }

    #[inline]
    pub const fn address(self) -> u32 {
        self.address
    }

    #[inline]
    pub const fn is_physical(self) -> bool {
        self.is_physical
    }

    #[inline]
    pub const fn encoded_value(self) -> u32 {
        self.address | if self.is_physical { 0x8000 } else { 0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MemoryAddressKind {
    PhysicalMemory,
    ZeroOperand,
    PanelRegister,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ResolvedMemoryAddress {
    pub kind: MemoryAddressKind,
    pub address: u32,
}

impl ResolvedMemoryAddress {
    pub const fn new(kind: MemoryAddressKind, address: u32) -> Self {
        Self { kind, address }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MemoryFaultSource {
    Protection,
    OperandBuffer,
    InstructionBuffer,
    PhysicalMemory,
    Panel,
}

/// Full description of a memory fault latched in `LastFault`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryFault {
    pub request: MemoryRequestAddress,
    pub access: MemoryAccessKind,
    pub source: MemoryFaultSource,
    pub physical_address: Option<u32>,
}

/// Memory control (parity) failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryControlException {
    pub physical_address: u32,
    pub access_kind: MemoryAccessKind,
}

impl MemoryControlException {
    pub fn new(physical_address: u32, access_kind: MemoryAccessKind) -> Self {
        Self {
            physical_address,
            access_kind,
        }
    }
}

impl fmt::Display for MemoryControlException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Memory control failure at physical address {}, access {}",
            self.physical_address, self.access_kind
        )
    }
}

impl std::error::Error for MemoryControlException {}

/// Memory protection (RP/RZ) failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryProtectionException {
    pub mathematical_address: u32,
    pub access_kind: MemoryAccessKind,
}

impl MemoryProtectionException {
    pub fn new(mathematical_address: u32, access_kind: MemoryAccessKind) -> Self {
        Self {
            mathematical_address,
            access_kind,
        }
    }

    pub const fn mathematical_page(&self) -> u32 {
        self.mathematical_address >> 10
    }
}

impl fmt::Display for MemoryProtectionException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Memory protection at mathematical address {}, access {}",
            self.mathematical_address, self.access_kind
        )
    }
}

impl std::error::Error for MemoryProtectionException {}
