//! Loader for `.dub` decks: submits the text as a card job to native OS Dubna.

use std::fs;
use std::path::Path;

use crate::arch::flags::ProcessorProfile;
use crate::error::CoreError;
use crate::loading::{LoadResult, NativeOsBootSession, NativeOsOptions, NativeOsPhase};
use crate::machine::{HardcoreMachine, RunExitCode};

pub fn filter_host_only_cards(deck_text: &str) -> String {
    deck_text.replace("\r\n", "\n").replace('\r', "\n")
}

pub struct DubnaLoader {
    machine: Option<HardcoreMachine>,
    native_session: Option<NativeOsBootSession>,
}

impl DubnaLoader {
    pub fn new(machine: HardcoreMachine) -> Self {
        Self { machine: Some(machine), native_session: None }
    }

    pub fn native_session(&self) -> Option<&NativeOsBootSession> { self.native_session.as_ref() }
    pub fn machine(&self) -> Option<&HardcoreMachine> { self.machine.as_ref() }

    pub fn run_native_os(&mut self, deck_path: Option<&str>, no_card: bool, instruction_limit: i64,
        media_directory: Option<&str>,
        read_input_line: Option<Box<dyn FnMut() -> Option<String>>>, input_char_ticks: u64)
        -> Result<LoadResult, CoreError>
    {
        let machine = self.machine.take().ok_or_else(|| {
            CoreError::invalid_operation("Native OS path requires a supervisor HardcoreMachine.")
        })?;
        if machine.profile() != ProcessorProfile::Supervisor {
            return Err(CoreError::invalid_operation("Native OS path requires a supervisor HardcoreMachine."));
        }
        let mut deck_text = None;
        let mut name = "deck".to_string();
        if !no_card {
            if let Some(path) = deck_path {
                let text = fs::read_to_string(path).map_err(|e| {
                    CoreError::invalid_operation(format!("Failed to read deck {path}: {e}"))
                })?;
                deck_text = Some(filter_host_only_cards(&text));
                name = Path::new(path).file_name().and_then(|v| v.to_str())
                    .unwrap_or("deck").to_string();
            }
        }
        let has_deck = deck_text.is_some();
        let budget = if instruction_limit > 0 { instruction_limit } else { NativeOsBootSession::DEFAULT_INSTRUCTION_BUDGET };
        let options = NativeOsOptions {
            deck_text, deck_name: name, run_card_job: Some(!no_card && has_deck),
            instruction_budget: budget, card_job_timeout_instructions: budget,
            media_directory: media_directory.map(|s| s.to_string()),
            read_input_line, input_char_ticks, ..Default::default()
        };
        let mut session = NativeOsBootSession::create(machine, options)?;
        session.prepare()?;
        let result = if session.phase() == NativeOsPhase::Failed {
            LoadResult { exit_code: RunExitCode::Error, instructions: session.instructions(),
                final_k: session.machine().cpu().k(), loaded_base: 0,
                error: Some(session.error_message().map(|s| s.to_string())
                    .unwrap_or_else(|| "Native OS boot failed.".into())) }
        } else {
            session.run_operator(budget)?;
            let error = session.error_message().map(|s| s.to_string());
            let mut exit = RunExitCode::Stopped;
            let mut final_error = error;
            if final_error.is_some() || session.phase() == NativeOsPhase::Failed {
                exit = RunExitCode::Error;
                if final_error.is_none() { final_error = Some("Native OS session failed.".into()); }
            } else if !session.planner_reached() {
                exit = RunExitCode::LimitExceeded;
                final_error = Some("planner prompt was not reached".into());
            } else if session.run_card_job() && !session.card_job_completed() {
                exit = RunExitCode::Error;
                final_error = Some("Card job did not complete.".into());
            }
            LoadResult { exit_code: exit, instructions: session.instructions(),
                final_k: session.machine().cpu().k(), loaded_base: 0, error: final_error }
        };
        self.native_session = Some(session);
        Ok(result)
    }
}


