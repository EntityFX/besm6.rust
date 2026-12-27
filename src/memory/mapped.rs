//! Mapped BESM-6 memory: 32K flat legacy mode and 128K supervisor mode
//! with RP/RZ registers, protection, panel registers and parity faults.

use crate::arch::constants::Constants;
use crate::arch::flags::ControlUnitStatus;
use crate::arch::memory_faults::{
    MemoryAccessKind, MemoryAddressKind, MemoryControlException, MemoryFault, MemoryFaultSource,
    MemoryProtectionException, MemoryRequestAddress, ResolvedMemoryAddress,
};
use crate::arch::memory_word50::MemoryWord50;
use crate::arch::traits::{IMappedSupervisorMemory, IMemory, ISupervisorMemory};
use crate::arch::word48::Word48;
use crate::error::CoreError;
use crate::memory::physical::PhysicalMemory;

const ADDRESS_MASK: u32 = 0x7FFF;
const ASSIGNMENT_GROUP_COUNT: u32 = 8;
const PROTECTION_GROUP_COUNT: u32 = 4;
const OPERAND_BUFFER_COUNT: usize = 8;

/// Mapped memory of the BESM-6.
pub struct MappedMemory {
    legacy_flat: bool,
    panel: [MemoryWord50; 8],
    operand_buffers: [MemoryWord50; OPERAND_BUFFER_COUNT],
    physical_pages: [u32; Self::MATHEMATICAL_PAGE_COUNT],
    operand_protection_mask: u32,
    last_fault: Option<MemoryFault>,

    pub physical_memory: PhysicalMemory,
    pub supervisor: bool,
    pub assignment_blocked: bool,
    pub protection_blocked: bool,
    pub invert_left_store_control: bool,
    pub invert_right_store_control: bool,
    pub instruction_right_half: bool,
}

impl MappedMemory {
    pub const PAGE_SIZE: usize = 1024;
    pub const MATHEMATICAL_PAGE_COUNT: usize = 32;

    /// Legacy flat 32K memory used by the Dubna profile.
    pub fn new() -> Self {
        Self::create(Constants::WORD_COUNT as usize, true).expect("valid default memory")
    }

    /// Supervisor/mapped memory with the given physical capacity (>= 32K).
    pub fn with_physical_words(physical_words: usize) -> Result<Self, CoreError> {
        Self::create(physical_words, false)
    }

    fn create(physical_words: usize, legacy_flat: bool) -> Result<Self, CoreError> {
        if physical_words < Constants::WORD_COUNT as usize {
            return Err(CoreError::invalid_argument(
                "Physical memory must be at least 32K words.",
            ));
        }
        let mut physical_memory = PhysicalMemory::new(physical_words)?;
        let zero = MemoryWord50::form(Word48::ZERO, false, false);
        for address in 0..physical_memory.capacity_words() {
            let _ = physical_memory.write_raw(address, zero);
        }
        let mut panel = [MemoryWord50::default(); 8];
        for item in panel.iter_mut().skip(1) {
            *item = zero;
        }
        let mut physical_pages = [0u32; Self::MATHEMATICAL_PAGE_COUNT];
        if legacy_flat {
            for (page, value) in physical_pages.iter_mut().enumerate() {
                *value = page as u32;
            }
        }
        Ok(Self {
            legacy_flat,
            panel,
            operand_buffers: [MemoryWord50::default(); OPERAND_BUFFER_COUNT],
            physical_pages,
            operand_protection_mask: 0,
            last_fault: None,
            physical_memory,
            supervisor: true,
            assignment_blocked: true,
            protection_blocked: true,
            invert_left_store_control: false,
            invert_right_store_control: false,
            instruction_right_half: false,
        })
    }

    pub fn size(&self) -> usize {
        self.physical_memory.capacity_words() as usize
    }

    pub fn physical_page_count(&self) -> u32 {
        self.physical_memory.capacity_words() / Self::PAGE_SIZE as u32
    }

    pub fn operand_protection_mask(&self) -> u32 {
        self.operand_protection_mask
    }

    pub fn last_fault(&self) -> Option<MemoryFault> {
        self.last_fault
    }

    pub fn apply_control_status(&mut self, status: ControlUnitStatus) {
        self.assignment_blocked = status.assignment_blocked();
        self.protection_blocked = status.protection_blocked();
    }

    pub fn reset_assignment_and_protection(&mut self) {
        self.physical_pages = [0; Self::MATHEMATICAL_PAGE_COUNT];
        self.operand_protection_mask = 0;
        self.supervisor = true;
        self.assignment_blocked = true;
        self.protection_blocked = true;
        self.invert_left_store_control = false;
        self.invert_right_store_control = false;
        self.instruction_right_half = false;
        self.last_fault = None;
    }

    pub fn read_operand_buffer_register(
        &self,
        register: usize,
    ) -> Result<MemoryWord50, CoreError> {
        validate_operand_buffer(register)?;
        Ok(self.operand_buffers[register])
    }

    pub fn write_operand_buffer_register(
        &mut self,
        register: usize,
        value: Word48,
    ) -> Result<(), CoreError> {
        validate_operand_buffer(register)?;
        self.operand_buffers[register] =
            MemoryWord50::form(value, self.invert_left_store_control, self.invert_right_store_control);
        Ok(())
    }

    pub fn validate_import_assignment_group(
        &self,
        group: u32,
        accumulator: Word48,
    ) -> Result<(), CoreError> {
        if group >= ASSIGNMENT_GROUP_COUNT {
            return Err(CoreError::invalid_argument(
                "Assignment group must be in range 0-7.",
            ));
        }
        if self.physical_page_count() <= Self::MATHEMATICAL_PAGE_COUNT as u32
            && (accumulator.value() & 0xF0000000) != 0
        {
            return Err(CoreError::invalid_argument(
                "64K assignment is unsupported by 32K memory.",
            ));
        }
        Ok(())
    }

    pub fn import_assignment_group(
        &mut self,
        group: u32,
        accumulator: Word48,
    ) -> Result<(), CoreError> {
        self.validate_import_assignment_group(group, accumulator)?;
        let mut pages = [0u32; 4];
        for (field, slot) in pages.iter_mut().enumerate() {
            let mut page = ((accumulator.value() >> (field * 5)) & 31) as u32;
            if self.physical_page_count() > Self::MATHEMATICAL_PAGE_COUNT as u32 {
                for bit in 5..10 {
                    let shift = 28 + (bit - 5) * 4 + field;
                    page |= (((accumulator.value() >> shift) & 1) as u32) << bit;
                }
                page &= self.physical_page_count() - 1;
            }
            *slot = page;
        }
        let first = (group * 4) as usize;
        for field in 0..4 {
            self.physical_pages[first + field] = pages[field];
        }
        Ok(())
    }

    pub fn import_protection_group(
        &mut self,
        group: u32,
        accumulator: Word48,
    ) -> Result<(), CoreError> {
        if group >= PROTECTION_GROUP_COUNT {
            return Err(CoreError::invalid_argument(
                "Protection group must be in range 0-3.",
            ));
        }
        let shift = group * 8;
        let bits = ((accumulator.value() >> 20) & 255) as u32;
        self.operand_protection_mask =
            (self.operand_protection_mask & !(255u32 << shift)) | (bits << shift);
        Ok(())
    }

    pub fn guest_assignment_changing(&mut self) {}

    pub fn get_physical_page(&self, mathematical_page: u32) -> Result<u32, CoreError> {
        validate_mathematical_page(mathematical_page)?;
        Ok(self.physical_pages[mathematical_page as usize])
    }

    pub fn set_physical_page(
        &mut self,
        mathematical_page: u32,
        physical_page: u32,
    ) -> Result<(), CoreError> {
        validate_mathematical_page(mathematical_page)?;
        if physical_page >= self.physical_page_count() {
            return Err(CoreError::invalid_argument(
                "Physical page is outside memory.",
            ));
        }
        self.physical_pages[mathematical_page as usize] = physical_page;
        Ok(())
    }

    pub fn resolve_instruction(
        &self,
        address: u32,
        supervisor: bool,
        right_half: bool,
    ) -> Result<ResolvedMemoryAddress, CoreError> {
        validate_address(address)?;
        if supervisor {
            return Ok(resolve_direct(address));
        }
        let physical_page = self.physical_pages[(address >> 10) as usize];
        if physical_page == 0 {
            return Err(CoreError::MemoryProtection(MemoryProtectionException::new(
                address,
                if right_half {
                    MemoryAccessKind::InstructionRight
                } else {
                    MemoryAccessKind::InstructionLeft
                },
            )));
        }
        Ok(physical(physical_page * Self::PAGE_SIZE as u32 + address % Self::PAGE_SIZE as u32))
    }

    pub fn resolve_operand(
        &self,
        address: u32,
        write: bool,
        assignment_blocked: bool,
        protection_blocked: bool,
        supervisor: bool,
    ) -> Result<ResolvedMemoryAddress, CoreError> {
        validate_address(address)?;
        if address == 0 {
            return Ok(ResolvedMemoryAddress::new(
                MemoryAddressKind::ZeroOperand,
                0,
            ));
        }
        let panel_exemption = supervisor && assignment_blocked && address <= 7;
        if !protection_blocked
            && !panel_exemption
            && (self.operand_protection_mask & (1u32 << (address >> 10))) != 0
        {
            return Err(CoreError::MemoryProtection(MemoryProtectionException::new(
                address,
                if write {
                    MemoryAccessKind::OperandWrite
                } else {
                    MemoryAccessKind::OperandRead
                },
            )));
        }
        if assignment_blocked {
            Ok(resolve_direct(address))
        } else {
            Ok(physical(
                self.physical_pages[(address >> 10) as usize] * Self::PAGE_SIZE as u32
                    + address % Self::PAGE_SIZE as u32,
            ))
        }
    }

    pub fn get_panel(&self, address: u32) -> Result<MemoryWord50, CoreError> {
        validate_panel(address)?;
        Ok(self.panel[address as usize])
    }

    pub fn set_panel(&mut self, address: u32, word: MemoryWord50) -> Result<(), CoreError> {
        validate_panel(address)?;
        self.panel[address as usize] = word;
        Ok(())
    }

    pub fn fetch_instruction(
        &mut self,
        address: u32,
        right_half: bool,
    ) -> Result<Word48, CoreError> {
        if self.legacy_flat {
            let address = address & ADDRESS_MASK;
            if address == 0 {
                return Err(CoreError::processor("Jump to zero"));
            }
            return Ok(self.physical_memory.read_raw(address)?.data());
        }

        let request = MemoryRequestAddress::new(address, self.supervisor)?;
        let access = if right_half {
            MemoryAccessKind::InstructionRight
        } else {
            MemoryAccessKind::InstructionLeft
        };
        let resolved = match self.resolve_instruction(address, self.supervisor, right_half) {
            Ok(value) => value,
            Err(CoreError::MemoryProtection(error)) => {
                self.last_fault = Some(MemoryFault {
                    request,
                    access,
                    source: MemoryFaultSource::Protection,
                    physical_address: None,
                });
                return Err(CoreError::MemoryProtection(error));
            }
            Err(other) => return Err(other),
        };
        let panel = resolved.kind == MemoryAddressKind::PanelRegister;
        let word = if panel {
            self.panel[address as usize]
        } else {
            self.physical_memory.read_raw(resolved.address)?
        };
        if !word.has_valid_instruction_control(right_half) {
            self.last_fault = Some(MemoryFault {
                request,
                access,
                source: if panel {
                    MemoryFaultSource::Panel
                } else {
                    MemoryFaultSource::PhysicalMemory
                },
                physical_address: Some(resolved.address),
            });
            return Err(CoreError::MemoryControl(MemoryControlException::new(
                resolved.address,
                access,
            )));
        }
        Ok(word.data())
    }

    pub fn read(&mut self, address: u32) -> Result<Word48, CoreError> {
        if self.legacy_flat {
            let address = address & ADDRESS_MASK;
            let legacy = self.physical_memory.read_raw(address)?;
            if !legacy.has_valid_operand_control() {
                return Err(CoreError::processor("Memory operand control error"));
            }
            return Ok(legacy.data());
        }
        self.read_operand_core(address & ADDRESS_MASK)
    }

    pub fn read_operand(&mut self, address: u32) -> Result<Word48, CoreError> {
        self.read(address)
    }

    pub fn write(&mut self, address: u32, word: Word48) -> Result<(), CoreError> {
        if self.legacy_flat {
            let address = address & ADDRESS_MASK;
            let raw = MemoryWord50::form(
                word,
                self.invert_left_store_control,
                self.invert_right_store_control,
            );
            self.physical_memory.write_raw(address, raw)?;
            return Ok(());
        }
        let address = address & ADDRESS_MASK;
        if address == 0 {
            let raw = MemoryWord50::form(
                word,
                self.invert_left_store_control,
                self.invert_right_store_control,
            );
            self.physical_memory.write_raw(0, raw)?;
            return Ok(());
        }
        self.write_operand_core(address, word)
    }

    pub fn write_operand(&mut self, address: u32, word: Word48) -> Result<(), CoreError> {
        if self.legacy_flat {
            return self.write(address, word);
        }
        self.write_operand_core(address & ADDRESS_MASK, word)
    }

    pub fn fetch(&mut self, address: u32) -> Result<u64, CoreError> {
        if self.legacy_flat {
            let address = address & ADDRESS_MASK;
            if address == 0 {
                return Err(CoreError::processor("Jump to zero"));
            }
            return Ok(self.physical_memory.read_raw(address)?.data().value());
        }
        let address = address & ADDRESS_MASK;
        if address == 0 {
            return Err(CoreError::processor("Jump to zero"));
        }
        let right = self.instruction_right_half;
        Ok(self.fetch_instruction(address, right)?.value())
    }

    /// Store a formatted command word (used by loaders/tests).
    pub fn store_command(&mut self, address: u32, word: Word48) -> Result<(), CoreError> {
        let address = address & ADDRESS_MASK;
        if self.legacy_flat {
            self.physical_memory
                .write_raw(address, MemoryWord50::form(word, false, false))?;
            return Ok(());
        }
        let request = MemoryRequestAddress::new(address, self.assignment_blocked)?;
        let resolved = match self.resolve_operand(
            address,
            true,
            self.assignment_blocked,
            self.protection_blocked,
            self.supervisor,
        ) {
            Ok(value) => value,
            Err(CoreError::MemoryProtection(error)) => {
                self.last_fault = Some(MemoryFault {
                    request,
                    access: MemoryAccessKind::OperandWrite,
                    source: MemoryFaultSource::Protection,
                    physical_address: None,
                });
                return Err(CoreError::MemoryProtection(error));
            }
            Err(other) => return Err(other),
        };
        if resolved.kind != MemoryAddressKind::PhysicalMemory {
            return Ok(());
        }
        self.physical_memory
            .write_raw(resolved.address, MemoryWord50::form(word, false, false))?;
        Ok(())
    }

    fn read_operand_core(&mut self, address: u32) -> Result<Word48, CoreError> {
        if env_flag("BESM6_TRACE_SYS")
            && ((0x28..=0x2F).contains(&address) || (0x30..=0x37).contains(&address))
        {
            let value = self.physical_memory.read_raw(address)?.data().value();
            eprintln!("[sysread] A={address:X} V={value:X}");
        }
        let request = MemoryRequestAddress::new(address, self.assignment_blocked)?;
        let resolved = match self.resolve_operand(
            address,
            false,
            self.assignment_blocked,
            self.protection_blocked,
            self.supervisor,
        ) {
            Ok(value) => value,
            Err(CoreError::MemoryProtection(error)) => {
                self.last_fault = Some(MemoryFault {
                    request,
                    access: MemoryAccessKind::OperandRead,
                    source: MemoryFaultSource::Protection,
                    physical_address: None,
                });
                return Err(CoreError::MemoryProtection(error));
            }
            Err(other) => return Err(other),
        };
        match resolved.kind {
            MemoryAddressKind::ZeroOperand => Ok(Word48::ZERO),
            MemoryAddressKind::PanelRegister => {
                self.check_operand(request, self.panel[address as usize], address, MemoryFaultSource::Panel)
            }
            MemoryAddressKind::PhysicalMemory => {
                let word = self.physical_memory.read_raw(resolved.address)?;
                self.check_operand(
                    request,
                    word,
                    resolved.address,
                    MemoryFaultSource::PhysicalMemory,
                )
            }
        }
    }

    fn check_operand(
        &mut self,
        request: MemoryRequestAddress,
        word: MemoryWord50,
        physical: u32,
        source: MemoryFaultSource,
    ) -> Result<Word48, CoreError> {
        if !word.has_valid_operand_control() {
            self.last_fault = Some(MemoryFault {
                request,
                access: MemoryAccessKind::OperandRead,
                source,
                physical_address: Some(physical),
            });
            return Err(CoreError::MemoryControl(MemoryControlException::new(
                physical,
                MemoryAccessKind::OperandRead,
            )));
        }
        Ok(word.data())
    }

    fn write_operand_core(&mut self, address: u32, word: Word48) -> Result<(), CoreError> {
        let request = MemoryRequestAddress::new(address, self.assignment_blocked)?;
        let resolved = match self.resolve_operand(
            address,
            true,
            self.assignment_blocked,
            self.protection_blocked,
            self.supervisor,
        ) {
            Ok(value) => value,
            Err(CoreError::MemoryProtection(error)) => {
                self.last_fault = Some(MemoryFault {
                    request,
                    access: MemoryAccessKind::OperandWrite,
                    source: MemoryFaultSource::Protection,
                    physical_address: None,
                });
                return Err(CoreError::MemoryProtection(error));
            }
            Err(other) => return Err(other),
        };
        if resolved.kind == MemoryAddressKind::ZeroOperand {
            return Ok(());
        }
        if resolved.kind == MemoryAddressKind::PanelRegister {
            return Ok(());
        }
        let raw = MemoryWord50::form(
            word,
            self.invert_left_store_control,
            self.invert_right_store_control,
        );
        self.physical_memory.write_raw(resolved.address, raw)?;
        Ok(())
    }
}

impl Default for MappedMemory {
    fn default() -> Self {
        Self::new()
    }
}

fn env_flag(name: &str) -> bool {
    std::env::var_os(name).is_some()
}

fn physical(address: u32) -> ResolvedMemoryAddress {
    ResolvedMemoryAddress::new(MemoryAddressKind::PhysicalMemory, address)
}

fn resolve_direct(address: u32) -> ResolvedMemoryAddress {
    if (1..=7).contains(&address) {
        ResolvedMemoryAddress::new(MemoryAddressKind::PanelRegister, address)
    } else {
        physical(address)
    }
}

fn validate_operand_buffer(register: usize) -> Result<(), CoreError> {
    if register >= OPERAND_BUFFER_COUNT {
        return Err(CoreError::invalid_argument(
            "Operand buffer register must be in range 0-7.",
        ));
    }
    Ok(())
}

fn validate_panel(address: u32) -> Result<(), CoreError> {
    if !(1..=7).contains(&address) {
        return Err(CoreError::invalid_argument(
            "Panel register address must be in range 1-7.",
        ));
    }
    Ok(())
}

fn validate_mathematical_page(page: u32) -> Result<(), CoreError> {
    if page >= MappedMemory::MATHEMATICAL_PAGE_COUNT as u32 {
        return Err(CoreError::invalid_argument(
            "Mathematical page must be in range 0-31.",
        ));
    }
    Ok(())
}

fn validate_address(address: u32) -> Result<(), CoreError> {
    if address >= Constants::WORD_COUNT {
        return Err(CoreError::invalid_argument(
            "Mathematical address is outside 32K.",
        ));
    }
    Ok(())
}

impl IMemory for MappedMemory {
    fn size(&self) -> usize {
        MappedMemory::size(self)
    }

    fn read(&mut self, address: u32) -> Result<Word48, CoreError> {
        MappedMemory::read(self, address)
    }

    fn write(&mut self, address: u32, word: Word48) -> Result<(), CoreError> {
        MappedMemory::write(self, address, word)
    }

    fn fetch(&mut self, address: u32) -> Result<u64, CoreError> {
        MappedMemory::fetch(self, address)
    }

    fn as_supervisor_memory(&mut self) -> Option<&mut dyn ISupervisorMemory> {
        Some(self)
    }

    fn as_mapped_supervisor_memory(&mut self) -> Option<&mut dyn IMappedSupervisorMemory> {
        Some(self)
    }
}

impl ISupervisorMemory for MappedMemory {
    fn supervisor(&self) -> bool {
        self.supervisor
    }

    fn set_supervisor(&mut self, value: bool) {
        self.supervisor = value;
    }

    fn assignment_blocked(&self) -> bool {
        self.assignment_blocked
    }

    fn set_assignment_blocked(&mut self, value: bool) {
        self.assignment_blocked = value;
    }

    fn protection_blocked(&self) -> bool {
        self.protection_blocked
    }

    fn set_protection_blocked(&mut self, value: bool) {
        self.protection_blocked = value;
    }

    fn invert_left_store_control(&self) -> bool {
        self.invert_left_store_control
    }

    fn set_invert_left_store_control(&mut self, value: bool) {
        self.invert_left_store_control = value;
    }

    fn invert_right_store_control(&self) -> bool {
        self.invert_right_store_control
    }

    fn set_invert_right_store_control(&mut self, value: bool) {
        self.invert_right_store_control = value;
    }

    fn operand_protection_mask(&self) -> u32 {
        self.operand_protection_mask
    }

    fn apply_control_status(&mut self, status: ControlUnitStatus) {
        MappedMemory::apply_control_status(self, status);
    }

    fn read_operand_buffer_register(
        &self,
        register: usize,
    ) -> Result<MemoryWord50, CoreError> {
        MappedMemory::read_operand_buffer_register(self, register)
    }

    fn write_operand_buffer_register(
        &mut self,
        register: usize,
        value: Word48,
    ) -> Result<(), CoreError> {
        MappedMemory::write_operand_buffer_register(self, register, value)
    }

    fn validate_import_assignment_group(
        &self,
        group: u32,
        accumulator: Word48,
    ) -> Result<(), CoreError> {
        MappedMemory::validate_import_assignment_group(self, group, accumulator)
    }

    fn import_assignment_group(
        &mut self,
        group: u32,
        accumulator: Word48,
    ) -> Result<(), CoreError> {
        MappedMemory::import_assignment_group(self, group, accumulator)
    }

    fn import_protection_group(
        &mut self,
        group: u32,
        accumulator: Word48,
    ) -> Result<(), CoreError> {
        MappedMemory::import_protection_group(self, group, accumulator)
    }

    fn guest_assignment_changing(&mut self) {
        MappedMemory::guest_assignment_changing(self)
    }
}

impl IMappedSupervisorMemory for MappedMemory {
    fn instruction_right_half(&self) -> bool {
        self.instruction_right_half
    }

    fn set_instruction_right_half(&mut self, value: bool) {
        self.instruction_right_half = value;
    }

    fn reset_assignment_and_protection(&mut self) {
        MappedMemory::reset_assignment_and_protection(self);
    }

    fn fetch_instruction(
        &mut self,
        address: u32,
        right_half: bool,
    ) -> Result<Word48, CoreError> {
        MappedMemory::fetch_instruction(self, address, right_half)
    }

    fn read_operand(&mut self, address: u32) -> Result<Word48, CoreError> {
        MappedMemory::read_operand(self, address)
    }

    fn write_operand(&mut self, address: u32, word: Word48) -> Result<(), CoreError> {
        MappedMemory::write_operand(self, address, word)
    }
}
