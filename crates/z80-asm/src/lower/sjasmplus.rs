//! Lowering with SjASMPlus 1.24.0's meaning, where it differs from
//! PasmoNext's.

pub(crate) mod directive;
pub(crate) mod expr;
pub(crate) mod instruction;
pub(crate) mod structure;
pub(crate) mod text;
pub(crate) mod warnings;

#[cfg(test)]
mod tests;
