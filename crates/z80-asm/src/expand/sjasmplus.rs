//! Preprocessing for SjASMPlus 1.24.0.
//!
//! SjASMPlus does not read a whole file and then expand it. It reads one
//! *segment* at a time, a line or the part of one between colons, and runs
//! it before reading the next. An `INCLUDE` opens its file as it runs, so an
//! `INCLUDE` inside `IF 0` never opens anything. The design is in
//! `docs/plans/2026-11-30-sjasmplus-preprocessing.md`.

mod args;
mod line;
mod reader;
mod runner;
mod substitute;
mod traced;
mod words;
