//! Register A/Y shift operations.

use crate::arch::constants::Constants;
use crate::arch::traits::IRegisters;
use crate::arch::word48::Word48;

const BITS48: u64 = Constants::BITS_48;

/// Shift the A/Y register pair left by `nbits` (negative means right).
pub(crate) fn shift<R: IRegisters + ?Sized>(regs: &mut R, nbits: i32) {
    regs.set_y(Word48::ZERO);
    if nbits > 0 {
        if nbits < 48 {
            regs.set_y(Word48::new(
                regs.a().value().wrapping_shl((48 - nbits) as u32) & BITS48,
            ));
            regs.set_a(Word48::new(regs.a().value().wrapping_shr(nbits as u32)));
        } else {
            regs.set_y(Word48::new(
                regs.a().value().wrapping_shr((nbits - 48) as u32),
            ));
            regs.set_a(Word48::ZERO);
        }
    } else if nbits < 0 {
        let n = -nbits;
        if n < 48 {
            regs.set_y(Word48::new(regs.a().value().wrapping_shr((48 - n) as u32)));
            regs.set_a(Word48::new(regs.a().value().wrapping_shl(n as u32) & BITS48));
        } else {
            regs.set_y(Word48::new(
                regs.a().value().wrapping_shl((n - 48) as u32) & BITS48,
            ));
            regs.set_a(Word48::ZERO);
        }
    }
}
