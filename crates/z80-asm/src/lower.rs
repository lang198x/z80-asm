//! Lowering to `asm198x-ir`, the contract with the Asm198x back end.
//!
//! This module is built only with the `ir` feature. Lowering gives each line
//! the meaning PasmoNext 0.1.3 gives it, measured by running PasmoNext, so
//! the back end assembles the bytes PasmoNext writes. Where Asm198x's old
//! PasmoNext reader differs from PasmoNext, PasmoNext is followed.
//!
//! SjASMPlus 1.24.0 gives expressions a different meaning, so its profile's
//! expressions are lowered by `sjasmplus`, measured on SjASMPlus. The rest of
//! its lowering is being moved there, step by step, under step 5 of
//! `docs/plans/2026-12-01-sjasmplus-lowering-and-walk.md`.

mod directive;
#[cfg(test)]
pub(crate) mod encode;
mod expr;
mod instruction;
mod line;
mod sjasmplus;

pub use expr::{Known, Place, TrDosLookup};
pub use instruction::Quirk;
pub use line::{
    BreakpointFormat, CpcTape, Definition, FileCommand, IncludedFile, Item, LabelSize, Lowered,
    Mapping, Message, NexPalette, NexPixels, NexScreen, NexStep, OpenMode, PastSlot, Piece,
    Relocation, Scope, Size, TapBlock, TapHeader, TrDosMode, TrDosName, Warning, expression,
    expression_in, label_size, line,
};

/// Which instructions lowering accepts.
///
/// PasmoNext 0.1.3 always accepts the Spectrum Next's extra instructions,
/// so Asm198x's `pasmonext` lowers for the Z80N. SjASMPlus takes them only
/// when asked, and a profile for a tool that never takes them can lower for
/// the Z80. The CPU is a lowering option, not part of the profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Cpu {
    /// The Zilog Z80, with its undocumented instructions.
    Z80,
    /// The Z80N in the ZX Spectrum Next: the Z80 and the Next's additions.
    Z80N,
}
