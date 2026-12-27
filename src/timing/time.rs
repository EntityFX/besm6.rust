//! Hardware time value types.

use std::ops::{Add, AddAssign};

use crate::error::CoreError;

/// Hardware duration in nanoseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Hash)]
pub struct HardwareDuration {
    pub nanoseconds: u64,
}

impl HardwareDuration {
    pub const fn new(nanoseconds: u64) -> Self {
        Self { nanoseconds }
    }

    pub fn checked_add(self, rhs: Self) -> Option<Self> {
        self.nanoseconds
            .checked_add(rhs.nanoseconds)
            .map(HardwareDuration::new)
    }
}

impl Add for HardwareDuration {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        self.checked_add(rhs).expect("hardware duration overflow")
    }
}

impl AddAssign for HardwareDuration {
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}

/// Monotonic hardware instant in nanoseconds (from an arbitrary origin).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Hash)]
pub struct HardwareInstant {
    pub nanoseconds: u64,
}

impl HardwareInstant {
    pub const fn new(nanoseconds: u64) -> Self {
        Self { nanoseconds }
    }

    pub fn checked_add(self, duration: HardwareDuration) -> Option<Self> {
        self.nanoseconds
            .checked_add(duration.nanoseconds)
            .map(HardwareInstant::new)
    }

    pub fn elapsed_since(self, earlier: HardwareInstant) -> Result<HardwareDuration, CoreError> {
        if earlier.nanoseconds <= self.nanoseconds {
            Ok(HardwareDuration::new(self.nanoseconds - earlier.nanoseconds))
        } else {
            Err(CoreError::invalid_argument(
                "An elapsed duration cannot be negative.",
            ))
        }
    }
}

impl Add<HardwareDuration> for HardwareInstant {
    type Output = Self;
    fn add(self, rhs: HardwareDuration) -> Self {
        self.checked_add(rhs).expect("hardware instant overflow")
    }
}

impl AddAssign<HardwareDuration> for HardwareInstant {
    fn add_assign(&mut self, rhs: HardwareDuration) {
        *self = *self + rhs;
    }
}
