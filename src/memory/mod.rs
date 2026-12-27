//! Memory subsystem.

pub mod mapped;
pub mod physical;

pub use mapped::MappedMemory;
pub use physical::PhysicalMemory;
