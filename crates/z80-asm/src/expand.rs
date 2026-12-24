//! Preprocessing: turning the files a person wrote into the lines an
//! assembler reads.
//!
//! For PasmoNext, the first stage is [`Program::load`], which splices every
//! `INCLUDE` into one text. The second is the [`Expander`], which runs the
//! program's lines, with its macros, repeats and conditionals, and hands
//! each line that assembles to a [`Host`].
//!
//! SjASMPlus preprocesses as it reads, one piece of a line at a time, so its
//! programs run with [`sjasmplus::Runner`] instead.

mod expander;
mod head;
mod include;
pub mod sjasmplus;
mod substitute;

pub use crate::warning::{Warning, WarningSwitches};
pub use expander::{ActiveLine, Block, Call, Expander, Host, Limits, Location};
pub(crate) use expander::{Running, calls_from};
#[cfg(feature = "ir")]
pub(crate) use include::unquote;
pub use include::{LoadedFile, Program};
