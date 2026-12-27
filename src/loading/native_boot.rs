//! Native cold boot of OS Dubna: power-on, page-zero clear, program 9,
//! switch registers, disc checksum patch, dispatcher start and console.

use std::cell::RefCell;
use std::fs;
use std::path::Path;
use std::rc::Rc;

use crate::arch::memory_word50::MemoryWord50;
use crate::arch::word48::Word48;
use crate::devices::{native_encoding, SupervisorIoController};
use crate::error::CoreError;
use crate::loading::{LoadResult, Pult};
use crate::machine::HardcoreMachine;

#[derive(Default)]
struct BootOutput {
    serial_bytes: Vec<u8>,
    console_bytes: Vec<u8>,
    printer_lines: Vec<String>,
}

pub struct NativeDubnaBoot {
    io: Rc<RefCell<SupervisorIoController>>,
    experimental_drum25: bool,
    pult: Pult,
    output: Rc<RefCell<BootOutput>>,
}

impl NativeDubnaBoot {
    pub const DISPATCHER_ENTRY: u32 = 0x200;
    pub const DISC_CHECKSUM_WORD: u32 = 0x4AF;

    pub fn new(machine: &mut HardcoreMachine, experimental_drum25: bool) -> Result<Self, CoreError> {
        let io = machine.io();
        let output = Rc::new(RefCell::new(BootOutput::default()));
        {
            let mut io_mut = io.borrow_mut();
            let out = output.clone();
            io_mut.set_serial_output_handler(Box::new(move |unit, value| {
                if unit == 1 { out.borrow_mut().serial_bytes.push(value); }
            }));
            let out = output.clone();
            io_mut.set_console_output_handler(Box::new(move |unit, value| {
                if unit == 0 { out.borrow_mut().console_bytes.push(value); }
            }));
            let out = output.clone();
            io_mut.set_printer_output_handler(Box::new(move |unit, rows| {
                if !(0..=1).contains(&unit) { return; }
                let mut text = String::new();
                for row in rows {
                    for value in row {
                        if value == 255 { text.push(' '); }
                        else { text.push(native_encoding::gost_to_unicode(value as i32)); }
                    }
                    text.push('\n');
                }
                out.borrow_mut().printer_lines.push(text);
            }));
        }
        let mut pult = Pult::new();
        pult.load_boot_switch_defaults(machine.memory_mut())?;
        Ok(Self { io, experimental_drum25, pult, output })
    }

    pub fn pult(&self) -> &Pult { &self.pult }
    pub fn printer_lines_len(&self) -> usize { self.output.borrow().printer_lines.len() }
    pub fn printer_line(&self, index: usize) -> Option<String> {
        self.output.borrow().printer_lines.get(index).cloned()
    }
    pub fn printer_lines(&self) -> Vec<String> { self.output.borrow().printer_lines.clone() }
    pub fn printer_text(&self) -> String { self.output.borrow().printer_lines.join("\n") }
    pub fn serial_bytes(&self) -> Vec<u8> { self.output.borrow().serial_bytes.clone() }
    pub fn console_bytes(&self) -> Vec<u8> { self.output.borrow().console_bytes.clone() }
    pub fn serial_text(&self) -> String { Self::decode_koi7(&self.output.borrow().serial_bytes) }
    pub fn console_text(&self) -> String { Self::decode_koi7(&self.output.borrow().console_bytes) }

    pub fn decode_koi7(bytes: &[u8]) -> String {
        bytes.iter().map(|value| native_encoding::koi7_to_unicode(*value as i32)).collect()
    }

    pub fn attach_default_os_dubna_media(&mut self, media_directory: &Path) -> Result<(), CoreError> {
        let drum1 = media_directory.join("dubdrum1.bin");
        let drum2 = media_directory.join("dubdrum2.bin");
        let disk9 = media_directory.join("disk9.bin");
        let disk11 = media_directory.join("disk11.bin");
        for path in [&drum1, &drum2, &disk9, &disk11] {
            if !path.is_file() {
                return Err(CoreError::invalid_argument(format!(
                    "OS Dubna media file not found: {}", path.display())));
            }
        }
        let read = |path: &Path| fs::read(path).map_err(|e| {
            CoreError::invalid_operation(format!("Failed to read {}: {e}", path.display()))
        });
        let mut io = self.io.borrow_mut();
        io.attach_drum_image(0, &read(&drum1)?, false, true)?;
        io.attach_drum_image(1, &read(&drum2)?, false, true)?;
        let disk9_bytes = read(&disk9)?;
        io.attach_disk_image(0, &disk9_bytes, false, true)?;
        io.attach_disk_image(24, &disk9_bytes, false, true)?;
        io.attach_disk_image(4, &read(&disk11)?, false, true)?;
        Ok(())
    }

    fn load_switches(&mut self, machine: &mut HardcoreMachine) -> Result<(), CoreError> {
        if self.experimental_drum25 { self.pult.load_drum25_switch_defaults(machine.memory_mut()) }
        else { self.pult.load_boot_switch_defaults(machine.memory_mut()) }
    }

    pub fn power_on(&mut self, machine: &mut HardcoreMachine) -> Result<(), CoreError> {
        machine.reset();
        machine.memory_mut().reset_assignment_and_protection();
        self.load_switches(machine)?;
        self.pult.select_program(machine.memory_mut(), 0)?;
        Ok(())
    }

    pub fn clear_page_zero(&mut self, machine: &mut HardcoreMachine, instruction_limit: i64) -> Result<LoadResult, CoreError> {
        let program = Pult::clear_page_zero_program()?;
        self.pult.select_program(machine.memory_mut(), 0)?;
        for i in 0..3 {
            self.pult.set_switch(machine.memory_mut(), (i + 1) as i32, program[i].value())?;
        }
        machine.cpu_mut().start_at(1);
        let result = Self::run(machine, instruction_limit);
        self.load_switches(machine)?;
        self.pult.select_program(machine.memory_mut(), 0)?;
        Ok(result)
    }

    pub fn run_program9(&mut self, machine: &mut HardcoreMachine, instruction_limit: i64, drum_kus: Option<u64>) -> Result<LoadResult, CoreError> {
        let kus = drum_kus.unwrap_or(if self.experimental_drum25 {
            Pult::EXPERIMENTAL_DRUM25_KUS
        } else { Pult::CANONICAL_DRUM0_KUS });
        self.pult.set_switch(machine.memory_mut(), 7, kus)?;
        self.pult.select_program(machine.memory_mut(), 9)?;
        machine.cpu_mut().start_at(1);
        let result = Self::run(machine, instruction_limit);
        self.pult.select_program(machine.memory_mut(), 0)?;
        Ok(result)
    }

    fn configure_ms_mapping(&mut self, machine: &mut HardcoreMachine) -> Result<(), CoreError> {
        let mut io = self.io.borrow_mut();
        if self.experimental_drum25 {
            io.enable_ms_drums_from_drum(0)?;
        } else {
            let ms_bits = (1u64 << 40) | (1u64 << 41);
            if (self.pult.get_switch(2)? & ms_bits) != 0 {
                io.enable_ms_drums_from_disk(0, 4)?;
            } else {
                io.disable_ms_drums_from_disk();
            }
        }
        let _ = machine;
        Ok(())
    }

    pub fn load_switch_registers(&mut self, machine: &mut HardcoreMachine) -> Result<(), CoreError> {
        self.load_switches(machine)?;
        self.pult.set_switch(machine.memory_mut(), 3, 0)?;
        self.pult.select_program(machine.memory_mut(), 0)?;
        self.configure_ms_mapping(machine)
    }

    pub fn patch_disc_checksum(&mut self, machine: &mut HardcoreMachine) -> Result<(), CoreError> {
        let word = MemoryWord50::form(Word48::new(Word48::MASK48), false, false);
        machine.memory_mut().physical_memory.write_raw(Self::DISC_CHECKSUM_WORD, word)?;
        Ok(())
    }

    pub fn start_dispatcher(&mut self, machine: &mut HardcoreMachine) -> Result<(), CoreError> {
        machine.reset();
        self.io.borrow_mut().reset();
        machine.memory_mut().reset_assignment_and_protection();
        self.load_switches(machine)?;
        self.pult.select_program(machine.memory_mut(), 0)?;
        self.configure_ms_mapping(machine)?;
        machine.cpu_mut().start_at(Self::DISPATCHER_ENTRY);
        Ok(())
    }

    pub fn configure_console(&mut self, machine: &mut HardcoreMachine, serial_period_ticks: u64, timer_period_ticks: u64, parallel_console: bool) -> Result<(), CoreError> {
        let _ = machine;
        let mut io = self.io.borrow_mut();
        io.configure_serial_terminal(1, true)?;
        if parallel_console { io.configure_console(0, true)?; }
        io.start_serial_clock(serial_period_ticks)?;
        io.start_timer(timer_period_ticks, true)?;
        Ok(())
    }

    pub fn type_line(&mut self, machine: &mut HardcoreMachine, text: &str) -> Result<(), CoreError> {
        let _ = machine;
        let mut bytes: Vec<u8> = text.chars().map(|c| if c.is_ascii() { c as u8 } else { b'?' }).collect();
        bytes.push(0x0D);
        self.io.borrow_mut().receive_serial(1, &bytes)
    }

    pub fn type_console_line(&mut self, machine: &mut HardcoreMachine, text: &str, channel: i32, char_ticks: u64) -> Result<(), CoreError> {
        let _ = machine;
        let line = format!("{text}\r");
        self.io.borrow_mut().type_console_text(channel, &line, char_ticks)
    }

    pub fn configure_printer(&mut self, machine: &mut HardcoreMachine, printer: i32) -> Result<(), CoreError> {
        let _ = machine;
        self.io.borrow_mut().configure_printer(printer, true, false)
    }

    pub fn set_planner_switches(&mut self, machine: &mut HardcoreMachine) -> Result<(), CoreError> {
        self.pult.set_switch(machine.memory_mut(), 3, 0xFFFFFF000000)?;
        self.pult.set_switch(machine.memory_mut(), 6, 0xF0FFFF800070)?;
        Ok(())
    }

    pub fn run(machine: &mut HardcoreMachine, instruction_limit: i64) -> LoadResult {
        let before = machine.instructions_executed();
        let target = if instruction_limit > 0 { before.saturating_add(instruction_limit) } else { 0 };
        let run = machine.run(target);
        let executed = run.instructions - before;
        LoadResult {
            exit_code: run.exit_code,
            instructions: executed,
            final_k: run.final_k,
            loaded_base: 0,
            error: run.error,
        }
    }
}

