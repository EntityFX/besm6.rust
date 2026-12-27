//! Minimal native OS Dubna session: preparation, operator dialogue and card
//! job submission through the supervisor I/O controller.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use crate::arch::flags::ProcessorProfile;
use crate::devices::SupervisorIoController;
use crate::error::CoreError;
use crate::loading::{LoadResult, NativeDubnaBoot};
use crate::machine::{HardcoreMachine, RunExitCode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeOsPhase {
    Idle, PowerOn, ClearPageZero, Program9, Dispatcher, Operator,
    Planner, CardJob, Completed, Failed,
}

#[derive(Debug, Clone)]
pub struct NativeOsStep {
    pub name: String,
    pub stopped: bool,
    pub instructions: i64,
    pub k: u32,
    pub error: Option<String>,
}

impl NativeOsStep {
    pub fn success(&self) -> bool { self.stopped && self.error.is_none() }
}

#[derive(Debug, Clone)]
pub struct NativeOsProgress {
    pub phase: NativeOsPhase,
    pub instructions: i64,
    pub state: String,
    pub message: Option<String>,
}

pub struct NativeOsOptions {
    pub drum25: bool,
    pub printer_units: i32,
    pub timer_period_ticks: u64,
    pub serial_period_ticks: u64,
    pub instruction_budget: i64,
    pub chunk_instructions: i64,
    pub run_card_job: Option<bool>,
    pub media_directory: Option<String>,
    pub deck_text: Option<String>,
    pub deck_name: String,
    pub deck_unit: i32,
    pub response_timeout_instructions: i64,
    pub planner_timeout_instructions: i64,
    pub card_job_timeout_instructions: i64,
    pub date_line: String,
    pub printer_ready_line: String,
    pub card_job_line: String,
    pub offline_line: String,
    pub read_input_line: Option<Box<dyn FnMut() -> Option<String>>>,
    pub input_char_ticks: u64,
}

impl Default for NativeOsOptions {
    fn default() -> Self {
        Self {
            drum25: true,
            printer_units: 2,
            timer_period_ticks: 32_000,
            serial_period_ticks: 26_664,
            instruction_budget: 300_000_000,
            chunk_instructions: 10_000,
            run_card_job: None,
            media_directory: None,
            deck_text: None,
            deck_name: "deck".to_string(),
            deck_unit: 0,
            response_timeout_instructions: 5_000_000,
            planner_timeout_instructions: 500_000_000,
            card_job_timeout_instructions: 300_000_000,
            date_line: "040489D".to_string(),
            printer_ready_line: "A1P".to_string(),
            card_job_line: "01\u{0412}".to_string(),
            offline_line: "T".to_string(),
            read_input_line: None,
            input_char_ticks: 1_000,
        }
    }
}

pub struct NativeOsBootSession {
    machine: HardcoreMachine,
    boot: NativeDubnaBoot,
    options: NativeOsOptions,
    io: Rc<RefCell<SupervisorIoController>>,
    steps: Vec<NativeOsStep>,
    deck_text: Option<String>,
    phase: NativeOsPhase,
    prepared_instructions: i64,
    operator_instructions: i64,
    prepared_busy: i64,
    prepared: bool,
    operator_state: i32,
    planner_reached: bool,
    card_job_started: bool,
    card_job_completed: bool,
    card_job_failed: bool,
    error: Option<String>,
    job_start_instruction: i64,
    job_end_instruction: i64,
    job_printer_start: usize,
    job_printer_end: usize,
    printer_lines_seen: usize,
    printer_job_ended: bool,
    job_console_start: usize,
}

const JOB_END_MARKER: &str = "\u{0417}A\u{0414}A\u{0427}\u{0418}";

impl NativeOsBootSession {
    pub const DEFAULT_INSTRUCTION_BUDGET: i64 = 300_000_000;

    pub fn create(mut machine: HardcoreMachine, options: NativeOsOptions) -> Result<Self, CoreError> {
        if machine.profile() != ProcessorProfile::Supervisor {
            return Err(CoreError::invalid_argument("Native OS session requires a native supervisor machine."));
        }
        let io = machine.io();
        let deck_text = options.deck_text.clone();
        let media = Self::find_media_directory(options.media_directory.as_deref()).ok_or_else(|| {
            CoreError::invalid_operation(
                "OS Dubna media directory not found (expected media/os-dubna with disk9.bin; set BESM6_OSDUBNA_IMAGES or --media-dir).")
        })?;
        let mut boot = NativeDubnaBoot::new(&mut machine, options.drum25)?;
        boot.attach_default_os_dubna_media(&media)?;
        Ok(Self {
            machine, boot, options, io, steps: Vec::new(), deck_text,
            phase: NativeOsPhase::Idle, prepared_instructions: 0, operator_instructions: 0,
            prepared_busy: 0, prepared: false, operator_state: 0, planner_reached: false,
            card_job_started: false, card_job_completed: false, card_job_failed: false,
            error: None, job_start_instruction: 0, job_end_instruction: 0,
            job_printer_start: 0, job_printer_end: 0, printer_lines_seen: 0,
            printer_job_ended: false, job_console_start: 0,
        })
    }

    pub fn machine(&self) -> &HardcoreMachine { &self.machine }
    pub fn machine_mut(&mut self) -> &mut HardcoreMachine { &mut self.machine }
    pub fn phase(&self) -> NativeOsPhase { self.phase }
    pub fn planner_reached(&self) -> bool { self.planner_reached }
    pub fn card_job_started(&self) -> bool { self.card_job_started }
    pub fn card_job_completed(&self) -> bool { self.card_job_completed }
    pub fn card_job_failed(&self) -> bool { self.card_job_failed }
    pub fn has_card_deck(&self) -> bool { self.deck_text.is_some() }
    pub fn run_card_job(&self) -> bool {
        self.options.run_card_job.unwrap_or_else(|| self.has_card_deck())
    }
    pub fn instructions(&self) -> i64 { self.prepared_instructions + self.operator_instructions }
    pub fn job_start_instruction(&self) -> i64 { self.job_start_instruction }
    pub fn job_end_instruction(&self) -> i64 { self.job_end_instruction }
    pub fn job_printer_line_start(&self) -> usize { self.job_printer_start }
    pub fn job_printer_line_end(&self) -> usize { self.job_printer_end }
    pub fn error_message(&self) -> Option<&str> { self.error.as_deref() }
    pub fn deck_name(&self) -> &str { &self.options.deck_name }
    pub fn console_text(&self) -> String { self.boot.console_text() }
    pub fn printer_text(&self) -> String { self.boot.printer_text() }
    pub fn printer_lines(&self) -> Vec<String> { self.boot.printer_lines() }
    pub fn steps(&self) -> &[NativeOsStep] { &self.steps }
    pub fn completed_drum_transfers(&self) -> i32 { self.io.borrow().completed_drum_transfers() }
    pub fn completed_disk_transfers(&self) -> i32 { self.io.borrow().completed_transfers() }
    pub fn model_nanoseconds(&self) -> u64 { self.machine.timeline().now().nanoseconds }

    pub fn find_media_directory(configured: Option<&str>) -> Option<PathBuf> {
        if let Some(value) = configured {
            if !value.trim().is_empty() {
                let full = std::path::absolute(value).unwrap_or_else(|_| PathBuf::from(value));
                if full.join("disk9.bin").is_file() { return Some(full); }
            }
        }
        if let Ok(value) = std::env::var("BESM6_OSDUBNA_IMAGES") {
            if !value.trim().is_empty() {
                let full = std::path::absolute(&value).unwrap_or_else(|_| PathBuf::from(&value));
                if full.join("disk9.bin").is_file() { return Some(full); }
            }
        }
        let mut starts: Vec<PathBuf> = Vec::new();
        if let Ok(exe) = std::env::current_exe() {
            if let Some(parent) = exe.parent() { starts.push(parent.to_path_buf()); }
        }
        if let Ok(cwd) = std::env::current_dir() { starts.push(cwd); }
        for start in starts {
            let mut dir = Some(start);
            for _ in 0..16 {
                let Some(current) = dir else { break; };
                let candidate = current.join("media").join("os-dubna");
                if candidate.join("disk9.bin").is_file() { return Some(candidate); }
                dir = current.parent().map(|p| p.to_path_buf());
            }
        }
        None
    }

    pub fn prepare(&mut self) -> Result<&[NativeOsStep], CoreError> {
        if self.prepared { return Ok(&self.steps); }
        self.steps.clear();
        self.phase = NativeOsPhase::PowerOn;
        self.boot.power_on(&mut self.machine)?;
        self.steps.push(NativeOsStep { name: "power-on".into(), stopped: true, instructions: 0, k: self.machine.cpu().k(), error: None });
        self.phase = NativeOsPhase::ClearPageZero;
        let clear = self.boot.clear_page_zero(&mut self.machine, 200_000)?;
        self.prepared_instructions += clear.instructions;
        self.prepared_busy += clear.instructions;
        self.steps.push(NativeOsStep { name: "clear-page-zero".into(), stopped: clear.exit_code == RunExitCode::Stopped, instructions: clear.instructions, k: clear.final_k, error: clear.error });
        self.phase = NativeOsPhase::Program9;
        let program9 = self.boot.run_program9(&mut self.machine, 2_000_000, None)?;
        self.prepared_instructions += program9.instructions;
        self.prepared_busy += program9.instructions;
        self.steps.push(NativeOsStep { name: "program-9".into(), stopped: program9.exit_code == RunExitCode::Stopped, instructions: program9.instructions, k: program9.final_k, error: program9.error });
        self.phase = NativeOsPhase::Dispatcher;
        self.boot.load_switch_registers(&mut self.machine)?;
        self.boot.patch_disc_checksum(&mut self.machine)?;
        self.boot.start_dispatcher(&mut self.machine)?;
        self.boot.configure_console(&mut self.machine, self.options.serial_period_ticks, self.options.timer_period_ticks, true)?;
        let io_rc = self.io.clone();
        {
            let mut io = io_rc.borrow_mut();
            io.set_completion_delay_ticks(20)?;
            io.set_card_column_ticks(5_000)?;
        }
        if self.options.printer_units > 0 {
            self.boot.configure_printer(&mut self.machine, 0)?;
            if self.options.printer_units > 1 { self.boot.configure_printer(&mut self.machine, 1)?; }
            let mut io = io_rc.borrow_mut();
            io.set_printer_pulse_ticks(1_400)?;
            io.set_printer_zero_ticks(1_000)?;
            io.set_printer_slow_start_ticks(100_000);
            io.set_printer_fast_start_ticks(1_000);
        }
        if let Some(deck) = self.deck_text.clone() {
            io_rc.borrow_mut().attach_card_deck(self.options.deck_unit, &deck)?;
        }
        self.steps.push(NativeOsStep { name: "dispatcher".into(), stopped: true, instructions: 0, k: self.machine.cpu().k(), error: None });
        self.prepared = true;
        self.phase = NativeOsPhase::Operator;
        Ok(&self.steps)
    }

    pub fn run_operator(&mut self, instruction_budget: i64) -> Result<LoadResult, CoreError> {
        if !self.prepared { return Err(CoreError::invalid_operation("Prepare() must run before the operator phase.")); }
        if self.phase == NativeOsPhase::Failed {
            return Ok(LoadResult { exit_code: RunExitCode::Error, instructions: self.instructions(),
                final_k: self.machine.cpu().k(), loaded_base: 0,
                error: Some(self.error.clone().unwrap_or_else(|| "Native OS session has failed.".into())) });
        }
        let mut budget = if instruction_budget > 0 { instruction_budget } else { self.options.instruction_budget };
        if budget <= 0 { budget = Self::DEFAULT_INSTRUCTION_BUDGET; }
        let start_total = self.operator_instructions;
        let mut total = start_total;
        let mut sent_at = total;
        let mut idle_chunks = 0;
        let mut last = LoadResult { exit_code: RunExitCode::LimitExceeded, instructions: 0,
            final_k: self.machine.cpu().k(), loaded_base: 0, error: None };
        self.phase = NativeOsPhase::Operator;
        while total - start_total < budget {
            let chunk = std::cmp::min(self.options.chunk_instructions, budget - (total - start_total));
            let chunk_result = self.run_chunk(chunk)?;
            total += chunk_result.executed;
            self.operator_instructions = total;
            last = LoadResult { exit_code: chunk_result.exit_code, instructions: total,
                final_k: chunk_result.k, loaded_base: 0, error: chunk_result.error.clone() };
            idle_chunks = if chunk_result.executed == 0 { idle_chunks + 1 } else { 0 };
            if let Some(err) = chunk_result.error { self.error = Some(err); self.phase = NativeOsPhase::Failed; break; }
            if idle_chunks >= 50 { self.phase = NativeOsPhase::Completed; break; }
            if self.operator_state == 5 && chunk_result.exit_code == RunExitCode::Stopped { self.phase = NativeOsPhase::Completed; break; }
            if self.advance_operator(total, &mut sent_at)? { break; }
        }
        if !matches!(self.phase, NativeOsPhase::Failed | NativeOsPhase::Completed | NativeOsPhase::Planner) {
            self.phase = if total - start_total >= budget { NativeOsPhase::Completed } else { self.phase };
        }
        Ok(last)
    }

    fn run_chunk(&mut self, chunk: i64) -> Result<ChunkResult, CoreError> {
        let before = self.machine.instructions_executed();
        let target = before.checked_add(std::cmp::max(1, chunk))
            .ok_or_else(|| CoreError::invalid_operation("Instruction counter overflow."))?;
        let run = self.machine.run(target);
        Ok(ChunkResult { exit_code: run.exit_code, executed: run.instructions - before,
            k: run.final_k, error: run.error })
    }

    fn console_segment<'a>(&self, console: &'a str) -> &'a str {
        if console.len() > self.job_console_start { &console[self.job_console_start..] } else { "" }
    }

    fn advance_operator(&mut self, total: i64, sent_at: &mut i64) -> Result<bool, CoreError> {
        let console = self.console_text();
        if self.operator_state == 6 {
            self.phase = if self.card_job_completed { NativeOsPhase::Completed } else { NativeOsPhase::Planner };
            return Ok(true);
        }
        match self.operator_state {
            0 if console.contains("W23") => {
                self.boot.type_console_line(&mut self.machine, "", 0, 100_000)?;
                *sent_at = total;
                self.operator_state = 1;
            }
            1 if console.contains("!!!") || total - *sent_at > self.options.response_timeout_instructions => {
                let line = self.options.date_line.clone();
                self.boot.type_console_line(&mut self.machine, &line, 0, 100_000)?;
                *sent_at = total;
                self.operator_state = 2;
            }
            2 if console.contains("04/04/89") || total - *sent_at > self.options.response_timeout_instructions => {
                let line = self.options.offline_line.clone();
                self.boot.type_console_line(&mut self.machine, &line, 0, 100_000)?;
                *sent_at = total;
                self.operator_state = 3;
            }
            3 if console.contains("\u{041F}\u{041B}\u{0410}\u{041D}\u{0418}\u{0420}\u{041E}\u{0412}\u{0429}\u{0418}\u{041A}") => {
                self.boot.set_planner_switches(&mut self.machine)?;
                self.planner_reached = true;
                if !self.run_card_job() || !self.try_start_next_card_job(total, &console, sent_at)? {
                    self.operator_state = 6;
                    self.phase = if self.card_job_completed { NativeOsPhase::Completed } else { NativeOsPhase::Planner };
                    return Ok(true);
                }
            }
            3 if total - *sent_at > self.options.planner_timeout_instructions => {
                self.error = Some("planner prompt was not reached".into());
                self.phase = NativeOsPhase::Failed;
                return Ok(true);
            }
            4 if (self.console_segment(&console).contains("\u{0410}1\u{0420}") && self.io.borrow().is_console_input_idle())
                || total - *sent_at > self.options.response_timeout_instructions => {
                let line = self.options.card_job_line.clone();
                self.boot.type_console_line(&mut self.machine, &line, 0, 100_000)?;
                *sent_at = total;
                self.operator_state = 5;
                self.phase = NativeOsPhase::CardJob;
            }
            5 => {
                if self.card_job_finished(&console) {
                    self.complete_job(self.prepared_instructions + total, false, None);
                    self.operator_state = 6;
                    self.phase = NativeOsPhase::Completed;
                    return Ok(true);
                }
                if total - *sent_at > self.options.card_job_timeout_instructions {
                    self.complete_job(self.prepared_instructions + total, true, Some("Card job timed out.".into()));
                    self.operator_state = 6;
                    return Ok(true);
                }
                let can_input = self.io.borrow().is_console_input_idle() && self.io.borrow().is_serial_idle();
                let input_line = if can_input {
                    self.options.read_input_line.as_mut().and_then(|f| f())
                } else { None };
                if let Some(line) = input_line {
                    let ticks = self.options.input_char_ticks;
                    self.boot.type_console_line(&mut self.machine, &line, 0, ticks)?;
                    self.boot.type_line(&mut self.machine, &line)?;
                }
            }
            _ => {}
        }
        Ok(false)
    }

    fn try_start_next_card_job(&mut self, total: i64, console: &str, sent_at: &mut i64) -> Result<bool, CoreError> {
        if self.card_job_started || self.deck_text.is_none() { return Ok(false); }
        self.card_job_started = true;
        self.printer_job_ended = false;
        self.job_start_instruction = self.prepared_instructions + total;
        self.job_printer_start = self.boot.printer_lines_len();
        self.job_printer_end = self.job_printer_start;
        self.printer_lines_seen = self.job_printer_start;
        self.job_console_start = console.len();
        let line = self.options.printer_ready_line.clone();
        self.boot.type_console_line(&mut self.machine, &line, 0, 100_000)?;
        *sent_at = total;
        self.operator_state = 4;
        self.phase = NativeOsPhase::CardJob;
        Ok(true)
    }

    fn complete_job(&mut self, instruction: i64, failed: bool, error: Option<String>) {
        self.job_end_instruction = instruction;
        self.job_printer_end = self.boot.printer_lines_len();
        if failed {
            self.card_job_failed = true;
            self.error = error;
            self.phase = NativeOsPhase::Failed;
        } else { self.card_job_completed = true; }
    }

    fn update_printer_job_ended(&mut self) {
        let count = self.boot.printer_lines_len();
        if count == self.printer_lines_seen { return; }
        for i in self.printer_lines_seen..count {
            if let Some(line) = self.boot.printer_line(i) {
                if line.contains(JOB_END_MARKER) { self.printer_job_ended = true; }
            }
        }
        self.printer_lines_seen = count;
    }

    fn card_job_finished(&mut self, console: &str) -> bool {
        self.update_printer_job_ended();
        self.printer_job_ended && self.console_segment(console).contains("\u{041A}\u{0428}01")
    }

}

struct ChunkResult {
    exit_code: RunExitCode,
    executed: i64,
    k: u32,
    error: Option<String>,
}




