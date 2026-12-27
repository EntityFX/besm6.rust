//! Command-line runner for the native OS Dubna card-job path.

use std::collections::VecDeque;
use std::fs;
use std::io::Read;

use besm6_hardcore::{
    DubnaLoader, HardcoreMachine, NativeOsBootSession, RunExitCode,
};

fn main() { std::process::exit(run()); }

fn run() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut job_path: Option<String> = None;
    let mut parsed_limit: Option<i64> = None;
    let mut no_card = false;
    let mut printer_out: Option<String> = None;
    let mut media_dir: Option<String> = None;
    let mut input_file: Option<String> = None;
    let mut overclock: u32 = 1;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--native-os" || a == "--os" {
        } else if a == "--no-card" {
            no_card = true;
        } else if a == "--printer-out" && i + 1 < args.len() {
            i += 1; printer_out = Some(args[i].clone());
        } else if a == "--media-dir" && i + 1 < args.len() {
            i += 1; media_dir = Some(args[i].clone());
        } else if a == "--input" && i + 1 < args.len() {
            i += 1; input_file = Some(args[i].clone());
        } else if a == "--limit" && i + 1 < args.len() {
            i += 1;
            parsed_limit = args[i].parse::<i64>().ok();
        } else if let Some(value) = a.strip_prefix("--limit=") {
            parsed_limit = value.parse::<i64>().ok();
        } else if a == "--overclock" && i + 1 < args.len() {
            i += 1;
            match args[i].parse::<u32>() {
                Ok(value) if value > 0 => overclock = value,
                _ => { eprintln!("--overclock expects a positive integer factor"); return 2; }
            }
        } else if let Some(value) = a.strip_prefix("--overclock=") {
            match value.parse::<u32>() {
                Ok(value) if value > 0 => overclock = value,
                _ => { eprintln!("--overclock expects a positive integer factor"); return 2; }
            }
        } else if job_path.is_none() {
            job_path = Some(args[i].clone());
        }
        i += 1;
    }

    if job_path.is_none() && !no_card {
        eprintln!("Usage: besm6-hardcore <deck.dub> [--limit N] [--input FILE|-] [--no-card] [--printer-out FILE] [--media-dir DIR] [--overclock N]");
        return 2;
    }
    let mut read_input: Option<Box<dyn FnMut() -> Option<String>>> = None;
    if let Some(path) = input_file {
        let text = if path == "-" {
            let mut buffer = String::new();
            let _ = std::io::stdin().read_to_string(&mut buffer);
            buffer
        } else {
            match fs::read_to_string(&path) {
                Ok(text) => text,
                Err(error) => { eprintln!("{error}"); return 1; }
            }
        };
        let mut queue: VecDeque<String> = text.lines().map(|s| s.trim_end_matches('\r').to_string()).collect();
        read_input = Some(Box::new(move || queue.pop_front()));
    }
    let budget = parsed_limit.unwrap_or(NativeOsBootSession::DEFAULT_INSTRUCTION_BUDGET);
    let mut machine = match HardcoreMachine::create_native_os() {
        Ok(machine) => machine,
        Err(error) => { eprintln!("{error}"); return 1; }
    };
    if let Err(error) = machine.set_overclock(overclock) {
        eprintln!("{error}");
        return 2;
    }
    let mut loader = DubnaLoader::new(machine);
    let result = loader.run_native_os(job_path.as_deref(), no_card, budget,
        media_dir.as_deref(), read_input, 1_000);
    match result {
        Ok(result) => {
            if let Some(session) = loader.native_session() {
                let console = session.console_text();
                if !console.is_empty() {
                    print!("{console}");
                    if !console.ends_with('\n') { println!(); }
                }
                if let Some(path) = printer_out {
                    if let Err(error) = fs::write(&path, session.printer_text()) {
                        eprintln!("{error}");
                        return 1;
                    }
                } else {
                    print!("{}", session.printer_text());
                }
                eprintln!("[native-os] phase={:?} planner={} card-job={} instructions={} job-start={} job-end={} model-ms={:.1}",
                    session.phase(), session.planner_reached(), session.card_job_completed(),
                    session.instructions(), session.job_start_instruction(),
                    session.job_end_instruction(), session.model_nanoseconds() as f64 / 1_000_000.0);
            }
            if let Some(error) = result.error { eprintln!("{error}"); }
            if result.exit_code == RunExitCode::Stopped { 0 } else { 1 }
        }
        Err(error) => { eprintln!("{error}"); 1 }
    }
}
