//! Mutable processor state.

use crate::arch::constants::Constants;
use crate::arch::flags::RFlags;
use crate::arch::traits::IRegisters;
use crate::arch::word48::Word48;

/// Runtime state of the BESM-6 CPU.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessorState {
    pub(crate) k: u32,
    pub(crate) a: Word48,
    pub(crate) y: Word48,
    pub(crate) m: [u32; Constants::INDEX_REG_COUNT],
    pub(crate) c: u32,
    r: u32,
    pub(crate) intercept_count: i32,
    pub(crate) intercept_address: u32,
    pub(crate) is_right_half: bool,
    pub(crate) c_active: bool,
    pub(crate) effective_address: u32,
    pub(crate) raw_instruction: u32,
}

impl Default for ProcessorState {
    fn default() -> Self {
        Self::new()
    }
}

impl ProcessorState {
    pub fn new() -> Self {
        Self {
            k: 0,
            a: Word48::ZERO,
            y: Word48::ZERO,
            m: [0; Constants::INDEX_REG_COUNT],
            c: 0,
            r: 0,
            intercept_count: 0,
            intercept_address: 16,
            is_right_half: false,
            c_active: false,
            effective_address: 0,
            raw_instruction: 0,
        }
    }

    #[inline]
    pub fn k(&self) -> u32 {
        self.k
    }

    pub fn set_k(&mut self, value: u32) {
        self.k = value;
    }

    #[inline]
    pub fn a(&self) -> Word48 {
        self.a
    }

    pub fn set_a(&mut self, value: Word48) {
        self.a = value;
    }

    #[inline]
    pub fn y(&self) -> Word48 {
        self.y
    }

    pub fn set_y(&mut self, value: Word48) {
        self.y = value;
    }

    #[inline]
    pub fn r(&self) -> u32 {
        self.r
    }

    pub fn set_r(&mut self, value: u32) {
        self.r = value & Constants::R_MASK;
    }

    #[inline]
    pub fn c(&self) -> u32 {
        self.c
    }

    pub fn set_c(&mut self, value: u32) {
        self.c = value;
    }

    #[inline]
    pub fn c_active(&self) -> bool {
        self.c_active
    }

    pub fn set_c_active(&mut self, value: bool) {
        self.c_active = value;
    }

    #[inline]
    pub fn is_right_half(&self) -> bool {
        self.is_right_half
    }

    pub fn set_is_right_half(&mut self, value: bool) {
        self.is_right_half = value;
    }

    #[inline]
    pub fn effective_address(&self) -> u32 {
        self.effective_address
    }

    pub fn set_effective_address(&mut self, value: u32) {
        self.effective_address = value;
    }

    #[inline]
    pub fn raw_instruction(&self) -> u32 {
        self.raw_instruction
    }

    pub fn set_raw_instruction(&mut self, value: u32) {
        self.raw_instruction = value;
    }

    #[inline]
    pub fn intercept_count(&self) -> i32 {
        self.intercept_count
    }

    pub fn set_intercept_count(&mut self, value: i32) {
        self.intercept_count = value;
    }

    #[inline]
    pub fn intercept_address(&self) -> u32 {
        self.intercept_address
    }

    pub fn set_intercept_address(&mut self, value: u32) {
        self.intercept_address = value;
    }

    #[inline]
    pub fn m(&self) -> &[u32; Constants::INDEX_REG_COUNT] {
        &self.m
    }

    #[inline]
    pub fn get_m(&self, index: i32) -> u32 {
        self.m[(index & Constants::INDEX_MASK as i32) as usize]
    }

    #[inline]
    pub fn set_m(&mut self, index: i32, value: u32) {
        self.m[(index & Constants::INDEX_MASK as i32) as usize] = value;
    }

    pub fn is_additive(&self) -> bool {
        (self.r & RFlags::ADD.0 as u32) != 0
    }

    pub fn is_multiplicative(&self) -> bool {
        (self.r & (RFlags::ADD.0 as u32 | RFlags::MULT.0 as u32)) == RFlags::MULT.0 as u32
    }

    pub fn is_logical(&self) -> bool {
        (self.r & RFlags::MODE.0 as u32) == RFlags::LOG.0 as u32
    }

    pub fn set_additive(&mut self) {
        self.set_r((self.r & !(RFlags::MODE.0 as u32)) | RFlags::ADD.0 as u32);
    }

    pub fn set_multiplicative(&mut self) {
        self.set_r((self.r & !(RFlags::MODE.0 as u32)) | RFlags::MULT.0 as u32);
    }

    pub fn set_logical(&mut self) {
        self.set_r((self.r & !(RFlags::MODE.0 as u32)) | RFlags::LOG.0 as u32);
    }

    /// Reset CPU-visible state, preserving the intercept address.
    pub fn reset(&mut self) {
        self.k = 1;
        self.a = Word48::ZERO;
        self.y = Word48::ZERO;
        self.m = [0; Constants::INDEX_REG_COUNT];
        self.c = 0;
        self.r = 0;
        self.intercept_count = 0;
        self.is_right_half = false;
        self.c_active = false;
        self.effective_address = 0;
        self.raw_instruction = 0;
    }
}

impl IRegisters for ProcessorState {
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
        self.r = value & Constants::R_MASK;
    }
}
