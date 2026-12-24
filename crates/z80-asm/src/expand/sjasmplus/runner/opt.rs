//! `OPT`, following `dirOPT` and `COptionsParser` in SjASMPlus 1.24.0.
//! Measured on SjASMPlus 1.24.0:
//!
//! - Commands come first: `push` keeps the options in force, `pop` brings
//!   back the last kept and ends the line, `reset` restores the defaults,
//!   and the listing commands change no bytes. Any other word is refused.
//! - Then options, each starting `-`: `--syntax=` letters, `--reversepop`,
//!   `--nofakes`, `--dirbol`, `--zxnext`, `-W` and `--cleanonerror`. Each
//!   adds to the options in force. Anything else is refused.
//! - The lines after the `OPT` read with the options it set, until another
//!   changes them; each pass starts from the defaults.

use lang198x_syntax::DiagnosticKind;

use super::super::words::{is_blank, skip_blanks, word_at};
use super::{Parsed, Runner};
use crate::warning::Warning;

/// The listing commands, which change no bytes.
const LISTING: [&str; 5] = ["listoff", "liston", "listall", "listact", "listmc"];

impl<L: FnMut(&str) -> Option<String>> Runner<L> {
    /// Runs an `OPT` line.
    pub(super) fn opt(&mut self, parsed: &Parsed) {
        let bytes = parsed.text.bytes();
        let site = self.whole(parsed);
        let mut at = parsed.keyword_end.unwrap_or(bytes.len());
        let mut reset = false;
        loop {
            at = skip_blanks(bytes, at);
            if at >= bytes.len() || bytes[at] == b'-' || at_comment(bytes, at) {
                break;
            }
            if word_at(bytes, at, "pop") {
                match self.syntax_stack.pop() {
                    Some(syntax) => self.syntax = syntax,
                    None => self.warn(Some(site), Warning::OptPopEmpty),
                }
                return;
            }
            let word = ["push", "reset"]
                .into_iter()
                .chain(LISTING)
                .find(|word| word_at(bytes, at, word));
            match word {
                Some("push") => {
                    if reset {
                        self.warn(Some(site), Warning::OptPushAfterReset);
                    }
                    self.syntax_stack.push(self.syntax);
                }
                Some("reset") => {
                    self.syntax = super::super::Syntax::default();
                    reset = true;
                }
                Some(_) => {}
                None => {
                    self.report(
                        site,
                        format!(
                            "[OPT] invalid command (valid commands: push, pop, reset, liston, \
                             listoff, listall, listact, listmc): {}",
                            parsed.text.rest(at).trim_end()
                        ),
                    );
                    return;
                }
            }
            at += word.map_or(0, str::len);
        }
        let mut end = at;
        while end < bytes.len() && !at_comment(bytes, end) {
            end += 1;
        }
        let options = parsed.text.slice(at, end).to_owned();
        for option in options.split(|c: char| c.is_ascii() && is_blank(c as u8)) {
            if option.is_empty() {
                continue;
            }
            if let Err((kind, message)) = self.option(option) {
                self.report_as(kind, site, message);
                return;
            }
        }
    }

    /// Applies one option, as `COptionsParser::GetOptions` does with only
    /// the syntax options allowed.
    fn option(&mut self, option: &str) -> Result<(), (DiagnosticKind, String)> {
        let not_yet = |what: &str| {
            Err((
                DiagnosticKind::Unsupported,
                format!("`OPT {what}` is not supported yet"),
            ))
        };
        let failed = || {
            Err((
                DiagnosticKind::Invalid,
                format!("[OPT] invalid/failed option: {option}"),
            ))
        };
        let Some(rest) = option.strip_prefix('-') else {
            return failed();
        };
        let (name, value) = match rest.strip_prefix('-') {
            Some(long) => long.split_once('=').unwrap_or((long, "")),
            // `-Wname`: a single letter, then its value.
            None if rest.starts_with('W') => return not_yet(option),
            None => return failed(),
        };
        match name {
            "syntax" => {
                for letter in value.chars() {
                    self.syntax_letter(letter)?;
                }
                Ok(())
            }
            "reversepop" => {
                self.syntax.reverse_pop = true;
                Ok(())
            }
            "nofakes" => {
                self.syntax.no_fakes = true;
                Ok(())
            }
            "cleanonerror" => Ok(()),
            // Any value but `cspect` is as none.
            "zxnext" => {
                self.syntax.cspect = value == "cspect";
                self.turn_on_next();
                Ok(())
            }
            "dirbol" => {
                self.syntax.directives_first = true;
                Ok(())
            }
            _ => failed(),
        }
    }

    /// Applies one `--syntax` letter, as `parseSyntaxValue` does.
    fn syntax_letter(&mut self, letter: char) -> Result<(), (DiagnosticKind, String)> {
        let syntax = &mut self.syntax;
        match letter {
            'f' => {
                syntax.no_fakes = false;
                syntax.fake_warning = true;
            }
            'F' => syntax.no_fakes = true,
            'a' => syntax.double_comma = true,
            'b' => syntax.brackets = 1,
            'B' => syntax.brackets = 2,
            'M' => syntax.m_memory = true,
            'w' => syntax.warnings_as_errors = true,
            's' => syntax.whole_names = true,
            'i' => {
                return Err((
                    DiagnosticKind::Unsupported,
                    format!("`OPT --syntax={letter}` is not supported yet"),
                ));
            }
            'l' | 'L' => {
                return Err((
                    DiagnosticKind::Invalid,
                    format!("Syntax option not implemented yet: {letter}"),
                ));
            }
            _ => {
                return Err((
                    DiagnosticKind::Invalid,
                    format!("Unrecognized syntax option: {letter}"),
                ));
            }
        }
        Ok(())
    }
}

/// Whether a comment starts at byte `at`.
fn at_comment(bytes: &[u8], at: usize) -> bool {
    match bytes.get(at) {
        Some(b';') => true,
        Some(b'/') => matches!(bytes.get(at + 1), Some(b'/' | b'*')),
        _ => false,
    }
}
