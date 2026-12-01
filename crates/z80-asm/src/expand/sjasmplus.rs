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
mod reader;
mod runner;
mod substitute;
mod traced;
mod words;

pub use runner::{Evaluated, Host, Runner};
pub use substitute::Defines;
