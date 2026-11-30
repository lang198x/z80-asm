//! Conditional blocks, following `dirIfInternal` in SjASMPlus 1.24.0's
//! `directives.cpp` and `ReadFile` and `SkipFile` in `sjio.cpp`.
//!
//! A block reads its lines in one of two ways, and they find `ELSE`,
//! `ELSEIF` and `ENDIF` differently. Measured on SjASMPlus 1.24.0:
//!
//! - In a branch that runs, the word must start the line, after blanks and
//!   an optional `.`: `lbl: ENDIF` is not seen, and is refused as an
//!   `ENDIF` with no `IF`.
//! - In a branch that is skipped, a label is skipped first, so `lbl: ENDIF`
//!   is seen. A word in column 0 reads as that label, so an unindented
//!   `ENDIF` there is not seen. Nested `IF`s are counted the same way.
//! - The words are all lower or all upper case, as everywhere.
//! - Text after `ENDIF` is refused, while text after `IF`, `ELSE` and
//!   `ELSEIF` is ignored.
//! - A block still open at the end of its file is refused, unless `END`
//!   stopped the program first.

use lang198x_syntax::{Span, TextId};

use super::super::traced::Traced;
use super::super::words::{
    identifier, is_blank, is_label_char, is_label_start, skip_blanks, word_at,
};
use super::{Host, Parsed, Runner};
use crate::ast::{Statement, View};

/// The directives that open a block, as `SkipFile` counts them.
const OPENING: [&str; 6] = ["if", "ifn", "ifused", "ifnused", "ifdef", "ifndef"];

/// A directive that opens a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    If,
    Ifn,
    Ifdef,
    Ifndef,
    Ifused,
    Ifnused,
}

impl Kind {
    pub(super) fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "if" => Self::If,
            "ifn" => Self::Ifn,
            "ifdef" => Self::Ifdef,
            "ifndef" => Self::Ifndef,
            "ifused" => Self::Ifused,
            "ifnused" => Self::Ifnused,
            _ => return None,
        })
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::If => "IF",
            Self::Ifn => "IFN",
            Self::Ifdef => "IFDEF",
            Self::Ifndef => "IFNDEF",
            Self::Ifused => "IFUSED",
            Self::Ifnused => "IFNUSED",
        }
    }
}

/// An open conditional block.
#[derive(Debug, Clone)]
pub(super) struct Block {
    pub(super) kind: Kind,
    /// The line that opened it.
    pub(super) site: Span,
    /// Whether the branch being read runs.
    pub(super) active: bool,
    /// Whether any branch so far has run, SjASMPlus's `orVal`.
    taken: bool,
    /// How many `ELSE`s have been read.
    elses: u32,
    /// How many blocks inside a skipped branch are open.
    nested: u32,
}

/// A word that ends a branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Closing {
    Else,
    Elseif,
    Endif,
}

/// The word that ends a branch at the start of `bytes`, as `ReadFile`
/// looks for it, and where it ends.
pub(super) fn closing_word(bytes: &[u8]) -> Option<(Closing, usize)> {
    let mut start = skip_blanks(bytes, 0);
    if bytes.get(start) == Some(&b'.') {
        start += 1;
    }
    [
        ("elseif", Closing::Elseif),
        ("else", Closing::Else),
        ("endif", Closing::Endif),
    ]
    .into_iter()
    .find(|(word, _)| word_at(bytes, start, word))
    .map(|(word, closing)| (closing, start + word.len()))
}

impl<L: FnMut(&str) -> Option<String>> Runner<L> {
    /// Reads a line of a skipped branch, as `SkipFile` does.
    pub(super) fn skip(&mut self, raw: &Traced, segment: &super::Segment, host: &mut dyn Host) {
        let bytes = raw.bytes();
        let mut start = 0;
        if is_label_start(bytes, 0, true) {
            while bytes.get(start).is_some_and(|&b| is_label_char(b)) {
                start += 1;
            }
            if bytes.get(start) == Some(&b':') {
                start += 1;
            }
        }
        start = skip_blanks(bytes, start);
        if bytes.get(start) == Some(&b'.') {
            start += 1;
        }
        let Some(block) = self.blocks.last_mut().and_then(|blocks| blocks.last_mut()) else {
            return;
        };
        let closing = if OPENING.iter().any(|word| word_at(bytes, start, word)) {
            block.nested += 1;
            None
        } else if word_at(bytes, start, "endif") {
            if block.nested > 0 {
                block.nested -= 1;
                None
            } else {
                Some((Closing::Endif, start + 5))
            }
        } else if word_at(bytes, start, "else") {
            (block.nested == 0).then_some((Closing::Else, start + 4))
        } else if word_at(bytes, start, "elseif") {
            (block.nested == 0).then_some((Closing::Elseif, start + 6))
        } else {
            if word_at(bytes, start, "lua") {
                self.lua = true;
            }
            None
        };
        if let Some((word, end)) = closing {
            self.close(word, raw, end, segment, host);
        }
    }

    /// Ends the innermost block's branch with `word`, which ends at `end` in
    /// `raw`. The rest of the line is substituted, as SjASMPlus does, for
    /// `ELSEIF`'s condition and for what substitution counts.
    pub(super) fn close(
        &mut self,
        word: Closing,
        raw: &Traced,
        end: usize,
        segment: &super::Segment,
        host: &mut dyn Host,
    ) {
        let line_number = self.line_number(segment);
        let mut rest = Traced::default();
        rest.push_range(raw, end, raw.len());
        let substituted = self.substitute(&rest, line_number);
        let Some(block) = self.blocks.last_mut().and_then(|blocks| blocks.last_mut()) else {
            return;
        };
        match word {
            Closing::Endif => {
                let name = block.kind.name();
                if let Some(blocks) = self.blocks.last_mut() {
                    blocks.pop();
                }
                let text = &substituted.text;
                if (0..text.len()).any(|i| !is_blank(text.byte(i))) {
                    let at = text.anchor(0, text.len()).unwrap_or_else(super::nowhere);
                    self.report(
                        at,
                        format!("unexpected text after the ENDIF of this {name}"),
                    );
                }
            }
            Closing::Else => {
                block.elses += 1;
                block.active = !block.active && !block.taken;
                block.taken |= block.active;
                if block.elses > 1 {
                    let name = block.kind.name();
                    let at = raw.anchor(0, end).unwrap_or(block.site);
                    self.report(at, format!("this ELSE is the second in its {name}"));
                }
            }
            Closing::Elseif => {
                let active = !block.active && !block.taken;
                block.active = false;
                if active {
                    let mut text = Traced::default();
                    text.push_range(raw, 0, end);
                    text.push_range(&substituted.text, 0, substituted.text.len());
                    let condition = self.condition(text, host);
                    if let Some(block) = self.blocks.last_mut().and_then(|b| b.last_mut()) {
                        match condition {
                            Some(value) => block.active = value != 0,
                            None => block.taken = true,
                        }
                        block.taken |= block.active;
                    }
                }
            }
        }
    }

    /// Parses and evaluates `text`, an `ELSEIF` line with its condition
    /// substituted. Returns `None`, having reported why, if it has no value.
    fn condition(&mut self, text: Traced, host: &mut dyn Host) -> Option<i64> {
        let parsed = self.parse(text)?;
        self.evaluate(&parsed, host)
    }

    /// Opens the block `parsed` starts.
    pub(super) fn open(&mut self, kind: Kind, parsed: &Parsed, host: &mut dyn Host) {
        let bytes = parsed.text.bytes();
        let rest = parsed.keyword_end.unwrap_or(bytes.len());
        let active = match kind {
            Kind::If | Kind::Ifn => {
                let Some(value) = self.evaluate(parsed, host) else {
                    return;
                };
                (value != 0) == (kind == Kind::If)
            }
            Kind::Ifdef | Kind::Ifndef => {
                let Some((start, end)) = identifier(bytes, rest) else {
                    let at = self.after_keyword(parsed);
                    self.report(at, format!("{} needs a name", kind.name()));
                    return;
                };
                let defined = self.defines.get(parsed.text.slice(start, end)).is_some();
                defined == (kind == Kind::Ifdef)
            }
            Kind::Ifused | Kind::Ifnused => {
                let start = skip_blanks(bytes, rest);
                let used = if start >= bytes.len() {
                    host.is_used(None)
                } else {
                    let mut end = start;
                    while bytes.get(end).is_some_and(|&b| is_label_char(b)) {
                        end += 1;
                    }
                    if end == start || skip_blanks(bytes, end) < bytes.len() {
                        let at = self.after_keyword(parsed);
                        self.report(at, format!("{} takes one label", kind.name()));
                        return;
                    }
                    host.is_used(Some(parsed.text.slice(start, end)))
                };
                used == (kind == Kind::Ifused)
            }
        };
        let site = self.whole(parsed);
        if let Some(blocks) = self.blocks.last_mut() {
            blocks.push(Block {
                kind,
                site,
                active,
                taken: active,
                elses: 0,
                nested: 0,
            });
        }
    }

    /// Evaluates the first operand of `parsed`, an `IF`, `IFN` or `ELSEIF`.
    /// Problems after it are ignored, as SjASMPlus reads no further.
    fn evaluate(&mut self, parsed: &Parsed, host: &mut dyn Host) -> Option<i64> {
        let operand = match parsed.line.statement() {
            Some(Statement::Directive(directive)) => directive.operands().next(),
            _ => None,
        };
        let expr = operand
            .as_ref()
            .and_then(|operand| operand.expr().or_else(|| operand.indirect()?.expr()));
        let text = TextId::Expansion(parsed.id);
        let Some(expr) = expr else {
            let at = self.after_keyword(parsed);
            self.report(at, "this condition is not an expression".to_owned());
            return None;
        };
        let range = expr.syntax().text_range();
        let inside: Vec<_> = parsed
            .problems
            .iter()
            .filter(|problem| range.contains_range(problem.range()))
            .cloned()
            .collect();
        if !inside.is_empty() {
            self.diagnostics
                .extend(inside.into_iter().map(|d| (text, d)));
            return None;
        }
        match host.evaluate(&expr) {
            Ok(value) => Some(value),
            Err(message) => {
                self.report(Span::new(text, range), message);
                None
            }
        }
    }
}
