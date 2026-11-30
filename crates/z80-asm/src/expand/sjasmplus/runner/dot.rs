//! The dot repeater, `.3 nop` or `.(n) nop`, following `ParseDirective` in
//! SjASMPlus 1.24.0's `directives.cpp`. Measured on SjASMPlus 1.24.0:
//!
//! - It runs the rest of the line its count of times, as a line of its
//!   own. It is not a label, so it cannot start in column 0, but a label may
//!   come before it.
//! - The count is the word after the dot, `.3` or `.0x3`, which must be
//!   followed by a blank, or an expression in brackets, `.(n+1)`, which
//!   need not be. Anything else after the dot is refused.
//! - A count below 1 is refused, and then the line does nothing.
//! - The rest of the line is substituted again each time, after the
//!   substitution of the whole line, and may hold another dot repeater, a
//!   macro call or a `DUP`.
//!
//! The runner runs it as a repeat of one line, so a conditional or `MACRO`
//! in it behaves as in a `DUP` body. SjASMPlus instead reads the lines after
//! it for an `IF` or `MACRO` there; no program is known to need that.

use lang198x_syntax::Origin;

use super::super::traced::Traced;
use super::super::words::{is_blank, skip_blanks};
use super::macros::BodyLine;
use super::repeats::{Repeat, count};
use super::{Frame, Host, Parsed, Runner, Source};
use crate::Profile;
use crate::ast::{Expr, SourceFile, Statement, View};
use crate::parser::{Known, parse_known};

/// Where a dot repeater starts in `parsed`, if it is one. The parser reads
/// one as a macro call, named `.3` or `.` before a bracket.
pub(super) fn repeater_at(parsed: &Parsed) -> Option<usize> {
    let Some(Statement::MacroCall(call)) = parsed.line.statement() else {
        return None;
    };
    let name = call.name()?;
    let bytes = name.text().as_bytes();
    let at = name.text_range().start().to_usize();
    let after = name.text_range().end().to_usize();
    let digit = bytes.first() == Some(&b'.') && bytes.get(1).is_some_and(u8::is_ascii_digit);
    let bracket = bytes == b"." && parsed.text.bytes().get(after) == Some(&b'(');
    (digit || bracket).then_some(at)
}

impl<L: FnMut(&str) -> Option<String>> Runner<L> {
    /// Runs the dot repeater at byte `at` of `parsed`, written on line
    /// `line`.
    pub(super) fn dot_repeat(
        &mut self,
        parsed: &Parsed,
        at: usize,
        line: u32,
        host: &mut dyn Host,
    ) {
        let bytes = parsed.text.bytes();
        let mut end = at + 1;
        while bytes
            .get(end)
            .is_some_and(|&b| b.is_ascii_alphanumeric() || b == b'_')
        {
            end += 1;
        }
        let count_end = if end > at + 1 {
            bytes.get(end).is_some_and(|&b| is_blank(b)).then_some(end)
        } else {
            closing_bracket(bytes, at + 1).map(|close| close + 1)
        };
        let expr = count_end.and_then(|count_end| {
            expression(parsed.text.slice(at + 1, count_end), self.profile)
                .map(|expr| (expr, count_end))
        });
        let Some((expr, count_end)) = expr else {
            let site = self.span(parsed, at, bytes.len());
            self.report(
                site,
                "a dot repeater needs a count, as `.3` then a blank, or `.(n)`".to_owned(),
            );
            return;
        };
        let site = self.span(parsed, at + 1, count_end);
        let times = match host.evaluate(&expr) {
            Ok(value) => count(value),
            Err(message) => {
                self.report(site, message);
                return;
            }
        };
        if times < 1 {
            self.report(
                site,
                format!("a dot repeater's count must be at least 1: {times}"),
            );
            return;
        }
        let whole = self.whole(parsed);
        let mut raw = Traced::default();
        raw.push_made(
            " ",
            Origin::Synthesised {
                inputs: whole,
                call_site: whole,
            },
        );
        let rest = self.copy(parsed, skip_blanks(bytes, count_end), bytes.len());
        raw.push_range(&rest, 0, rest.len());
        let body = BodyLine {
            raw,
            line,
            size_tag: false,
        };
        self.frames.push(Frame {
            source: Source::Repeat(Repeat::counted(times, whole, body)),
            blocks: Vec::new(),
        });
    }
}

/// Where the `)` that closes the `(` at `open` is in `bytes`, outside
/// strings.
fn closing_bracket(bytes: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0_u32;
    let mut i = open;
    let mut after_non_alnum = true;
    while i < bytes.len() {
        let c = bytes[i];
        let quoted = after_non_alnum && (c == b'"' || c == b'\'');
        after_non_alnum = !c.is_ascii_alphanumeric();
        if quoted {
            i += 1;
            while i < bytes.len() && bytes[i] != c {
                i += 1 + usize::from(c == b'"' && bytes[i] == b'\\');
            }
        } else if c == b'(' {
            depth += 1;
        } else if c == b')' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

/// Parses `text` as one expression, or returns `None` if it is not one.
fn expression(text: &str, profile: Profile) -> Option<Expr> {
    let source = format!(" if {text}");
    let split = parse_known(&source, profile, &mut Known::default()).ok()?;
    if !split.lexical.is_empty() || !split.syntax.is_empty() {
        return None;
    }
    let line = SourceFile::cast(split.tree.root())?.lines().next()?;
    let Some(Statement::Directive(directive)) = line.statement() else {
        return None;
    };
    // The count is one word or one bracket, so one operand at most.
    let operand = directive.operands().next()?;
    operand.expr().or_else(|| operand.indirect()?.expr())
}
