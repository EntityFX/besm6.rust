//! BESM-6 operator console (Пульт): switches ТР1–ТР7 and program 9.

use crate::arch::memory_word50::MemoryWord50;
use crate::arch::word48::Word48;
use crate::error::CoreError;
use crate::memory::MappedMemory;

pub struct Pult { switches: [u64; 7], program: i32 }

impl Pult {
    pub const BOOT_SWITCH_DEFAULTS: [u64; 7] = [
        0x4000008000F4, 0x7D8000000001, 0, 0x00FFFFFF,
        0x01000000, 0xF0FFFF000070, 0x2C0060000,
    ];
    pub const DRUM25_SWITCH_DEFAULTS: [u64; 7] = [
        0x4000008000F4, 0x1D8000000001, 0, 0x00FFFFFF,
        0x01000000, 0xF0FFFF000070, 0x00000000C0060280,
    ];
    pub const CANONICAL_DRUM0_KUS: u64 = 0x000000060000;
    pub const EXPERIMENTAL_DRUM25_KUS: u64 = 0x000000060280;
    pub const PROGRAM9: [u64; 7] = [
        0x00000000007E, 0x1A7FE1008007, 0x01B0022A6000, 0x0200002F8003,
        0x00B0061F8002, 0x0D80010C0005, 0x000000001004,
    ];

    pub fn new() -> Self { Self { switches: Self::BOOT_SWITCH_DEFAULTS, program: 0 } }
    pub fn program(&self) -> i32 { self.program }

    pub fn get_switch(&self, number: i32) -> Result<u64, CoreError> {
        validate_switch(number)?;
        Ok(self.switches[(number - 1) as usize])
    }

    pub fn set_switch(&mut self, memory: &mut MappedMemory, number: i32, value: u64) -> Result<(), CoreError> {
        validate_switch(number)?;
        let value = value & Word48::MASK48;
        self.switches[(number - 1) as usize] = value;
        if self.program == 0 {
            memory.set_panel(number as u32, MemoryWord50::form(Word48::new(value), false, false))?;
        } else if number == 7 {
            memory.set_panel(7, MemoryWord50::form(Word48::new(value), false, false))?;
        }
        Ok(())
    }

    fn apply_switches(&self, memory: &mut MappedMemory) -> Result<(), CoreError> {
        for number in 1..=7u32 {
            memory.set_panel(number, MemoryWord50::form(Word48::new(self.switches[(number - 1) as usize]), false, false))?;
        }
        Ok(())
    }

    pub fn load_boot_switch_defaults(&mut self, memory: &mut MappedMemory) -> Result<(), CoreError> {
        self.switches = Self::BOOT_SWITCH_DEFAULTS;
        if self.program == 0 { self.apply_switches(memory)?; }
        Ok(())
    }

    pub fn clear_switches(&mut self, memory: &mut MappedMemory) -> Result<(), CoreError> {
        self.switches = [0; 7];
        if self.program == 0 { self.apply_switches(memory)?; }
        Ok(())
    }

    pub fn load_drum25_switch_defaults(&mut self, memory: &mut MappedMemory) -> Result<(), CoreError> {
        self.switches = Self::DRUM25_SWITCH_DEFAULTS;
        if self.program == 0 { self.apply_switches(memory)?; }
        Ok(())
    }

    pub fn select_program(&mut self, memory: &mut MappedMemory, program: i32) -> Result<(), CoreError> {
        if program != 0 && program != 9 {
            return Err(CoreError::invalid_argument("Only programs 0 and 9 are modelled."));
        }
        self.program = program;
        if program == 0 { return self.apply_switches(memory); }
        for number in 1..=6u32 {
            memory.set_panel(number, MemoryWord50::form(Word48::new(Self::PROGRAM9[number as usize]), false, false))?;
        }
        memory.set_panel(7, MemoryWord50::form(Word48::new(self.switches[6]), false, false))?;
        Ok(())
    }

    pub fn clear_page_zero_program() -> Result<[Word48; 3], CoreError> {
        use crate::loading::assembler::assemble_word;
        Ok([
            Word48::new(assemble_word("xta 0, vtm 1777(1)")?),
            Word48::new(assemble_word("atx (1), utm -1(1)")?),
            Word48::new(assemble_word("v1m 2(1), stop")?),
        ])
    }
}

fn validate_switch(number: i32) -> Result<(), CoreError> {
    if !(1..=7).contains(&number) {
        return Err(CoreError::invalid_argument("Switch number must be in range 1-7."));
    }
    Ok(())
}
