use besm6_hardcore::*;

struct TestRegisters {
    a: Word48,
    y: Word48,
    r: u32,
}

impl IRegisters for TestRegisters {
    fn a(&self) -> Word48 {
        self.a
    }
    fn set_a(&mut self, value: Word48) {
        self.a = value;
    }
    fn y(&self) -> Word48 {
        self.y
    }
    fn set_y(&mut self, value: Word48) {
        self.y = value;
    }
    fn r(&self) -> u32 {
        self.r
    }
    fn set_r(&mut self, value: u32) {
        self.r = value & 0x3F;
    }
}

fn assert_near(expected: f64, actual: f64, eps: f64) {
    assert!(
        (expected - actual).abs() <= eps,
        "expected {expected}, got {actual} (diff {})",
        (expected - actual).abs()
    );
}

#[test]
fn word48_double_roundtrip_and_overflow_saturation() {
    for value in [0.0, 1.0, -1.0, 2.0, -2.0, 3.0, -3.0, 5.0, -5.0, 0.5, 0.25] {
        let word = Word48::from_double(value);
        assert_near(value, word.to_double(), 1e-12);
    }

    assert_eq!("0000000000000000", Word48::from_double(0.0).to_octal());
    assert_eq!("4050000000000000", Word48::from_double(1.0).to_octal());
    assert_eq!("4110000000000000", Word48::from_double(2.0).to_octal());
    assert_eq!("4114000000000000", Word48::from_double(3.0).to_octal());
    assert_eq!("4152000000000000", Word48::from_double(5.0).to_octal());

    assert_eq!(0, Word48::from_double(f64::NAN).value());
    assert_eq!(0, Word48::from_double(f64::INFINITY).value());
    assert_eq!("7757777777777777", Word48::from_double(f64::MAX).to_octal());
    assert_eq!("7760000000000000", Word48::from_double(f64::MIN).to_octal());
}

#[test]
fn word48_octal_and_int48_conversion() {
    let octal = "1234567012345670";
    let word = Word48::from_octal(octal);
    assert_eq!(octal, word.to_octal());
    assert_eq!(16, word.to_octal().len());
    assert_eq!("0000000000000000", Word48::ZERO.to_octal());
    assert_eq!(0o123, Word48::from_octal("123").value());
    assert_eq!(
        octal,
        Word48::from_octal(&format!("7777{octal}")).to_octal()
    );

    assert_eq!(1, Word48::from_octal("0000000000000001").to_int48());
    assert_eq!(-1, Word48::from_octal("7777777777777777").to_int48());
    assert_eq!(
        -(1i64 << 47),
        Word48::from_octal("4000000000000000").to_int48()
    );
    assert_eq!(
        (1i64 << 47) - 1,
        Word48::from_octal("3777777777777777").to_int48()
    );
    assert_eq!(-1, Word48::from_int48(u64::MAX).to_int48());
    assert_eq!(Word48::MASK48, Word48::new(u64::MAX).value());
}

#[test]
fn instruction_codec_short_long_extension_and_roundtrip() {
    let short_insn = DecodedInstruction::new(
        5,
        Opcode::A_PLUS_X,
        0x123,
        InstructionFormat::Short,
    );
    let short_half = InstructionCodec::encode_half(short_insn).unwrap();
    assert_eq!(
        (5u32 << 20) | ((Opcode::A_PLUS_X.0 as u32) << 12) | 0x123,
        short_half
    );
    assert_eq!(short_insn, InstructionCodec::decode_half(short_half));

    let extended = DecodedInstruction::new(2, Opcode::ATX, 0x7ABC, InstructionFormat::Short);
    let extended_half = InstructionCodec::encode_half(extended).unwrap();
    assert_ne!(0, extended_half & (1 << 18));
    assert_eq!(extended, InstructionCodec::decode_half(extended_half));
    assert_eq!(
        0x7ABC,
        InstructionCodec::decode_half(extended_half).address as u32
    );
    assert_eq!(
        0x123,
        InstructionCodec::decode_half(short_half).address as u32
    );

    let long_insn = DecodedInstruction::new(1, Opcode::VLM, 0x1ABC, InstructionFormat::Long);
    let long_half = InstructionCodec::encode_half(long_insn).unwrap();
    assert_ne!(0, long_half & (1 << 19));
    assert_eq!(
        (1u32 << 20) | (1u32 << 19) | ((Opcode::VLM.0 as u32) << 12) | 0x1ABC,
        long_half
    );
    assert_eq!(long_insn, InstructionCodec::decode_half(long_half));

    let word = InstructionCodec::encode_word(short_insn, long_insn).unwrap();
    let (left, right) = InstructionCodec::decode_word(word);
    assert_eq!(short_insn, left);
    assert_eq!(long_insn, right);
    assert_eq!(
        short_half,
        InstructionCodec::select_half(word, false)
    );
    assert_eq!(long_half, InstructionCodec::select_half(word, true));
    assert_eq!(word, InstructionCodec::encode_word(left, right).unwrap());

    let mut bad = short_insn;
    bad.register = 16;
    assert!(InstructionCodec::encode_half(bad).is_err());

    let mut bad = short_insn;
    bad.format = InstructionFormat::Long;
    assert!(InstructionCodec::encode_half(bad).is_err());

    let mut bad = short_insn;
    bad.address = 0x1000;
    assert!(InstructionCodec::encode_half(bad).is_err());
}

#[test]
fn alu_add_subtract_multiply_divide() {
    let mut regs = TestRegisters {
        a: Word48::from_double(2.0),
        y: Word48::ZERO,
        r: 0,
    };
    {
        let mut alu = Alu::new(&mut regs);
        alu.add(Word48::from_double(3.0), false, false).unwrap();
    }
    assert_near(5.0, regs.a.to_double(), 1e-9);
    {
        let mut alu = Alu::new(&mut regs);
        alu.add(Word48::from_double(4.0), false, true).unwrap();
    }
    assert_near(1.0, regs.a.to_double(), 1e-9);

    regs.a = Word48::from_double(2.0);
    {
        let mut alu = Alu::new(&mut regs);
        alu.multiply(Word48::from_double(3.0)).unwrap();
    }
    assert_near(6.0, regs.a.to_double(), 1e-9);

    regs.a = Word48::from_double(-2.0);
    {
        let mut alu = Alu::new(&mut regs);
        alu.multiply(Word48::from_double(3.0)).unwrap();
    }
    assert_near(-6.0, regs.a.to_double(), 1e-9);

    regs.a = Word48::from_double(6.0);
    {
        let mut alu = Alu::new(&mut regs);
        alu.divide(Word48::from_double(3.0)).unwrap();
    }
    assert_near(2.0, regs.a.to_double(), 1e-9);

    regs.a = Word48::from_double(1.0);
    {
        let mut alu = Alu::new(&mut regs);
        alu.divide(Word48::from_double(4.0)).unwrap();
    }
    assert_near(0.25, regs.a.to_double(), 1e-9);
}

#[test]
fn alu_division_by_zero_overflow_and_normalization() {
    let mut regs = TestRegisters {
        a: Word48::from_double(1.0),
        y: Word48::ZERO,
        r: 0,
    };
    {
        let mut alu = Alu::new(&mut regs);
        let err = alu.divide(Word48::ZERO).unwrap_err();
        assert!(err.is_processor_message("Division by zero"));
    }

    regs.a = Word48::from_octal("7750000000000000");
    let value = regs.a;
    {
        let mut alu = Alu::new(&mut regs);
        let err = alu.add(value, false, false).unwrap_err();
        assert!(err.is_processor_message("Arithmetic overflow"));
    }

    // Denormal word: exponent 65, mantissa 0.125 => normalized to 0.25.
    regs = TestRegisters {
        a: Word48::new((65u64 << 41) | (1u64 << 37)),
        y: Word48::ZERO,
        r: 0,
    };
    {
        let mut alu = Alu::new(&mut regs);
        alu.add(Word48::ZERO, false, false).unwrap();
    }
    assert_near(0.25, regs.a.to_double(), 1e-12);
}

#[test]
fn mapped_memory_legacy_address_zero_and_control_bits() {
    let mut memory = MappedMemory::new();
    assert_eq!(32768, memory.size());
    assert_eq!(Word48::ZERO, memory.read(0).unwrap());
    let err = memory.fetch(0).unwrap_err();
    assert!(err.is_processor_message("Jump to zero"));

    let five = Word48::from_octal("4152000000000000");
    memory.write(0, five).unwrap();
    assert_eq!(five, memory.read(0).unwrap());
    assert!(memory.fetch(0).is_err());

    let payload = Word48::from_octal("1234567012345670");
    memory.write(1, payload).unwrap();
    assert_eq!(payload.value(), memory.fetch(1).unwrap());
    memory.write(0x8001, Word48::from_octal("0000000000000007")).unwrap();
    assert_eq!(7, memory.read(1).unwrap().value());

    let formed = MemoryWord50::form(five, false, false);
    assert!(formed.has_valid_operand_control());
    assert!(formed.has_valid_instruction_control(false));
    assert!(formed.has_valid_instruction_control(true));
    assert!(!MemoryWord50::default().has_valid_operand_control());
    assert!(!MemoryWord50::form(Word48::ZERO, true, false).has_valid_operand_control());
}

#[test]
fn mapped_memory_128k_rp_rz_panel_and_faults() {
    let mut memory = MappedMemory::with_physical_words(128 * 1024).unwrap();
    assert_eq!(131072, memory.size());
    assert_eq!(128, memory.physical_page_count());

    memory.reset_assignment_and_protection();
    memory
        .import_assignment_group(0, Word48::new(5 | (6 << 5) | (7 << 10) | (8 << 15)))
        .unwrap();
    assert_eq!(5, memory.get_physical_page(0).unwrap());
    assert_eq!(6, memory.get_physical_page(1).unwrap());
    assert_eq!(7, memory.get_physical_page(2).unwrap());
    assert_eq!(8, memory.get_physical_page(3).unwrap());
    let translated = memory
        .resolve_instruction(1024 + 3, false, false)
        .unwrap();
    assert_eq!(MemoryAddressKind::PhysicalMemory, translated.kind);
    assert_eq!(6 * 1024 + 3, translated.address);
    memory.set_physical_page(2, 0).unwrap();
    let err = memory
        .resolve_instruction(2048, false, false)
        .unwrap_err();
    assert!(matches!(err, CoreError::MemoryProtection(_)));

    memory.reset_assignment_and_protection();
    memory.assignment_blocked = false;
    memory.protection_blocked = false;
    memory.set_physical_page(1, 1).unwrap();
    memory.set_physical_page(2, 2).unwrap();
    let operand = Word48::from_octal("4152000000000000");
    memory.store_command(1024, operand).unwrap();
    memory
        .import_protection_group(0, Word48::new(1u64 << 22))
        .unwrap();
    assert_eq!(1, (memory.operand_protection_mask() >> 2) & 1);
    assert_eq!(operand, memory.read_operand(1024).unwrap());
    let err = memory.read_operand(2048).unwrap_err();
    assert!(matches!(err, CoreError::MemoryProtection(_)));

    memory.reset_assignment_and_protection();
    let panel_word = Word48::from_octal("1234567012345670");
    memory
        .set_panel(1, MemoryWord50::form(panel_word, false, false))
        .unwrap();
    assert_eq!(panel_word, memory.get_panel(1).unwrap().data());
    let panel = memory
        .resolve_operand(1, false, true, true, true)
        .unwrap();
    assert_eq!(MemoryAddressKind::PanelRegister, panel.kind);
    assert_eq!(panel_word, memory.read(1).unwrap());

    memory.reset_assignment_and_protection();
    memory.assignment_blocked = false;
    memory.protection_blocked = true;
    memory.set_physical_page(3, 3).unwrap();
    memory
        .physical_memory
        .write_raw(0x3000, MemoryWord50::new(1u64 << 24).unwrap())
        .unwrap();
    let err = memory.fetch_instruction(0x3000, false).unwrap_err();
    assert!(matches!(err, CoreError::MemoryControl(_)));
    let fault = memory.last_fault().unwrap();
    assert_eq!(MemoryFaultSource::PhysicalMemory, fault.source);
    assert_eq!(MemoryAccessKind::InstructionLeft, fault.access);
}

#[test]
fn hardware_timeline_ordering_cancellation_and_monotonicity() {
    let mut timeline = HardwareTimeline::new();
    let log = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    {
        let log20 = log.clone();
        timeline
            .schedule_at(HardwareInstant::new(20), move || {
                log20.borrow_mut().push("t20".into())
            })
            .unwrap();
        let log10a = log.clone();
        timeline
            .schedule_at(HardwareInstant::new(10), move || {
                log10a.borrow_mut().push("t10-a".into())
            })
            .unwrap();
        let log10b = log.clone();
        timeline
            .schedule_at(HardwareInstant::new(10), move || {
                log10b.borrow_mut().push("t10-b".into())
            })
            .unwrap();
    }
    timeline.advance_to(HardwareInstant::new(30)).unwrap();
    assert_eq!("t10-a,t10-b,t20", log.borrow().join(","));
    assert_eq!(30, timeline.now().nanoseconds);

    let cancelled_timeline = std::cell::RefCell::new(HardwareTimeline::new());
    let fired = std::rc::Rc::new(std::cell::RefCell::new(Vec::<i32>::new()));
    let cancelled = {
        let fired = fired.clone();
        cancelled_timeline
            .borrow_mut()
            .schedule_at(HardwareInstant::new(5), move || fired.borrow_mut().push(1))
            .unwrap()
    };
    let active = {
        let fired = fired.clone();
        cancelled_timeline
            .borrow_mut()
            .schedule_at(HardwareInstant::new(10), move || fired.borrow_mut().push(2))
            .unwrap()
    };
    assert!(cancelled_timeline.borrow_mut().cancel(cancelled));
    assert!(!cancelled_timeline.borrow_mut().cancel(cancelled));
    cancelled_timeline
        .borrow_mut()
        .advance_to(HardwareInstant::new(20))
        .unwrap();
    assert_eq!("2", fired.borrow().iter().map(|v| v.to_string()).collect::<Vec<_>>().join(","));
    assert!(!cancelled_timeline.borrow_mut().cancel(active));

    let mut foreign_timeline = HardwareTimeline::new();
    let foreign = foreign_timeline
        .schedule_at(HardwareInstant::new(1), || {})
        .unwrap();
    assert!(!cancelled_timeline.borrow_mut().cancel(foreign));

    let mut monotonic = HardwareTimeline::with_initial_time(HardwareInstant::new(100));
    assert!(monotonic.advance_to(HardwareInstant::new(99)).is_err());
    assert!(monotonic.schedule_at(HardwareInstant::new(99), || {}).is_err());
    monotonic
        .schedule_at(HardwareInstant::new(100), || {})
        .unwrap();
    monotonic.advance_to(HardwareInstant::new(100)).unwrap();
    assert_eq!(100, monotonic.now().nanoseconds);
}

#[test]
fn dubna_profile_executes_add_and_stop() {
    let mut memory = MappedMemory::new();
    memory
        .write(0x200, Word48::from_double(3.0))
        .unwrap();
    let word = InstructionCodec::encode_word(
        DecodedInstruction::new(0, Opcode::A_PLUS_X, 0x200, InstructionFormat::Short),
        DecodedInstruction::new(0, Opcode::STOP, 0, InstructionFormat::Long),
    )
    .unwrap();
    memory.write(0x100, Word48::new(word)).unwrap();
    let mut cpu = Processor::new(memory, ProcessorProfile::Dubna).unwrap();
    cpu.set_a(Word48::from_double(2.0));
    cpu.start_at(0x100);
    assert!(!cpu.step().unwrap());
    assert_near(5.0, cpu.a().to_double(), 1e-9);
    assert!(cpu.right_instruction());
    assert!(cpu.step().unwrap());
    assert_eq!(Besm6Timing::cost_ns(Opcode::A_PLUS_X), 200);
    assert_eq!(Besm6Timing::cost_ns(Opcode::STOP), 700);
}

#[test]
fn supervisor_profile_routes_extracode_to_guest_vector() {
    let memory = MappedMemory::with_physical_words(128 * 1024).unwrap();
    let mut cpu = Processor::new(memory, ProcessorProfile::Supervisor).unwrap();
    let half = InstructionCodec::encode_half(DecodedInstruction::new(
        0,
        Opcode::new(0x2F),
        0x10,
        InstructionFormat::Short,
    ))
    .unwrap();
    cpu.memory_mut()
        .store_command(0x100, Word48::new((half as u64) << 24))
        .unwrap();
    cpu.start_at(0x100);
    assert!(!cpu.step().unwrap());
    let supervisor = cpu.supervisor().unwrap();
    assert_eq!(SupervisorMode::EXTRACODE, supervisor.mode());
    assert_eq!(0x16F, cpu.k());
    assert_eq!(0x10, cpu.get_m(14));
    assert_eq!(0x407, supervisor.saved_flags());
    let snapshot = supervisor.snapshot(cpu.state());
    assert_eq!(0x101, snapshot.special_registers[10]);
    assert!(!cpu.right_instruction());
}

#[test]
fn supervisor_illegal_instruction_enters_internal_interrupt_vector() {
    let mut memory = MappedMemory::new();
    let mut state = ProcessorState::new();
    let mut supervisor = SupervisorControl::new(&mut memory);
    // Clear stop-on-interrupt flags so the fault enters the guest handler
    // instead of raising SupervisorHaltException.
    supervisor
        .set_status(
            &mut memory,
            ControlUnitStatus::from_known_flags(ControlUnitFlags(0x403)),
        );
    supervisor
        .set_mode(&mut memory, SupervisorMode::MATHEMATICAL)
        .unwrap();

    let half = InstructionCodec::encode_half(DecodedInstruction::new(
        0,
        Opcode::MOD,
        0x10,
        InstructionFormat::Short,
    ))
    .unwrap();
    memory
        .store_command(0x100, Word48::new((half as u64) << 24))
        .unwrap();
    state.set_k(0x100);

    assert!(!execute_step(&mut state, &mut memory, Some(&mut supervisor)).unwrap());
    assert_eq!(0x140, state.k());
    assert_eq!(SupervisorMode::INTERRUPT, supervisor.mode());
    assert_eq!(1u64 << 12, supervisor.internal_interrupts());
    assert_eq!(0x503, supervisor.saved_flags());
    let snapshot = supervisor.snapshot(&state);
    assert_eq!(0x100, snapshot.special_registers[11]);
    assert!(!state.is_right_half());
}

#[test]
fn supervisor_control_status_and_modifiers() {
    let mut memory = MappedMemory::with_physical_words(128 * 1024).unwrap();
    let mut state = ProcessorState::new();
    let mut supervisor = SupervisorControl::new(&mut memory);
    assert_eq!(SupervisorMode::EXTRACODE, supervisor.mode());
    assert!(supervisor.status().assignment_blocked());
    assert!(supervisor.status().protection_blocked());

    supervisor.write_modifier(&mut state, &mut memory, 5, 0x1234).unwrap();
    assert_eq!(0x1234, state.m()[5]);
    assert_eq!(0x1234, supervisor.read_modifier(&state, 5).unwrap());
    assert_eq!(0, supervisor.read_modifier(&state, 0).unwrap());

    // M17 controls and address-control PA/SA update.
    supervisor
        .write_modifier(&mut state, &mut memory, 17, 0x003)
        .unwrap();
    assert!(memory.assignment_blocked());
    assert!(memory.protection_blocked());
    let updated = supervisor
        .status()
        .with_supervisor_address_controls(0x401)
        .unwrap();
    supervisor.set_status(&mut memory, updated);
    assert_eq!(0x401, supervisor.status().encoded_controls());

    // Return word / exchange register layout for an extracode entry.
    supervisor
        .enter_extracode(&mut state, &mut memory, 0x2F, 0x10, 0x101)
        .unwrap();
    assert_eq!(0x16F, state.k());
    assert_eq!(0x10, state.m()[14]);
    assert_eq!(0x101, supervisor.snapshot(&state).special_registers[10]);
}
