//! Preprocessing for SjASMPlus 1.24.0.
//!
//! SjASMPlus does not read a whole file and then expand it. It reads one
//! *segment* at a time, a line or the part of one between colons, and runs
//! it before reading the next. An `INCLUDE` opens its file as it runs, so an
//! `INCLUDE` inside `IF 0` never opens anything. The design is in
//! `docs/plans/2026-11-30-sjasmplus-preprocessing.md`.
//!
//! A [`Runner`] runs a program for one pass of SjASMPlus's three, and hands
//! each line that assembles to the caller, asking a [`Host`] for values as
//! it goes. The caller makes a runner for each pass, with that pass's
//! [`Defines`], and keeps its labels between them.

mod args;
mod line;
pub(crate) mod names;
mod reader;
mod runner;
pub(crate) mod structure;
mod substitute;
mod traced;
mod words;

pub use runner::{Evaluated, Host, Runner};
pub use substitute::Defines;

/// What SjASMPlus names a line's labels and references by, as the runner
/// keeps it from line to line: its `ModuleName`, `vorlab` and
/// `macrolabp`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Naming {
    /// The module, its parts joined with dots, or empty outside one.
    pub(crate) module: String,
    /// The last plain label, fully qualified: `_`, or `Module._`, until
    /// one is defined.
    pub(crate) last_label: String,
    /// The macro call the line runs in, as a number counted from 0 each
    /// pass, with the calls around it after dots: `3.1`.
    pub(crate) macro_instance: Option<String>,
    /// How many times each temporary label, `1` or `12`, has been defined
    /// so far this pass.
    pub(crate) temporary: std::collections::BTreeMap<String, u32>,
}

impl Naming {
    /// The last label SjASMPlus starts `module` with, as `InitVorlab`
    /// sets it.
    pub(crate) fn first_label(module: &str) -> String {
        if module.is_empty() {
            "_".to_owned()
        } else {
            format!("{module}._")
        }
    }
}
