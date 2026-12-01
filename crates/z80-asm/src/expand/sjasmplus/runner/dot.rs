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
//! - Each copy runs where the dot repeater stands. A copy that reads on
//!   reads the lines after the dot repeater, from the file, macro or repeat
//!   it is in, before the next copy runs. So `.2 IF 1` takes the next block
//!   up to `ENDIF`, then the block after that; `.2 MACRO m` defines `m` from
//!   the lines after it, then is refused, as `m` is taken.
//! - A copy is never an `ELSE`, `ELSEIF` or `ENDIF` of a block around it,
//!   and never joins the lines after it to close a `{`.
//! - Copies still run after `END`.

use lang198x_syntax::{Origin, Span};

use super::super::traced::Traced;
use super::super::words::{is_blank, skip_blanks};
use super::macros::BodyLine;
use super::repeats::count;
use super::{Host, Parsed, RawLine, Runner, brought_in};
use crate::Profile;
use crate::ast::{Expr, SourceFile, Statement, View};
use crate::parser::{Known, parse_known};

/// A dot repeater with copies still to run, kept in the frame it was
/// written in.
pub(super) struct Dot {
    /// The rest of the line, which each copy runs.
    line: BodyLine,
    /// How many copies are still to run.
    left: i32,
    /// The dot repeater's line.
    site: Span,
    /// How many blocks its frame had open when it started. While a copy's
    /// block is open, the next copy waits.
    blocks: usize,
}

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
        let Some(frame) = self.frames.last_mut() else {
            return;
        };
        frame.dots.push(Dot {
            line: BodyLine {
                raw,
                line,
                size_tag: false,
            },
            left: times,
            site: whole,
            blocks: frame.blocks.len(),
        });
    }

    /// The next copy of the innermost frame's innermost dot repeater, if
    /// one is ready. A copy waits while the block or `LUA` block the last
    /// copy opened is open, unless `END` has run, after which SjASMPlus
    /// reads no more lines.
    pub(super) fn next_copy(&mut self) -> Option<RawLine> {
        let frame = self.frames.last_mut()?;
        let dot = frame.dots.last_mut()?;
        if !self.ended && (self.lua || frame.blocks.len() > dot.blocks) {
            return None;
        }
        dot.left -= 1;
        self.repeated += 1;
        let mut raw = brought_in(&dot.line, dot.site);
        raw.copy = true;
        if dot.left < 1 {
            frame.dots.pop();
        }
        Some(raw)
    }

    /// Whether the innermost frame has a dot repeater with copies to run.
    pub(super) fn has_copies(&self) -> bool {
        self.frames
            .last()
            .is_some_and(|frame| !frame.dots.is_empty())
    }

    /// The innermost frame has no more lines while a copy waits. Reports
    /// what the last copy left open, as SjASMPlus's `ReadFile` finds no
    /// `ENDIF` for it, so the next copy can run. Returns whether one waits.
    pub(super) fn release_copy(&mut self) -> bool {
        let Some(frame) = self.frames.last_mut() else {
            return false;
        };
        let Some(dot) = frame.dots.last() else {
            return false;
        };
        let open = frame.blocks.split_off(dot.blocks.min(frame.blocks.len()));
        self.lua = false;
        for block in open.into_iter().rev() {
            self.report(
                block.site,
                format!("this {} has no ENDIF", block.kind.name()),
            );
        }
        true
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
