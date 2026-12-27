//! Minimal supervisor peripheral controller for native OS Dubna boot and
//! card jobs: drums/disks, parallel console, serial multiplexer, АЦПУ,
//! ВУ card reader, timer, and interrupts. Magnetic tape controllers are
//! present only as offline stubs.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};

use crate::arch::memory_word50::MemoryWord50;
use crate::arch::traits::ISupervisorIo;
use crate::arch::word48::Word48;
use crate::devices::native_encoding;
use crate::error::CoreError;
use crate::memory::MappedMemory;

pub const ZONE_WORDS: usize = 1032;
pub const FORMATTED_DISK_ZONES: usize = 1015;
pub const CHANNEL3_FREE: u64 = 1 << 28;
pub const CHANNEL4_FREE: u64 = 1 << 27;
pub const PANEL_REQUEST_INTERRUPT: u64 = 1 << 31;
pub const TIMER_INTERRUPT: u64 = 1 << 39;
pub const SLOW_CLOCK_INTERRUPT: u64 = 1 << 9;
pub const PERIPHERAL_INTERRUPT: u64 = 1 << 36;
pub const DRUM1_FREE: u64 = 1 << 45;
pub const DRUM2_FREE: u64 = 1 << 44;
pub const SERIAL_INTERRUPT: u64 = 1 << 18;
pub const SERIAL_INPUT_START: u64 = 1 << 30;

const WIRED_INTERRUPTS: u64 = (3u64 << 44) | (15u64 << 32) | (31u64 << 24);
const WIRED_PERIPHERAL: u32 = (3u32 << 20) | (15u32 << 14);
const PAGE_MODE: u32 = 1 << 18;
const READ_OPERATION: u32 = 1 << 17;
const SYSTEM_DATA_ONLY: u32 = 1 << 20;
const GOOD_STATUS: u32 = 0x300100;
const ES_STATUS_NOT_READY: u32 = 0x200;
const CONSOLE_TYPING_TICKS: u64 = 100_000;
pub const FUNCTIONAL_TICK_NS: u64 = 250;

const VU1_NOT_READY: u32 = 1 << 23;
const VU1_FEED: u32 = 1 << 22;
const VU1_MAY_START: u32 = 1 << 21;
const VU1_END: u32 = 1 << 21;
const VU2_END: u32 = 1 << 20;
const VU1_SYNC: u64 = 1 << 43;
const VU2_SYNC: u64 = 1 << 42;

const MG_OFFLINE_STATUS: u32 = 0xFF00;
const MG_CLEAR_INTERRUPT: u32 = 0x800000;

struct ScheduledIoEvent {
    time: u64,
    id: u64,
    callback: Box<dyn FnMut(&mut SupervisorIoController)>,
}

impl PartialEq for ScheduledIoEvent {
    fn eq(&self, other: &Self) -> bool {
        self.time == other.time && self.id == other.id
    }
}

impl Eq for ScheduledIoEvent {}

impl PartialOrd for ScheduledIoEvent {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ScheduledIoEvent {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .time
            .cmp(&self.time)
            .then_with(|| other.id.cmp(&self.id))
    }
}

#[derive(Clone, Copy)]
enum MediaTarget {
    Disk(usize),
    Drum(usize),
}

enum PendingDma {
    WriteWords {
        address: u32,
        words: Vec<MemoryWord50>,
    },
    ReadWords {
        source: u32,
        target: MediaTarget,
        offset: usize,
        count: usize,
    },
}

#[derive(Clone)]
struct DiskImage {
    words: Vec<MemoryWord50>,
    read_only: bool,
}

struct Channel {
    command: u32,
    memory: u32,
    unit: i32,
    group: i32,
    format: bool,
    zone: usize,
    half: usize,
    status: u32,
    pending: Option<u64>,
}

impl Channel {
    fn new(unit: i32) -> Self {
        Self {
            command: 0,
            memory: 0,
            unit,
            group: 0,
            format: false,
            zone: 0,
            half: 0,
            status: 0,
            pending: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum VuState {
    Idle,
    Starting,
    Column,
    Tail,
    Tail2,
}

struct VuReader {
    cards: Vec<[u16; native_encoding::CARD_COLUMNS]>,
    position: usize,
    image: [u16; native_encoding::CARD_COLUMNS],
    column: usize,
    register: u32,
    state: VuState,
    next: VuState,
    held: bool,
    pending: Option<u64>,
}

impl VuReader {
    fn new() -> Self {
        Self {
            cards: Vec::new(),
            position: 0,
            image: [0u16; native_encoding::CARD_COLUMNS],
            column: 0,
            register: 0,
            state: VuState::Idle,
            next: VuState::Idle,
            held: false,
            pending: None,
        }
    }
}

struct Printer {
    connected: bool,
    es: bool,
    running: bool,
    character: i32,
    feed: i32,
    rampup: u64,
    rampup_slow: bool,
    length: i32,
    overprints: i32,
    strikes: [[u8; 10]; 128],
    pending: Option<u64>,
}

impl Printer {
    fn new() -> Self {
        Self {
            connected: false,
            es: false,
            running: false,
            character: 0,
            feed: 0,
            rampup: 0,
            rampup_slow: false,
            length: 0,
            overprints: 0,
            strikes: [[0u8; 10]; 128],
            pending: None,
        }
    }
}

struct SerialLine {
    connected: bool,
    output_stage: i32,
    output: u8,
    input_stage: i32,
    input_byte: u8,
    input: VecDeque<u8>,
}

impl SerialLine {
    fn new() -> Self {
        Self {
            connected: false,
            output_stage: 0,
            output: 0,
            input_stage: 0,
            input_byte: 0,
            input: VecDeque::new(),
        }
    }
}

struct MgController {
    op: u32,
    dev: i32,
    memory: i32,
    format: i32,
    last_moving: i32,
    status: u32,
    mask_done: u64,
    mask_free: u64,
    mask_fail: u32,
    armed: bool,
    es: bool,
    es_error: i32,
    es_count: i32,
}

impl MgController {
    fn new(controller: usize) -> Self {
        Self {
            op: 0,
            dev: 0,
            memory: 0,
            format: 0,
            last_moving: -1,
            status: MG_OFFLINE_STATUS,
            mask_done: 1u64 << (35 - controller),
            mask_free: if controller == 3 { 1 << 25 } else { 1 << 26 },
            mask_fail: if controller == 3 { 2 } else { 4 },
            armed: false,
            es: false,
            es_error: 0,
            es_count: 0,
        }
    }
}

pub struct SupervisorIoController {
    memory_capacity_words: u32,
    interrupts: u64,
    external_interrupt_mask: u64,
    peripheral: u32,
    peripheral_mask: u32,
    panel_tableau: u32,
    ready: u32,
    ready2: u32,
    completion_delay_ticks: u64,

    now_ns: u64,
    event_heap: BinaryHeap<ScheduledIoEvent>,
    event_times: HashMap<u64, u64>,
    cancelled_events: HashSet<u64>,
    next_event_id: u64,

    pending_dma: Vec<PendingDma>,
    error: Option<String>,

    console_output_handler: Option<Box<dyn FnMut(i32, u8)>>,
    serial_output_handler: Option<Box<dyn FnMut(i32, u8)>>,
    printer_output_handler: Option<Box<dyn FnMut(i32, Vec<Vec<u8>>)>>,

    // Timer
    timer: Option<u64>,
    timer_period: u64,
    include_slow_clock: bool,
    timer_pulses: u32,

    // Parallel console
    console_input: [u8; 2],
    console_connected: [bool; 2],
    console_pending: [Option<u64>; 2],
    console_input_queue: [VecDeque<u8>; 2],
    console_typing: [Option<u64>; 2],
    console_type_ticks: [u64; 2],

    // Serial multiplexer
    serial_clock: Option<u64>,
    serial_period: u64,
    serial_lines: Vec<SerialLine>,
    serial_out: u32,
    serial_in: u32,

    // Card reader
    vu_readers: [VuReader; 2],
    card_column_ticks: u64,

    // Printer
    printers: [Printer; 2],
    printer_pulse_ticks: Option<u64>,
    printer_zero_ticks: Option<u64>,
    printer_slow_start_ticks: u64,
    printer_fast_start_ticks: u64,

    // Disk / drum
    disks: Vec<Option<DiskImage>>,
    drums: [Option<DiskImage>; 2],
    drum_pending: [Option<u64>; 2],
    disk_release_pending: [Option<u64>; 2],
    channels: [Channel; 2],
    disk_errors: u32,
    drum_errors: u32,
    ms_drums_from_disk: bool,
    ms_disk_unit: i32,
    ms_disk_preblocks: i32,
    ms_drum_image_drum: Option<usize>,

    // MG stubs
    mg_controllers: Vec<MgController>,
    mg_fail: u32,

    completed_transfers_count: i32,
    completed_drum_transfers_count: i32,
    completed_header_reads_count: i32,
}

impl SupervisorIoController {
    pub fn new(memory_capacity_words: u32) -> Self {
        let mut disks = Vec::with_capacity(64);
        for _ in 0..64 {
            disks.push(None);
        }
        let mut mg_controllers = Vec::with_capacity(4);
        for index in 0..4 {
            mg_controllers.push(MgController::new(index));
        }
        let mut serial_lines = Vec::with_capacity(24);
        for _ in 0..24 {
            serial_lines.push(SerialLine::new());
        }
        Self {
            memory_capacity_words,
            interrupts: 0,
            external_interrupt_mask: 0,
            peripheral: 0,
            peripheral_mask: 0,
            panel_tableau: 0,
            ready: 3u32 << 18,
            ready2: (1u32 << 23) | (1u32 << 19),
            completion_delay_ticks: 20,
            now_ns: 0,
            event_heap: BinaryHeap::new(),
            event_times: HashMap::new(),
            cancelled_events: HashSet::new(),
            next_event_id: 0,
            pending_dma: Vec::new(),
            error: None,
            console_output_handler: None,
            serial_output_handler: None,
            printer_output_handler: None,
            timer: None,
            timer_period: 0,
            include_slow_clock: false,
            timer_pulses: 0,
            console_input: [0; 2],
            console_connected: [false; 2],
            console_pending: [None; 2],
            console_input_queue: [VecDeque::new(), VecDeque::new()],
            console_typing: [None; 2],
            console_type_ticks: [CONSOLE_TYPING_TICKS; 2],
            serial_clock: None,
            serial_period: 0,
            serial_lines,
            serial_out: 0,
            serial_in: 0,
            vu_readers: [VuReader::new(), VuReader::new()],
            card_column_ticks: 5_000,
            printers: [Printer::new(), Printer::new()],
            printer_pulse_ticks: None,
            printer_zero_ticks: None,
            printer_slow_start_ticks: 100_000,
            printer_fast_start_ticks: 1_000,
            disks,
            drums: [None, None],
            drum_pending: [None, None],
            disk_release_pending: [None, None],
            channels: [Channel::new(0), Channel::new(32)],
            disk_errors: 0,
            drum_errors: 0,
            ms_drums_from_disk: false,
            ms_disk_unit: 3,
            ms_disk_preblocks: 4,
            ms_drum_image_drum: None,
            mg_controllers,
            mg_fail: 0,
            completed_transfers_count: 0,
            completed_drum_transfers_count: 0,
            completed_header_reads_count: 0,
        }
    }

    pub fn set_console_output_handler(&mut self, handler: Box<dyn FnMut(i32, u8)>) {
        self.console_output_handler = Some(handler);
    }

    pub fn set_serial_output_handler(&mut self, handler: Box<dyn FnMut(i32, u8)>) {
        self.serial_output_handler = Some(handler);
    }

    pub fn set_printer_output_handler(&mut self, handler: Box<dyn FnMut(i32, Vec<Vec<u8>>)>) {
        self.printer_output_handler = Some(handler);
    }

    pub fn take_error(&mut self) -> Option<String> {
        self.error.take()
    }

    fn set_error(&mut self, message: impl Into<String>) {
        if self.error.is_none() {
            self.error = Some(message.into());
        }
    }

    pub fn completed_transfers(&self) -> i32 {
        self.completed_transfers_count
    }

    pub fn completed_drum_transfers(&self) -> i32 {
        self.completed_drum_transfers_count
    }

    // The counters are kept as fields below; these helper methods exist for
    // readability in the session summary.
    fn raise_completed_transfers(&mut self) {
        self.completed_transfers_count += 1;
    }

    fn raise_completed_drum_transfers(&mut self) {
        self.completed_drum_transfers_count += 1;
    }

    // Fields appended through helper accessors above.
    pub fn set_completion_delay_ticks(&mut self, value: u64) -> Result<(), CoreError> {
        if value == 0 {
            return Err(CoreError::invalid_argument(
                "Completion delay must be positive.",
            ));
        }
        self.completion_delay_ticks = value;
        Ok(())
    }

    pub fn set_card_column_ticks(&mut self, value: u64) -> Result<(), CoreError> {
        if value == 0 {
            return Err(CoreError::invalid_argument(
                "Card column delay must be positive.",
            ));
        }
        self.card_column_ticks = value;
        Ok(())
    }

    pub fn set_printer_pulse_ticks(&mut self, value: u64) -> Result<(), CoreError> {
        if value == 0 {
            return Err(CoreError::invalid_argument(
                "Printer pulse delay must be positive.",
            ));
        }
        self.printer_pulse_ticks = Some(value);
        Ok(())
    }

    pub fn set_printer_zero_ticks(&mut self, value: u64) -> Result<(), CoreError> {
        if value == 0 {
            return Err(CoreError::invalid_argument(
                "Printer zero delay must be positive.",
            ));
        }
        self.printer_zero_ticks = Some(value);
        Ok(())
    }

    pub fn printer_pulse_ticks(&self) -> u64 {
        self.printer_pulse_ticks.unwrap_or(1_400)
    }

    pub fn printer_zero_ticks(&self) -> u64 {
        self.printer_zero_ticks.unwrap_or(1_000)
    }

    pub fn set_printer_slow_start_ticks(&mut self, value: u64) {
        self.printer_slow_start_ticks = value;
    }

    pub fn set_printer_fast_start_ticks(&mut self, value: u64) {
        self.printer_fast_start_ticks = value;
    }

    pub fn reset(&mut self) {
        self.interrupts = 0;
        self.external_interrupt_mask = 0;
    }

    pub fn set_now(&mut self, nanoseconds: u64) {
        self.now_ns = nanoseconds;
    }

    fn schedule_ticks<F>(&mut self, ticks: u64, callback: F) -> u64
    where
        F: FnMut(&mut SupervisorIoController) + 'static,
    {
        let ticks = if ticks == 0 { 1 } else { ticks };
        let id = self.next_event_id + 1;
        self.next_event_id = id;
        let delay = ticks.saturating_mul(FUNCTIONAL_TICK_NS);
        let time = self.now_ns.saturating_add(delay);
        self.event_heap.push(ScheduledIoEvent {
            time,
            id,
            callback: Box::new(callback),
        });
        self.event_times.insert(id, time);
        id
    }

    pub fn next_scheduled_nanoseconds(&self) -> Option<u64> {
        self.event_times.values().copied().min()
    }

    fn cancel_event(&mut self, token: Option<u64>) {
        if let Some(id) = token {
            if self.event_times.remove(&id).is_some() {
                self.cancelled_events.insert(id);
            }
        }
    }

    /// Deliver all scheduled device events up to `target_ns` in time/id order.
    pub fn dispatch_events_until(&mut self, target_ns: u64) {
        loop {
            let next_time = match self.event_heap.peek() {
                Some(event) => event.time,
                None => break,
            };
            if next_time > target_ns {
                break;
            }
            let mut event = self.event_heap.pop().expect("heap peeked as non-empty");
            if self.cancelled_events.remove(&event.id) {
                continue;
            }
            if self.event_times.remove(&event.id).is_none() {
                continue;
            }
            self.now_ns = event.time;
            (event.callback)(self);
        }
        if target_ns >= self.now_ns {
            self.now_ns = target_ns;
        }
    }

    pub fn apply_pending_dma(&mut self, memory: &mut MappedMemory) -> Result<(), CoreError> {
        let ops: Vec<PendingDma> = std::mem::take(&mut self.pending_dma);
        for op in ops {
            match op {
                PendingDma::WriteWords { address, words } => {
                    for (i, word) in words.into_iter().enumerate() {
                        let target = address
                            .checked_add(i as u32)
                            .ok_or_else(|| CoreError::invalid_argument("DMA address overflow."))?;
                        memory.physical_memory.write_raw(target, word)?;
                    }
                }
                PendingDma::ReadWords {
                    source,
                    target,
                    offset,
                    count,
                } => {
                    let mut words = Vec::with_capacity(count);
                    for i in 0..count {
                        let address = source
                            .checked_add(i as u32)
                            .ok_or_else(|| CoreError::invalid_argument("DMA address overflow."))?;
                        words.push(memory.physical_memory.read_raw(address)?);
                    }
                    self.write_media_words(target, offset, &words)?;
                }
            }
        }
        Ok(())
    }

    fn read_media_words(
        &self,
        target: MediaTarget,
        offset: usize,
        count: usize,
    ) -> Result<Vec<MemoryWord50>, CoreError> {
        let words = match target {
            MediaTarget::Disk(unit) => self
                .disks
                .get(unit)
                .and_then(|disk| disk.as_ref())
                .map(|disk| disk.words.as_slice()),
            MediaTarget::Drum(controller) => self
                .drums
                .get(controller)
                .and_then(|drum| drum.as_ref())
                .map(|drum| drum.words.as_slice()),
        }
        .ok_or_else(|| CoreError::invalid_operation("Selected media is not attached."))?;
        let end = offset
            .checked_add(count)
            .ok_or_else(|| CoreError::invalid_argument("Media offset overflow."))?;
        if end > words.len() {
            return Err(CoreError::invalid_argument(
                "Media transfer range is outside the image.",
            ));
        }
        Ok(words[offset..end].to_vec())
    }

    fn write_media_words(
        &mut self,
        target: MediaTarget,
        offset: usize,
        words: &[MemoryWord50],
    ) -> Result<(), CoreError> {
        let media = match target {
            MediaTarget::Disk(unit) => self
                .disks
                .get_mut(unit)
                .and_then(|disk| disk.as_mut())
                .map(|disk| &mut disk.words),
            MediaTarget::Drum(controller) => self
                .drums
                .get_mut(controller)
                .and_then(|drum| drum.as_mut())
                .map(|drum| &mut drum.words),
        }
        .ok_or_else(|| CoreError::invalid_operation("Selected media is not attached."))?;
        let end = offset
            .checked_add(words.len())
            .ok_or_else(|| CoreError::invalid_argument("Media offset overflow."))?;
        if end > media.len() {
            return Err(CoreError::invalid_argument(
                "Media transfer range is outside the image.",
            ));
        }
        media[offset..end].copy_from_slice(words);
        Ok(())
    }

    pub fn read_register(&mut self, register: u32) -> Word48 {
        if register == 31 || register == 159 {
            Word48::new(self.interrupts)
        } else {
            self.set_error(format!(
                "Unsupported supervisor register read: {register}."
            ));
            Word48::ZERO
        }
    }

    pub fn write_register(&mut self, register: u32, value: Word48) {
        match register {
            29 => {}
            30 => self.external_interrupt_mask = value.value(),
            31 => {
                self.interrupts &= value.value() | WIRED_INTERRUPTS;
            }
            _ => {
                self.set_error(format!(
                    "Unsupported supervisor register write: {register}."
                ));
            }
        }
    }

    pub fn raise_interrupts(&mut self, bits: u64) {
        self.interrupts |= bits & Word48::MASK48;
    }

    pub fn latch_peripheral_interrupt(&mut self) {
        if (self.peripheral & self.peripheral_mask) != 0 {
            self.interrupts |= PERIPHERAL_INTERRUPT;
        }
    }

    pub fn pending_external_interrupts(&self) -> u64 {
        self.interrupts & self.external_interrupt_mask
    }

    pub fn pending_peripheral_interrupt(&self) -> bool {
        (self.peripheral & self.peripheral_mask) != 0
    }

    pub fn ext32_enabled(&self) -> bool {
        true
    }

    pub fn read_device(&mut self, address: u32) -> Word48 {
        let port = address & 0x8FF;
        let value: u64 = match port {
            2048 => 0,
            2051 | 2052 => self.channels[(port - 2051) as usize].status as u64,
            2058 => self.es_count_register() as u64,
            2060 | 2061 => 0,
            2072 => (self.peripheral & 0xFFF000) as u64,
            2073 => self.ready as u64,
            2076 => ((self.peripheral & 0xFFF) | 0x1F) as u64,
            2077 => (self.disk_errors | self.drum_errors | self.mg_fail) as u64,
            2071 => 0,
            2104 | 2105 => ES_STATUS_NOT_READY as u64,
            2112 => self.serial_in as u64,
            2114 => self.ready2 as u64,
            2115..=2118 => self.mg_state((port - 2115) as usize) as u64,
            2119 => 0,
            2125 => self.es_status_register() as u64,
            2127 => self.es_errors_register() as u64,
            2147 => 0,
            2152 => self.read_vu_register(0),
            2155 => 1u64 << 19,
            2156 => self.read_vu_register(1),
            2160..=2167 => 0xFFFFF,
            2168..=2171 => 0,
            2176..=2207 => 0,
            2172 | 2173 => self.read_console_input((port - 2172) as usize),
            2175 => self.panel_tableau as u64,
            2054 | 2055 | 2144..=2159 => {
                self.set_error(format!(
                    "Unimplemented supervisor device address: octal {:o}.",
                    address
                ));
                0
            }
            _ => {
                self.set_error(format!(
                    "Unsupported supervisor device read: octal {:o}.",
                    address
                ));
                0
            }
        };
        Word48::new(value)
    }

    pub fn write_device(&mut self, address: u32, value: Word48) {
        let port = address & 0x8FF;
        let command = value.value() as u32;
        match port {
            0 => {}
            1 | 2 => self.transfer_drum((port - 1) as usize, command),
            3 | 4 => self.setup_disk((port - 3) as usize, command),
            5 | 6 => self.mg_io((port - 3) as usize, command),
            8 | 9 => {}
            12 | 13 => self.control_printer((port - 12) as usize, command & 15),
            104 | 105 => self.control_card_reader((port - 104) as usize, command & 0x1F),
            19 | 20 => self.control_disk((port - 19) as usize, command),
            22 => {}
            24 => self.peripheral &= (command & 0xFFFFFF) | WIRED_PERIPHERAL,
            25 => self.raise_interrupts(((command & 0xFFFFFF) as u64) << 24),
            28 => self.peripheral_mask = command & 0xFFFFFF,
            56 | 57 => {}
            96 => self.serial_out = command & 0xFFFFFF,
            98 => self.peripheral |= command & 0xFFFFFF,
            103 => {}
            106 => {}
            107 => self.clear_mux_interface(),
            124 | 125 => self.print_console((port - 124) as i32, (command & 0xFF) as u8),
            127 => self.panel_tableau = command & 0xFFFFFF,
            97 => self.mg_format(command),
            99 => {}
            108 | 109 | 112..=119 | 120..=123 | 126 => {}
            _ => {
                if (32..=47).contains(&port) {
                    self.strike_printer(
                        if port >= 40 { 1 } else { 0 },
                        (port & 7) as i32,
                        command & 0xFFFF,
                    );
                } else if (64..=95).contains(&port) {
                    self.mg_ctl((port - 64) as usize, command);
                } else if (128..=159).contains(&port) || (2176..=2207).contains(&port) {
                    // OSA cards are disabled in this controller.
                } else {
                    self.set_error(format!(
                        "Unsupported supervisor device write: octal {:o}.",
                        address
                    ));
                }
            }
        }
    }

    pub fn check_initial_setup(&mut self, memory: &mut MappedMemory) -> Result<(), CoreError> {
        let taken = memory.physical_memory.read_raw(0x122)?.data().value();
        if (taken & (1u64 << 46)) == 0 || (taken & (1u64 << 6)) != 0 {
            return Ok(());
        }
        if (self.external_interrupt_mask & PANEL_REQUEST_INTERRUPT) == 0 {
            return Ok(());
        }
        let mgrp_copy = memory.physical_memory.read_raw(0x32D)?.data().value();
        if ((mgrp_copy >> 21) & 3) == 0 {
            memory.set_panel(6, MemoryWord50::form(Word48::new(8), false, false))?;
            memory.set_panel(4, MemoryWord50::form(Word48::new(1), false, false))?;
            memory.set_panel(
                5,
                MemoryWord50::form(Word48::new(1u64 << 21), false, false),
            )?;
        } else {
            let (day, month, year, hour, minute) = current_utc_date_time();
            let low = memory.physical_memory.read_raw(0x91)?.data().value() & 7;
            let date = ((day / 10) as u64) << 33
                | ((day % 10) as u64) << 29
                | ((month / 10) as u64) << 28
                | ((month % 10) as u64) << 24
                | ((year % 10) as u64) << 20
                | (((year / 10) % 10) as u64) << 16
                | low;
            memory
                .physical_memory
                .write_raw(0x91, MemoryWord50::form(Word48::new(date), false, false))?;
            memory.set_panel(6, MemoryWord50::form(Word48::new(14), false, false))?;
            memory.set_panel(4, MemoryWord50::form(Word48::new(0), false, false))?;
            let time = ((hour / 10) as u64) << 12
                | ((hour % 10) as u64) << 8
                | ((minute / 10) as u64) << 4
                | ((minute % 10) as u64);
            memory.set_panel(5, MemoryWord50::form(Word48::new(time), false, false))?;
        }
        self.raise_interrupts(PANEL_REQUEST_INTERRUPT);
        Ok(())
    }

    fn read_vu_register(&self, reader: usize) -> u64 {
        self.vu_readers[reader].register as u64
    }

    fn read_console_input(&self, channel: usize) -> u64 {
        self.console_input[channel] as u64
    }

    // ─── Timer ───────────────────────────────────────────────────────────

    pub fn start_timer(
        &mut self,
        period_ticks: u64,
        include_slow_clock: bool,
    ) -> Result<(), CoreError> {
        if period_ticks == 0 {
            return Err(CoreError::invalid_argument("Timer period must be positive."));
        }
        self.stop_timer();
        self.timer_period = period_ticks;
        self.include_slow_clock = include_slow_clock;
        self.timer = Some(self.schedule_ticks(period_ticks, |io| io.timer_elapsed()));
        Ok(())
    }

    pub fn stop_timer(&mut self) {
        self.cancel_event(self.timer);
        self.timer = None;
        self.timer_period = 0;
        self.include_slow_clock = false;
        self.timer_pulses = 0;
    }

    fn timer_elapsed(&mut self) {
        self.timer = None;
        let mut signals = TIMER_INTERRUPT;
        self.timer_pulses = self.timer_pulses.wrapping_add(1);
        if self.include_slow_clock && (self.timer_pulses & 3) == 0 {
            signals |= SLOW_CLOCK_INTERRUPT;
        }
        if self.timer_period != 0 {
            let period = self.timer_period;
            self.timer = Some(self.schedule_ticks(period, |io| io.timer_elapsed()));
        }
        self.raise_interrupts(signals);
    }

    // ─── Parallel Consul (Vidi) ──────────────────────────────────────────

    pub fn is_console_input_idle(&self) -> bool {
        for channel in 0..2 {
            if !self.console_input_queue[channel].is_empty()
                || self.console_typing[channel].is_some()
            {
                return false;
            }
            if (self.peripheral & (1u32 << (11 - channel))) != 0 {
                return false;
            }
        }
        true
    }

    pub fn type_console_text(
        &mut self,
        channel: i32,
        text: &str,
        char_ticks: u64,
    ) -> Result<(), CoreError> {
        if !(0..=1).contains(&channel) {
            return Err(CoreError::invalid_argument(
                "Console channel must be in range 0-1.",
            ));
        }
        if char_ticks == 0 {
            return Err(CoreError::invalid_argument(
                "Console character delay must be positive.",
            ));
        }
        let channel = channel as usize;
        for character in text.chars() {
            let code = to_console_byte(character);
            if code >= 0 {
                self.console_input_queue[channel].push_back(code as u8);
            }
        }
        self.console_type_ticks[channel] = char_ticks;
        self.schedule_console_typing(channel);
        Ok(())
    }

    fn schedule_console_typing(&mut self, channel: usize) {
        if self.console_typing[channel].is_some()
            || self.console_input_queue[channel].is_empty()
        {
            return;
        }
        let ticks = self.console_type_ticks[channel];
        let token = self.schedule_ticks(ticks, move |io| io.console_typing_elapsed(channel));
        self.console_typing[channel] = Some(token);
    }

    fn console_typing_elapsed(&mut self, channel: usize) {
        self.console_typing[channel] = None;
        if self.console_input_queue[channel].is_empty() {
            return;
        }
        let pending = 1u32 << (11 - channel);
        if (self.peripheral & pending) != 0 {
            self.schedule_console_typing(channel);
            return;
        }
        let value = self.console_input_queue[channel]
            .pop_front()
            .expect("queue checked as non-empty");
        let _ = self.receive_console(channel as i32, value);
        if !self.console_input_queue[channel].is_empty() {
            self.schedule_console_typing(channel);
        }
    }

    pub fn receive_console(&mut self, channel: i32, seven_bit_code: u8) -> Result<(), CoreError> {
        if !(0..=1).contains(&channel) {
            return Err(CoreError::invalid_argument(
                "Console channel must be in range 0-1.",
            ));
        }
        if seven_bit_code > 127 {
            return Err(CoreError::invalid_argument(
                "Console code must be seven-bit.",
            ));
        }
        let channel = channel as usize;
        if !self.console_connected[channel] {
            return Err(CoreError::invalid_operation("Parallel console is disconnected."));
        }
        let code = match seven_bit_code {
            13 | 10 => 0x03,
            0x7F => 0x08,
            other => other,
        };
        let odd = (code.count_ones() & 1) != 0;
        self.console_input[channel] = if odd { code | 0x80 } else { code };
        self.peripheral |= 1u32 << (11 - channel);
        Ok(())
    }

    fn print_console(&mut self, channel: i32, value: u8) {
        if !(0..=1).contains(&channel) {
            return;
        }
        let channel = channel as usize;
        if !self.console_connected[channel] {
            return;
        }
        if self.console_pending[channel].is_some() {
            self.set_error("Parallel console output is already pending.");
            return;
        }
        if let Some(handler) = self.console_output_handler.as_mut() {
            handler(channel as i32, value & 127);
        }
        let delay = self.completion_delay_ticks;
        let token = self.schedule_ticks(delay, move |io| {
            io.console_pending[channel] = None;
            io.peripheral |= 1u32 << (9 - channel);
        });
        self.console_pending[channel] = Some(token);
    }

    pub fn configure_console(
        &mut self,
        channel: i32,
        connected: bool,
    ) -> Result<(), CoreError> {
        if !(0..=1).contains(&channel) {
            return Err(CoreError::invalid_argument(
                "Console channel must be in range 0-1.",
            ));
        }
        let channel = channel as usize;
        self.cancel_event(self.console_pending[channel]);
        self.console_pending[channel] = None;
        self.console_connected[channel] = connected;
        self.console_input[channel] = 0;
        let console_ready = 1u32 << (7 - channel * 2);
        if connected {
            self.ready2 |= (1 << 7) | (1 << 5);
        } else {
            self.ready2 &= !console_ready;
        }
        self.peripheral &= !((1u32 << (9 - channel)) | (1u32 << (11 - channel)));
        if connected {
            self.peripheral |= (1 << 9) | (1 << 8);
        }
        Ok(())
    }

    // ─── Serial multiplexer ──────────────────────────────────────────────

    pub fn configure_serial_terminal(
        &mut self,
        line: i32,
        connected: bool,
    ) -> Result<(), CoreError> {
        if !(1..=24).contains(&line) {
            return Err(CoreError::invalid_argument(
                "Serial line must be in range 1-24.",
            ));
        }
        let state = &mut self.serial_lines[(line - 1) as usize];
        state.connected = connected;
        state.output_stage = 0;
        state.input_stage = 0;
        state.output = 0;
        state.input.clear();
        self.serial_in &= !(1u32 << (24 - line));
        Ok(())
    }

    pub fn receive_serial(&mut self, line: i32, codes: &[u8]) -> Result<(), CoreError> {
        if !(1..=24).contains(&line) {
            return Err(CoreError::invalid_argument(
                "Serial line must be in range 1-24.",
            ));
        }
        let state = &mut self.serial_lines[(line - 1) as usize];
        if !state.connected {
            return Err(CoreError::invalid_operation("Serial terminal is disconnected."));
        }
        for value in codes {
            if *value > 127 {
                return Err(CoreError::invalid_argument(
                    "Serial code must be seven-bit.",
                ));
            }
        }
        for value in codes {
            state.input.push_back(*value);
        }
        Ok(())
    }

    pub fn start_serial_clock(&mut self, period_ticks: u64) -> Result<(), CoreError> {
        if period_ticks == 0 {
            return Err(CoreError::invalid_argument(
                "Serial clock period must be positive.",
            ));
        }
        self.stop_serial_clock();
        self.serial_period = period_ticks;
        self.serial_clock = Some(self.schedule_ticks(period_ticks, |io| io.serial_clock_elapsed()));
        Ok(())
    }

    pub fn stop_serial_clock(&mut self) {
        self.cancel_event(self.serial_clock);
        self.serial_clock = None;
        self.serial_period = 0;
    }

    fn serial_clock_elapsed(&mut self) {
        self.serial_clock = None;
        if self.serial_period != 0 {
            let period = self.serial_period;
            self.serial_clock =
                Some(self.schedule_ticks(period, |io| io.serial_clock_elapsed()));
        }
        self.pulse_serial_clock();
    }

    pub fn pulse_serial_clock(&mut self) {
        self.serial_in = 0;
        for index in 0..self.serial_lines.len() {
            let connected = self.serial_lines[index].connected;
            if !connected {
                continue;
            }
            let mask = 1u32 << (23 - index);
            let bit = (self.serial_out & mask) != 0;
            if self.serial_lines[index].output_stage == 0 {
                if bit {
                    self.serial_lines[index].output_stage = 1;
                }
            } else if self.serial_lines[index].output_stage == 9 {
                if bit {
                    // Framing error: drop the byte.
                } else {
                    let value = (!self.serial_lines[index].output) & 127;
                    if let Some(handler) = self.serial_output_handler.as_mut() {
                        handler((index + 1) as i32, value);
                    }
                    self.serial_lines[index].output_stage = 0;
                    self.serial_lines[index].output = 0;
                }
            } else {
                if bit {
                    let stage = self.serial_lines[index].output_stage;
                    self.serial_lines[index].output |= 1u8 << (stage - 1);
                }
                self.serial_lines[index].output_stage += 1;
            }
            if self.serial_lines[index].input_stage == 0 {
                if let Some(value) = self.serial_lines[index].input.pop_front() {
                    self.serial_lines[index].input_byte = value;
                    self.serial_lines[index].input_stage = 1;
                    self.serial_in |= mask;
                    self.interrupts |= SERIAL_INPUT_START;
                    self.external_interrupt_mask |= SERIAL_INTERRUPT;
                }
            } else if self.serial_lines[index].input_stage <= 7 {
                let stage = self.serial_lines[index].input_stage;
                if (self.serial_lines[index].input_byte & (1u8 << (stage - 1))) == 0 {
                    self.serial_in |= mask;
                }
                self.serial_lines[index].input_stage += 1;
            } else if self.serial_lines[index].input_stage == 8 {
                if (self.serial_lines[index].input_byte.count_ones() & 1) == 0 {
                    self.serial_in |= mask;
                }
                self.serial_lines[index].input_stage += 1;
            } else if self.serial_lines[index].input_stage == 12 {
                self.serial_lines[index].input_stage = 0;
            } else {
                self.serial_lines[index].input_stage += 1;
            }
        }
        self.interrupts |= self.external_interrupt_mask & SERIAL_INTERRUPT;
    }

    pub fn is_serial_idle(&self) -> bool {
        for (index, line) in self.serial_lines.iter().enumerate() {
            if line.connected
                && (line.output_stage != 0
                    || line.input_stage != 0
                    || !line.input.is_empty()
                    || (self.serial_out & (1u32 << (23 - index))) != 0)
            {
                return false;
            }
        }
        true
    }

    pub fn clear_mux_interface(&mut self) {
        self.peripheral &= !(1u32 << 6);
        self.peripheral |= 1u32 << 5;
    }

    // ─── Card reader (ВУ) ────────────────────────────────────────────────

    pub fn attach_card_deck(&mut self, reader: i32, text: &str) -> Result<(), CoreError> {
        if !(0..=1).contains(&reader) {
            return Err(CoreError::invalid_argument(
                "Card reader must be in range 0-1.",
            ));
        }
        let reader = reader as usize;
        let cards = native_encoding::build_deck(text)?;
        self.cancel_event(self.vu_readers[reader].pending);
        {
            let state = &mut self.vu_readers[reader];
            state.pending = None;
            state.cards = cards;
            state.position = 0;
            state.image = [0u16; native_encoding::CARD_COLUMNS];
            state.column = 0;
            state.register = 0;
            state.state = VuState::Idle;
            state.next = VuState::Idle;
            state.held = false;
        }
        let shift = reader * 4;
        self.ready2 &= !(VU1_NOT_READY >> shift);
        self.ready2 |= VU1_FEED >> shift;
        Ok(())
    }

    fn control_card_reader(&mut self, reader: usize, mut command: u32) {
        let not_ready = VU1_NOT_READY >> (reader * 4);
        if (self.ready2 & not_ready) != 0 {
            return;
        }
        if (command & 0o10) != 0 {
            self.vu_readers[reader].register = 0;
            command &= !0o10u32;
        }
        match command {
            2 => {
                if self.vu_readers[reader].state == VuState::Column {
                    self.vu_readers[reader].held = true;
                }
                self.cancel_event(self.vu_readers[reader].pending);
                self.vu_readers[reader].pending = None;
                self.vu_readers[reader].state = VuState::Idle;
                self.ready2 |= VU1_MAY_START >> (reader * 4);
            }
            4 | 1 => {
                self.vu_readers[reader].state = VuState::Starting;
                self.vu_readers[reader].next = if command == 1 {
                    VuState::Starting
                } else {
                    VuState::Idle
                };
                self.ready2 &= !(VU1_MAY_START >> (reader * 4));
                self.schedule_card(reader, self.card_column_ticks);
            }
            0 => {}
            _ => {}
        }
    }

    fn schedule_card(&mut self, reader: usize, ticks: u64) {
        let token = self.schedule_ticks(ticks, move |io| io.card_event(reader));
        self.vu_readers[reader].pending = Some(token);
    }

    fn card_event(&mut self, reader: usize) {
        self.vu_readers[reader].pending = None;
        let sync = if reader == 0 { VU1_SYNC } else { VU2_SYNC };
        let end = if reader == 0 { VU1_END } else { VU2_END };
        let feed = VU1_FEED >> (reader * 4);
        match self.vu_readers[reader].state {
            VuState::Starting => {
                if !self.vu_readers[reader].held {
                    if self.vu_readers[reader].position >= self.vu_readers[reader].cards.len() {
                        self.detach_card_deck(reader);
                        return;
                    }
                    let position = self.vu_readers[reader].position;
                    let image = self.vu_readers[reader].cards[position];
                    self.vu_readers[reader].image = image;
                    self.vu_readers[reader].position = position + 1;
                }
                self.vu_readers[reader].held = false;
                self.vu_readers[reader].register = 0;
                self.vu_readers[reader].column = 0;
                self.vu_readers[reader].state = VuState::Column;
                self.interrupts |= sync;
                self.schedule_card(reader, self.card_column_ticks);
            }
            VuState::Column => {
                let position = self.vu_readers[reader].column * 2;
                let value = ((self.vu_readers[reader].image[position] as u32) << 12)
                    | self.vu_readers[reader].image[position + 1] as u32;
                self.vu_readers[reader].register = value;
                self.vu_readers[reader].column += 1;
                if self.vu_readers[reader].column >= native_encoding::CARD_COLUMNS / 2 {
                    self.vu_readers[reader].state = VuState::Tail;
                }
                self.interrupts |= sync;
                self.schedule_card(reader, self.card_column_ticks);
            }
            VuState::Tail => {
                self.peripheral |= end;
                self.vu_readers[reader].state = VuState::Tail2;
                let delay = std::cmp::max(1, self.card_column_ticks / 20);
                self.schedule_card(reader, delay);
            }
            VuState::Tail2 => {
                self.peripheral &= !end;
                self.ready2 |= feed;
                let next = self.vu_readers[reader].next;
                self.vu_readers[reader].state = next;
                if next == VuState::Starting {
                    let delay = self.card_column_ticks.saturating_mul(10);
                    self.schedule_card(reader, delay);
                }
            }
            VuState::Idle => {}
        }
    }

    fn detach_card_deck(&mut self, reader: usize) {
        self.cancel_event(self.vu_readers[reader].pending);
        self.vu_readers[reader].pending = None;
        self.vu_readers[reader].state = VuState::Idle;
        self.vu_readers[reader].cards.clear();
        self.ready2 |= VU1_NOT_READY >> (reader * 4);
        self.ready2 &= !(VU1_FEED >> (reader * 4));
    }

    // ─── АЦПУ-128 ────────────────────────────────────────────────────────

    pub fn configure_printer(
        &mut self,
        printer: i32,
        connected: bool,
        es: bool,
    ) -> Result<(), CoreError> {
        if !(0..=1).contains(&printer) {
            return Err(CoreError::invalid_argument(
                "Printer number must be in range 0-1.",
            ));
        }
        let printer = printer as usize;
        self.cancel_event(self.printers[printer].pending);
        let state = &mut self.printers[printer];
        state.pending = None;
        state.connected = connected;
        state.es = es;
        state.running = false;
        state.character = 0;
        state.feed = 0;
        state.length = 0;
        state.overprints = 0;
        state.rampup = self.printer_slow_start_ticks;
        state.rampup_slow = true;
        state.strikes = [[0; 10]; 128];
        if connected {
            self.ready &= !(1u32 << (19 - printer));
        } else {
            self.ready |= 1u32 << (19 - printer);
        }
        Ok(())
    }

    fn control_printer(&mut self, printer: usize, command: u32) {
        if !self.printers[printer].connected || self.printers[printer].es {
            return;
        }
        match command {
            1 => {
                let overprints = self.printers[printer].overprints as usize;
                let length = self.printers[printer].length as usize;
                let mut line = vec![Vec::new(); overprints];
                for overprint in 0..overprints {
                    line[overprint] = vec![0u8; length];
                    for position in 0..length {
                        line[overprint][position] = self.printers[printer].strikes[position][overprint]
                            .wrapping_sub(1);
                    }
                }
                if let Some(handler) = self.printer_output_handler.as_mut() {
                    handler(printer as i32, line);
                }
                self.printers[printer].strikes = [[0; 10]; 128];
                self.printers[printer].length = 0;
                self.printers[printer].overprints = 0;
                self.ready &= !(1u32 << (23 - printer));
                self.printers[printer].feed = 1;
            }
            4 => {
                self.printers[printer].running = true;
                self.ready &= !(1u32 << (23 - printer));
                self.printers[printer].feed = 1;
                if self.printers[printer].pending.is_none() {
                    let ticks = if self.printers[printer].rampup != 0 {
                        self.printers[printer].rampup
                    } else {
                        self.printer_pulse_ticks()
                    };
                    let token = self.schedule_ticks(ticks, move |io| io.pulse_printer(printer));
                    self.printers[printer].pending = Some(token);
                }
                self.printers[printer].rampup = 0;
            }
            2 => {
                self.printers[printer].rampup = self.printer_fast_start_ticks;
                self.printers[printer].rampup_slow = false;
                self.printers[printer].running = false;
                self.cancel_event(self.printers[printer].pending);
                self.printers[printer].pending = None;
            }
            8 | 10 => {
                self.printers[printer].rampup = self.printer_slow_start_ticks;
                self.printers[printer].rampup_slow = true;
                self.printers[printer].running = false;
                self.cancel_event(self.printers[printer].pending);
                self.printers[printer].pending = None;
            }
            _ => {
                self.set_error(format!(
                    "Unsupported printer control command: {command}."
                ));
            }
        }
    }

    fn pulse_printer(&mut self, printer: usize) {
        self.printers[printer].pending = None;
        let character_pulse = self.printers[printer].character < 96;
        if character_pulse {
            self.printers[printer].character += 1;
            self.interrupts |= 1u64 << (47 - printer);
            if self.printers[printer].feed != 0 {
                self.printers[printer].feed -= 1;
                if self.printers[printer].feed == 0 {
                    self.ready |= 1u32 << (23 - printer);
                }
            }
        } else {
            self.printers[printer].character = 0;
            self.interrupts |= 1u64 << (38 - printer);
        }
        if self.printers[printer].connected && self.printers[printer].running {
            let ticks = if character_pulse {
                self.printer_pulse_ticks()
            } else {
                self.printer_zero_ticks()
            };
            let token = self.schedule_ticks(ticks, move |io| io.pulse_printer(printer));
            self.printers[printer].pending = Some(token);
        }
    }

    fn strike_printer(&mut self, printer: usize, mut position: i32, mut mask: u32) {
        if !self.printers[printer].connected {
            return;
        }
        while mask != 0 {
            if (mask & 1) != 0 {
                let mut overprint = 0usize;
                while overprint < 10
                    && self.printers[printer].strikes[position as usize][overprint] != 0
                {
                    overprint += 1;
                }
                if overprint < 10 {
                    let character = self.printers[printer].character as u8;
                    let position_index = position as usize;
                    self.printers[printer].strikes[position_index][overprint] = character;
                    self.printers[printer].length =
                        std::cmp::max(self.printers[printer].length, position + 1);
                    self.printers[printer].overprints = std::cmp::max(
                        self.printers[printer].overprints,
                        overprint as i32 + 1,
                    );
                }
            }
            mask >>= 1;
            position += 8;
        }
    }

    // ─── Disks and drums ─────────────────────────────────────────────────

    pub fn enable_ms_drums_from_disk(
        &mut self,
        disk_unit: i32,
        disk_preblocks: i32,
    ) -> Result<(), CoreError> {
        validate_unit(disk_unit)?;
        if disk_preblocks < 0 {
            return Err(CoreError::invalid_argument(
                "MS disk preblock count cannot be negative.",
            ));
        }
        self.ms_disk_unit = disk_unit;
        self.ms_disk_preblocks = disk_preblocks;
        self.ms_drums_from_disk = true;
        self.ms_drum_image_drum = None;
        Ok(())
    }

    pub fn disable_ms_drums_from_disk(&mut self) {
        self.ms_drums_from_disk = false;
        self.ms_drum_image_drum = None;
    }

    pub fn enable_ms_drums_from_drum(&mut self, source_controller: i32) -> Result<(), CoreError> {
        validate_drum(source_controller)?;
        let controller = source_controller as usize;
        if self.drums[controller].is_none() {
            return Err(CoreError::invalid_operation(
                "MS source drum is not attached.",
            ));
        }
        self.ms_drum_image_drum = Some(controller);
        self.ms_drums_from_disk = true;
        Ok(())
    }

    pub fn attach_disk_image(
        &mut self,
        unit: i32,
        bytes: &[u8],
        read_only: bool,
        allow_zero_parity_class: bool,
    ) -> Result<(), CoreError> {
        validate_unit(unit)?;
        if bytes.is_empty() || bytes.len() % (ZONE_WORDS * 8) != 0 {
            return Err(CoreError::invalid_argument("Invalid disk image length."));
        }
        let words = decode_image(bytes, allow_zero_parity_class)?;
        let unit_index = unit as usize;
        if self.channels[unit_index / 32].pending.is_some() {
            return Err(CoreError::invalid_operation(
                "Cannot replace a disk during an exchange.",
            ));
        }
        self.disks[unit_index] = Some(DiskImage { words, read_only });
        Ok(())
    }

    pub fn attach_drum_image(
        &mut self,
        controller: i32,
        bytes: &[u8],
        read_only: bool,
        allow_zero_parity_class: bool,
    ) -> Result<(), CoreError> {
        validate_drum(controller)?;
        if bytes.is_empty() || bytes.len() != 256 * ZONE_WORDS * 8 {
            return Err(CoreError::invalid_argument(
                "A drum image must contain exactly 256 zones.",
            ));
        }
        let controller = controller as usize;
        if self.drum_pending[controller].is_some() {
            return Err(CoreError::invalid_operation(
                "Cannot replace a drum during an exchange.",
            ));
        }
        let words = decode_image(bytes, allow_zero_parity_class)?;
        self.drums[controller] = Some(DiskImage { words, read_only });
        self.raise_interrupts(if controller == 0 {
            DRUM1_FREE
        } else {
            DRUM2_FREE
        });
        Ok(())
    }

    fn setup_disk(&mut self, index: usize, command: u32) {
        if self.channels[index].pending.is_some() {
            self.set_error("Disk channel already has a pending exchange.");
            return;
        }
        let block = (command & 0x7800000) >> 8;
        let page_mask = if (command & PAGE_MODE) != 0 {
            0x1F000
        } else {
            0x1F800
        };
        let page = (command & page_mask) >> 2;
        let address = block | page;
        let length = if (command & PAGE_MODE) != 0 {
            1024
        } else {
            512
        };
        if address.saturating_add(length) > self.memory_capacity_words {
            self.set_error("The memory configuration cannot address this DMA range.");
            return;
        }
        let channel = &mut self.channels[index];
        channel.command = command;
        channel.memory = address;
        channel.format = false;
        self.disk_errors &= !failure_mask(index);
        self.interrupts &= !ready_mask(index);
    }

    fn control_disk(&mut self, index: usize, command: u32) {
        if self.channels[index].pending.is_some() {
            self.set_error("Disk channel already has a pending exchange.");
            return;
        }
        if (command & 0x800) != 0 {
            self.begin_transfer(index, ((command >> 1) & 1023) as usize, (command & 1) as usize);
        } else if (command & 0x400) != 0 {
            let mask = command & 255;
            if mask == 0 {
                self.channels[index].unit = -1;
                return;
            }
            let group = self.channels[index].group;
            let log2 = 31 - mask.leading_zeros() as i32;
            self.channels[index].unit = index as i32 * 32 + group * 8 + log2;
            if self.selected_disk(index).is_none() {
                self.disk_errors |= failure_mask(index);
            }
            self.raise_interrupts(ready_mask(index));
        } else if (command & 0x100) != 0 {
            if (command & 0x3FC) == 0x300 {
                self.channels[index].group = (command & 3) as i32;
                self.channels[index].unit = -1;
            }
            self.raise_interrupts(ready_mask(index));
        } else if command == 0x1228 {
            self.channels[index].group = 0;
            self.channels[index].unit = -1;
            self.interrupts &= !ready_mask(index);
            self.cancel_event(self.disk_release_pending[index]);
            let delay = self.completion_delay_ticks;
            let token = self.schedule_ticks(delay, move |io| {
                io.disk_release_pending[index] = None;
                io.raise_interrupts(ready_mask(index));
            });
            self.disk_release_pending[index] = Some(token);
        } else {
            match command & 63 {
                6 | 0 | 1 | 2 | 3 | 4 | 35 | 36 | 40 => {}
                5 => self.channels[index].format = true,
                8 => self.channels[index].status = 0,
                9 => {
                    self.channels[index].status = if self.channels[index].unit < 0 {
                        !0u32
                    } else if self.selected_disk(index).is_none() {
                        0
                    } else {
                        GOOD_STATUS & 4095
                    };
                }
                25 => {
                    if self.channels[index].unit < 0 {
                        // Ignore.
                    } else if let Some(read_only) = self.selected_disk_info(index) {
                        self.channels[index].status =
                            (GOOD_STATUS >> 12) | if read_only { 0x80 } else { 0 };
                    } else {
                        self.channels[index].status = 0x200;
                    }
                }
                7 | 39 => self.read_track_header(index),
                _ => self.set_error(format!("Unsupported disk control: {command}.")),
            }
        }
    }

    fn selected_disk(&self, index: usize) -> Option<&DiskImage> {
        let unit = self.channels[index].unit;
        if unit < 0 {
            None
        } else {
            self.disks.get(unit as usize).and_then(|disk| disk.as_ref())
        }
    }

    fn selected_disk_info(&self, index: usize) -> Option<bool> {
        self.selected_disk(index).map(|disk| disk.read_only)
    }

    fn begin_transfer(&mut self, index: usize, zone: usize, half: usize) {
        let unit = self.channels[index].unit;
        let image = match self.selected_disk(index) {
            Some(image) => (image.words.len() / ZONE_WORDS, image.read_only),
            None => (0, false),
        };
        let command = self.channels[index].command;
        let read = (command & READ_OPERATION) != 0;
        if unit < 0 || zone >= image.0 || (!read && image.1) {
            self.disk_errors |= failure_mask(index);
            return;
        }
        let unit = unit as usize;
        let page = (command & PAGE_MODE) != 0;
        let memory_address = self.channels[index].memory;
        let service_only = (command & SYSTEM_DATA_ONLY) != 0;
        let count = if page { 1024 } else { 512 };
        let service_count = if page { 8 } else { 4 };
        let service_offset = zone * ZONE_WORDS + if page { 0 } else { half * 4 };
        let data_offset = zone * ZONE_WORDS + 8 + if page { 0 } else { half * 512 };
        let service_address = if index == 0 { 24u32 } else { 32u32 }
            + if page { 0 } else { (half * 4) as u32 };
        {
            let channel = &mut self.channels[index];
            channel.zone = zone;
            channel.half = half;
            channel.pending = None;
        }
        self.interrupts &= !ready_mask(index);
        let target = MediaTarget::Disk(unit);
        let format = self.channels[index].format;
        if read || !format {
            if read {
                match self.read_media_words(target, service_offset, service_count) {
                    Ok(service_words) => {
                        self.pending_dma.push(PendingDma::WriteWords {
                            address: service_address,
                            words: service_words,
                        });
                    }
                    Err(error) => {
                        self.set_error(error.to_string());
                        return;
                    }
                }
                let data_count = if service_only { 0 } else { count };
                if data_count > 0 {
                    match self.read_media_words(target, data_offset, data_count) {
                        Ok(data_words) => {
                            self.pending_dma.push(PendingDma::WriteWords {
                                address: memory_address,
                                words: data_words,
                            });
                        }
                        Err(error) => {
                            self.set_error(error.to_string());
                            return;
                        }
                    }
                }
            } else {
                self.pending_dma.push(PendingDma::ReadWords {
                    source: service_address,
                    target,
                    offset: service_offset,
                    count: service_count,
                });
                self.pending_dma.push(PendingDma::ReadWords {
                    source: memory_address,
                    target,
                    offset: data_offset,
                    count,
                });
            }
        }
        let delay = self.completion_delay_ticks;
        let token = self.schedule_ticks(delay, move |io| io.finish_disk_transfer(index));
        self.channels[index].pending = Some(token);
    }

    fn finish_disk_transfer(&mut self, index: usize) {
        self.channels[index].pending = None;
        self.raise_completed_transfers();
        self.raise_interrupts(ready_mask(index));
    }

    fn finish_header_read(&mut self, index: usize) {
        self.channels[index].pending = None;
        self.completed_header_reads_count += 1;
        self.raise_interrupts(ready_mask(index));
    }

    fn read_track_header(&mut self, index: usize) {
        if self.selected_disk(index).is_none() {
            self.disk_errors |= failure_mask(index);
            return;
        }
        let zone = self.channels[index].zone;
        let half = self.channels[index].half;
        let absolute_head = zone * 2 + half;
        let mut address_code = (((absolute_head / 10) << 20)
            | ((absolute_head % 10) << 16)) as u32;
        if zone >= 1000 {
            address_code |= 1u32 << 29;
        }
        let mut a = address_code >> 12;
        let mut b = address_code >> 24;
        while b != 0 {
            let carry = a & b;
            a ^= b;
            b = carry >> 1;
        }
        address_code |= !a & 4095;
        let header: [u64; 4] = [
            0xF04000000000u64 | ((address_code as u64) << 8),
            0x7E0,
            0x100000003FFFu64 | ((address_code as u64) << 14),
            Word48::MASK48,
        ];
        let mut words = Vec::with_capacity(4);
        for word in header {
            let mut comb: u64 = 0;
            for column in 0..5 {
                for row in 0..9 {
                    comb |= ((word >> (column * 9 + row)) & 1) << (column + row * 5);
                }
            }
            words.push(MemoryWord50::form(Word48::new(comb), true, true));
        }
        let service_address = if index == 0 { 24u32 } else { 32u32 }
            + (half * 4) as u32;
        self.disk_errors &= !failure_mask(index);
        self.interrupts &= !ready_mask(index);
        self.pending_dma.push(PendingDma::WriteWords {
            address: service_address,
            words,
        });
        let delay = self.completion_delay_ticks;
        let token = self.schedule_ticks(delay, move |io| io.finish_header_read(index));
        self.channels[index].pending = Some(token);
    }

    fn transfer_drum(&mut self, controller: usize, command: u32) {
        if self.drum_pending[controller].is_some() {
            self.set_error("Drum channel already has a pending exchange.");
            return;
        }
        if (command & 0x400000) != 0
            || ((command & READ_OPERATION) == 0 && (command & 0x200000) != 0)
        {
            self.set_error(format!(
                "Drum overlay or malformed-parity write is unsupported: {command:o}."
            ));
            return;
        }
        let page = (command & PAGE_MODE) != 0;
        let read = (command & READ_OPERATION) != 0;
        let service_only = (command & SYSTEM_DATA_ONLY) != 0;
        let address = ((command & if page { 0x1F000 } else { 0x1FC00 }) >> 2)
            | ((command & 0x7800000) >> 8);
        let count = if page { 1024u32 } else { 256u32 };
        if address.saturating_add(count) > self.memory_capacity_words {
            self.set_error("The memory configuration cannot address this DMA range.");
            return;
        }
        let zone = ((command & 0x3FC) >> 2) as usize;
        let sector = if page { 0 } else { (command & 3) as usize };
        let service_count = if page { 8 } else { 2 };
        let service_address = if controller == 0 { 8u32 } else { 16u32 }
            + (sector * 2) as u32;
        let failure = if controller == 0 { 64u32 } else { 32u32 };

        let target: MediaTarget;
        let service_offset: usize;
        let data_offset: usize;
        let image_available: bool;
        let source_present: bool;
        let disk_present: bool;
        let read_only: bool;

        if self.ms_drum_image_drum.is_some() && controller == 0 && zone <= 0x7F {
            let source_controller = self.ms_drum_image_drum.expect("checked as some");
            target = MediaTarget::Drum(source_controller);
            service_offset = zone * ZONE_WORDS + sector * 2;
            data_offset = zone * ZONE_WORDS + 8 + sector * 256;
            image_available = self
                .drums
                .get(source_controller)
                .and_then(|d| d.as_ref())
                .is_some();
            source_present = self.drums[controller].is_some();
            disk_present = false;
            read_only = self.drums[controller]
                .as_ref()
                .map(|d| d.read_only)
                .unwrap_or(false);
        } else if self.ms_drums_from_disk && controller == 0 && zone <= 0x7F {
            let unit = self.ms_disk_unit;
            let disk = if unit >= 0 {
                self.disks.get(unit as usize).and_then(|d| d.as_ref())
            } else {
                None
            };
            let Some(disk) = disk else {
                self.drum_errors |= failure;
                return;
            };
            target = MediaTarget::Disk(unit as usize);
            let disk_zone = (self.ms_disk_preblocks as usize) + zone;
            service_offset = disk_zone * ZONE_WORDS + sector * 2;
            data_offset = disk_zone * ZONE_WORDS + 8 + sector * 256;
            image_available = true;
            source_present = self.drums[controller].is_some();
            disk_present = true;
            read_only = disk.read_only;
        } else {
            target = MediaTarget::Drum(controller);
            service_offset = zone * ZONE_WORDS + sector * 2;
            data_offset = zone * ZONE_WORDS + 8 + sector * 256;
            image_available = self.drums[controller].is_some();
            source_present = image_available;
            disk_present = false;
            read_only = self.drums[controller]
                .as_ref()
                .map(|d| d.read_only)
                .unwrap_or(false);
        }

        if !image_available || (!source_present && !disk_present) || (!read && read_only) {
            self.drum_errors |= failure;
            return;
        }
        let ready = if controller == 0 {
            DRUM1_FREE
        } else {
            DRUM2_FREE
        };
        self.drum_errors &= !failure;
        self.interrupts &= !ready;

        if read {
            match self.read_media_words(target, service_offset, service_count) {
                Ok(words) => self.pending_dma.push(PendingDma::WriteWords {
                    address: service_address,
                    words,
                }),
                Err(error) => {
                    self.set_error(error.to_string());
                    return;
                }
            }
            let data_count = if service_only { 0 } else { count as usize };
            if data_count > 0 {
                match self.read_media_words(target, data_offset, data_count) {
                    Ok(words) => self.pending_dma.push(PendingDma::WriteWords {
                        address,
                        words,
                    }),
                    Err(error) => {
                        self.set_error(error.to_string());
                        return;
                    }
                }
            }
        } else {
            self.pending_dma.push(PendingDma::ReadWords {
                source: service_address,
                target,
                offset: service_offset,
                count: service_count,
            });
            // Reference semantics: system-data-only suppresses data words on
            // reads only; writes always transfer the full data block.
            let data_count = if read && service_only { 0 } else { count as usize };
            if data_count > 0 {
                self.pending_dma.push(PendingDma::ReadWords {
                    source: address,
                    target,
                    offset: data_offset,
                    count: data_count,
                });
            }
        }
        let delay = self.completion_delay_ticks;
        let token = self.schedule_ticks(delay, move |io| io.finish_drum_transfer(controller));
        self.drum_pending[controller] = Some(token);
    }

    fn finish_drum_transfer(&mut self, controller: usize) {
        self.drum_pending[controller] = None;
        self.raise_completed_drum_transfers();
        let ready = if controller == 0 {
            DRUM1_FREE
        } else {
            DRUM2_FREE
        };
        self.raise_interrupts(ready);
    }

    // ─── Magnetic tape stubs ─────────────────────────────────────────────

    fn mg_state(&self, controller: usize) -> u32 {
        self.mg_controllers[controller].status
    }

    fn mg_io(&mut self, controller: usize, op: u32) {
        let dev = ((op >> 7) & 7) as i32;
        let memory = (((op & 0x1F000) >> 2) | ((op & 0x1800000) >> 8)) as i32;
        let first = (controller & 1) * 2;
        for i in first..=(first + 1) {
            let target = &mut self.mg_controllers[i];
            target.op = op;
            target.dev = dev;
            target.memory = memory;
            target.armed = true;
        }
        let mask_fail = self.mg_controllers[controller].mask_fail;
        let mask_free = self.mg_controllers[controller].mask_free;
        self.mg_fail &= !mask_fail;
        self.interrupts &= !mask_free;
    }

    fn mg_format(&mut self, op: u32) {
        self.mg_controllers[3].format = (op & 3) as i32;
    }

    fn mg_ctl(&mut self, unit: usize, op: u32) {
        if unit >= 32 {
            return;
        }
        let controller = unit >> 3;
        let num = (unit & 7) as i32;
        if self.mg_controllers[controller].es {
            return;
        }
        if op == MG_CLEAR_INTERRUPT {
            let mask_done = self.mg_controllers[controller].mask_done;
            self.interrupts &= !mask_done;
            return;
        }
        if (op & MG_CLEAR_INTERRUPT) != 0 {
            self.set_error("Clearing tape interrupts combined with another operation.");
            return;
        }
        // No tape is attached: report failure just like the reference path.
        let mask_fail = self.mg_controllers[controller].mask_fail;
        self.mg_fail |= mask_fail;
        self.mg_controllers[controller].last_moving = num;
    }

    fn es_status_register(&self) -> i32 {
        0
    }

    fn es_errors_register(&self) -> i32 {
        if self.mg_controllers[1].es {
            self.mg_controllers[1].es_error
        } else {
            0
        }
    }

    fn es_count_register(&self) -> i32 {
        if self.mg_controllers[1].es {
            self.mg_controllers[1].es_count & 0x3FF
        } else {
            0
        }
    }

}

fn to_console_byte(character: char) -> i32 {
    let value = character as i32;
    if value <= 0x5F {
        return value;
    }
    if ('a'..='z').contains(&character) {
        return value + ('Z' as i32) - ('z' as i32);
    }
    native_encoding::unicode_to_koi7(value)
}

fn decode_image(bytes: &[u8], allow_zero_parity_class: bool) -> Result<Vec<MemoryWord50>, CoreError> {
    let count = bytes.len() / 8;
    let mut words = Vec::with_capacity(count);
    for i in 0..count {
        let mut raw_bytes = [0u8; 8];
        raw_bytes.copy_from_slice(&bytes[i * 8..i * 8 + 8]);
        let value = u64::from_le_bytes(raw_bytes);
        let tag = value >> 48;
        if tag != 1 && tag != 2 && !(allow_zero_parity_class && tag == 0) {
            return Err(CoreError::invalid_argument(format!(
                "Unsupported parity class at word {i}."
            )));
        }
        let command_class = tag == 1;
        words.push(MemoryWord50::form(
            Word48::new(value),
            !command_class,
            !command_class,
        ));
    }
    Ok(words)
}

fn ready_mask(index: usize) -> u64 {
    if index == 0 {
        CHANNEL3_FREE
    } else {
        CHANNEL4_FREE
    }
}

fn failure_mask(index: usize) -> u32 {
    if index == 0 {
        16
    } else {
        8
    }
}

fn validate_drum(controller: i32) -> Result<(), CoreError> {
    if !(0..=1).contains(&controller) {
        return Err(CoreError::invalid_argument(
            "Drum controller must be in range 0-1.",
        ));
    }
    Ok(())
}

fn validate_unit(unit: i32) -> Result<(), CoreError> {
    if !(0..=63).contains(&unit) {
        return Err(CoreError::invalid_argument(
            "Disk unit must be in range 0-63.",
        ));
    }
    Ok(())
}

fn current_utc_date_time() -> (i32, i32, i32, i32, i32) {
    use std::time::{SystemTime, UNIX_EPOCH};
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = seconds.div_euclid(86_400);
    let rem = seconds.rem_euclid(86_400);
    let hour = (rem / 3600) as i32;
    let minute = ((rem % 3600) / 60) as i32;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = (yoe + era * 400) as i32;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as i32;
    let month = (mp + if mp < 10 { 3 } else { -9 }) as i32;
    if month <= 2 {
        year += 1;
    }
    (day, month, year, hour, minute)
}

/// Trait bridge exposing a shared controller to the core supervisor.
pub struct SharedSupervisorIo {
    pub(crate) inner: std::rc::Rc<std::cell::RefCell<SupervisorIoController>>,
}

impl SharedSupervisorIo {
    pub fn new(inner: std::rc::Rc<std::cell::RefCell<SupervisorIoController>>) -> Self {
        Self { inner }
    }
}

impl ISupervisorIo for SharedSupervisorIo {
    fn read_register(&mut self, register: u32) -> Word48 {
        self.inner.borrow_mut().read_register(register)
    }

    fn write_register(&mut self, register: u32, value: Word48) {
        self.inner.borrow_mut().write_register(register, value);
    }

    fn read_device(&mut self, address: u32) -> Word48 {
        self.inner.borrow_mut().read_device(address)
    }

    fn write_device(&mut self, address: u32, value: Word48) {
        self.inner.borrow_mut().write_device(address, value);
    }

    fn pending_external_interrupts(&self) -> u64 {
        self.inner.borrow().pending_external_interrupts()
    }

    fn pending_peripheral_interrupt(&self) -> bool {
        self.inner.borrow().pending_peripheral_interrupt()
    }

    fn latch_peripheral_interrupt(&mut self) {
        self.inner.borrow_mut().latch_peripheral_interrupt();
    }

    fn ext32_enabled(&self) -> bool {
        true
    }
}
