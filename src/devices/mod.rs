//! Supervisor peripheral devices and native text encodings.

pub mod native_encoding;
pub mod supervisor_io;

pub use native_encoding::{
    build_card, build_deck, end_card, gost_to_unicode, koi7_to_unicode, normalize_card_line,
    unicode_to_koi7, CARD_COLUMNS, CARD_ROWS,
};
pub use supervisor_io::{
    SharedSupervisorIo, SupervisorIoController, CHANNEL3_FREE, CHANNEL4_FREE,
    DRUM1_FREE, DRUM2_FREE, FORMATTED_DISK_ZONES, FUNCTIONAL_TICK_NS, PANEL_REQUEST_INTERRUPT,
    PERIPHERAL_INTERRUPT, SERIAL_INTERRUPT, SERIAL_INPUT_START, SLOW_CLOCK_INTERRUPT,
    TIMER_INTERRUPT, ZONE_WORDS,
};
