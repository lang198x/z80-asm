//! Lowering with SjASMPlus 1.24.0's meaning, where it differs from
//! PasmoNext's.

pub(crate) mod directive;
pub(crate) mod expr;
pub(crate) mod instruction;
pub(crate) mod label;
pub(crate) mod structure;
pub(crate) mod warnings;

#[cfg(test)]
mod tests;

pub(crate) use crate::expand::sjasmplus::text;

/// `word` without the `@` that keeps a macro of its name from being used.
pub(crate) fn bare(word: &str) -> &str {
    word.strip_prefix('@').unwrap_or(word)
}
