//! ALU facade.

use crate::arch::mantissa_exponent::MantissaExponent;
use crate::arch::traits::{IAlu, IRegisters};
use crate::arch::word48::Word48;
use crate::arith::{add, mul, normalize, shift};
use crate::error::CoreError;

/// Borrowed ALU facade over a register set.
///
/// Mirrors the C# `Alu(IRegisters state)` facade; in Rust the mutable borrow
/// of the register state is held for the lifetime of this value.
pub struct Alu<'a, R: IRegisters + ?Sized> {
    state: &'a mut R,
}

impl<'a, R: IRegisters + ?Sized> Alu<'a, R> {
    pub fn new(state: &'a mut R) -> Self {
        Self { state }
    }

    pub fn add(&mut self, val: Word48, negate_a: bool, negate_val: bool) -> Result<(), CoreError> {
        add::add(self.state, val, negate_a, negate_val)
    }

    pub fn add_exponent(&mut self, val: i32) -> Result<(), CoreError> {
        add::add_exponent(self.state, val)
    }

    pub fn change_sign(&mut self, negate_a: bool) -> Result<(), CoreError> {
        add::change_sign(self.state, negate_a)
    }

    pub fn multiply(&mut self, val: Word48) -> Result<(), CoreError> {
        mul::multiply(self.state, val)
    }

    pub fn divide(&mut self, val: Word48) -> Result<(), CoreError> {
        mul::divide(self.state, val)
    }

    pub fn shift(&mut self, nbits: i32) -> Result<(), CoreError> {
        shift::shift(self.state, nbits);
        Ok(())
    }

    pub fn normalize_and_round(
        &mut self,
        a: MantissaExponent,
        y: u64,
        round_flag: bool,
    ) -> Result<(), CoreError> {
        normalize::normalize_and_round(self.state, a, y, round_flag)
    }
}

impl<'a, R: IRegisters + ?Sized> IAlu for Alu<'a, R> {
    fn add(&mut self, val: Word48, negate_a: bool, negate_val: bool) -> Result<(), CoreError> {
        Alu::add(self, val, negate_a, negate_val)
    }

    fn add_exponent(&mut self, val: i32) -> Result<(), CoreError> {
        Alu::add_exponent(self, val)
    }

    fn change_sign(&mut self, negate_a: bool) -> Result<(), CoreError> {
        Alu::change_sign(self, negate_a)
    }

    fn multiply(&mut self, val: Word48) -> Result<(), CoreError> {
        Alu::multiply(self, val)
    }

    fn divide(&mut self, val: Word48) -> Result<(), CoreError> {
        Alu::divide(self, val)
    }

    fn shift(&mut self, nbits: i32) -> Result<(), CoreError> {
        Alu::shift(self, nbits)
    }

    fn normalize_and_round(
        &mut self,
        a: MantissaExponent,
        y: u64,
        round_flag: bool,
    ) -> Result<(), CoreError> {
        Alu::normalize_and_round(self, a, y, round_flag)
    }
}
