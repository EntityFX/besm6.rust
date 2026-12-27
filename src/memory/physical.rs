//! Physical storage of 50-bit memory words.

use crate::arch::memory_word50::MemoryWord50;
use crate::error::CoreError;

/// Physical memory array (BESM-6 word storage).
#[derive(Debug, Clone)]
pub struct PhysicalMemory {
    words: Vec<MemoryWord50>,
}

impl PhysicalMemory {
    /// Create a physical memory of `capacity_words` words.
    ///
    /// Capacity must be a positive multiple of 1024; above 32K the page
    /// count must be a power of two.
    pub fn new(capacity_words: usize) -> Result<Self, CoreError> {
        if capacity_words == 0 || (capacity_words & 1023) != 0 {
            return Err(CoreError::invalid_argument(
                "Physical capacity must be a positive multiple of 1024 words.",
            ));
        }
        if capacity_words > 32768 {
            let pages = capacity_words / 1024;
            if (pages & (pages - 1)) != 0 {
                return Err(CoreError::invalid_argument(
                    "Physical page count must be a power of two.",
                ));
            }
        }
        Ok(Self {
            words: vec![MemoryWord50::default(); capacity_words],
        })
    }

    #[inline]
    pub fn capacity_words(&self) -> u32 {
        self.words.len() as u32
    }

    pub fn read_raw(&self, physical_address: u32) -> Result<MemoryWord50, CoreError> {
        self.words
            .get(physical_address as usize)
            .copied()
            .ok_or_else(|| {
                CoreError::invalid_argument(format!(
                    "Physical address {physical_address:#x} is outside memory."
                ))
            })
    }

    pub fn write_raw(
        &mut self,
        physical_address: u32,
        word: MemoryWord50,
    ) -> Result<(), CoreError> {
        let slot = self.words.get_mut(physical_address as usize).ok_or_else(|| {
            CoreError::invalid_argument(format!(
                "Physical address {physical_address:#x} is outside memory."
            ))
        })?;
        *slot = word;
        Ok(())
    }
}
