use std::path::Path;

use besm6_hardcore::*;

fn run_example(deck_file: &str, instruction_limit: i64) -> (LoadResult, String, NativeOsPhase, bool, bool) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let deck = root.join("examples").join(deck_file);
    let media = root.join("media").join("os-dubna");
    let machine = HardcoreMachine::create_native_os().unwrap();
    let mut loader = DubnaLoader::new(machine);
    let result = loader
        .run_native_os(
            Some(deck.to_str().unwrap()),
            false,
            instruction_limit,
            Some(media.to_str().unwrap()),
            None,
            1_000,
        )
        .unwrap();
    let session = loader.native_session().expect("native session must be stored by the loader");
    (
        result,
        session.printer_text(),
        session.phase(),
        session.planner_reached(),
        session.card_job_completed(),
    )
}

#[test]
fn supervisor_peripheral_write_uses_reference_and_semantics() {
    let mut io = SupervisorIoController::new(128 * 1024);
    // Port 24 is "AND with command|wired", not a plain assignment: writing
    // all ones into an empty peripheral register must leave it empty.
    io.write_device(24, Word48::new(0xFFFFFF));
    assert_eq!(0, io.read_device(2072).value());
}

#[test]
fn native_os_hello_card_job_completes() {
    let (result, printer, phase, planner, job_done) = run_example("hello.dub", 40_000_000);
    assert_eq!(RunExitCode::Stopped, result.exit_code, "error: {:?}", result.error);
    assert!(result.error.is_none());
    assert_eq!(NativeOsPhase::Completed, phase);
    assert!(planner);
    assert!(job_done);
    assert!(printer.contains("HELLO"), "printer output did not contain HELLO");
}

#[test]
#[ignore = "full OS Dubna Dhrystone run takes ~16s in release (minutes in debug)"]
fn native_os_dhrystone_card_job_reports_dmips() {
    let (result, printer, phase, planner, job_done) = run_example(
        "dhrystone-os.dub",
        NativeOsBootSession::DEFAULT_INSTRUCTION_BUDGET,
    );
    assert_eq!(RunExitCode::Stopped, result.exit_code, "error: {:?}", result.error);
    assert!(result.error.is_none());
    assert_eq!(NativeOsPhase::Completed, phase);
    assert!(planner);
    assert!(job_done);
    assert!(
        printer.contains("ALL 18 CONTROL VALUES MATCH THE DHRYSTONE 2.1 SPEC"),
        "Dhrystone verification line is missing"
    );
    assert!(printer.contains("DHRYSTONE GUEST CPU SECONDS:"));
    assert!(printer.contains("DHRYSTONE GUEST DMIPS:"));
}
