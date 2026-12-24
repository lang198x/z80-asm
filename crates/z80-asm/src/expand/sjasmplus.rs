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
pub(crate) mod devices;
mod line;
pub(crate) mod names;
mod reader;
mod runner;
pub(crate) mod structure;
// Only lowering uses all of it.
mod substitute;
#[cfg_attr(not(feature = "ir"), allow(dead_code))]
pub(crate) mod text;
mod traced;
pub(crate) mod words;

pub use runner::{
    DefinedDevices, Evaluated, GlobalDevice, Host, LuaBlock, LuaPass, Moved, Names, OpenDevice,
    Runner, SizeMark,
};
pub use substitute::Defines;

/// Source files as bytes, which need not be UTF-8.
pub mod source {
    pub use crate::source_bytes::{from_bytes, shown, text, to_bytes};
}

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

/// SjASMPlus's syntax options, as `OPT` sets them: the parts of its
/// `SSyntax` that change the bytes a line makes. Each pass starts from
/// the default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Syntax {
    /// Whether fake instructions are refused, `F` or `--nofakes`.
    pub(crate) no_fakes: bool,
    /// Whether a fake instruction is warned of, `f`.
    pub(crate) fake_warning: bool,
    /// Whether `,,` rather than `,` separates repeated instructions, `a`.
    pub(crate) double_comma: bool,
    /// How memory is written: 0 relaxed, 1 parentheses only for memory
    /// (`b`), 2 square brackets required (`B`).
    pub(crate) brackets: u8,
    /// Whether `m` is `(hl)`, `M`.
    pub(crate) m_memory: bool,
    /// Whether `pop` takes its registers last first, `--reversepop`.
    pub(crate) reverse_pop: bool,
    /// Whether the Next's instructions are on, as `DEVICE ZXSPECTRUMNEXT`
    /// and `--zxnext` turn them on.
    pub(crate) next: bool,
    /// Whether the CSpect emulator's `break` and `exit` are on too,
    /// `--zxnext=cspect`.
    pub(crate) cspect: bool,
    /// Whether instructions, directives and registers count in any case,
    /// `i`.
    pub(crate) any_case: bool,
    /// Whether every warning is an error, `w`.
    pub(crate) warnings_as_errors: bool,
    /// Whether a define or argument replaces only a whole name, not the
    /// parts between its underscores, `s`.
    pub(crate) whole_names: bool,
    /// Whether a directive may start in column 0, `--dirbol`.
    pub(crate) directives_first: bool,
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
