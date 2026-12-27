//! Native OS Dubna boot, operator session and .dub card deck loading.

pub mod assembler;
pub mod dubna_loader;
pub mod native_boot;
pub mod native_session;
pub mod pult;

pub use dubna_loader::{filter_host_only_cards, DubnaLoader};
pub use native_boot::NativeDubnaBoot;
pub use native_session::{
    NativeOsBootSession, NativeOsOptions, NativeOsPhase, NativeOsProgress, NativeOsStep,
};
pub use pult::Pult;

use crate::machine::RunExitCode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadResult {
    pub exit_code: RunExitCode,
    pub instructions: i64,
    pub final_k: u32,
    pub loaded_base: i32,
    pub error: Option<String>,
}
