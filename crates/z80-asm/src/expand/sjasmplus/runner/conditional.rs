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
//! - After `END`, a block reads no more lines: those open end without
//!   complaint, and an `IF` evaluates its condition but opens none. The
//!   rest of a macro body then runs as plain lines, so a skipped branch
//!   runs, and its `ELSE` and `ENDIF` are refused.

use lang198x_syntax::Span;

use super::super::names;
use super::super::traced::Traced;
use super::super::words::{
    identifier, is_blank, is_label_char, is_label_start, skip_blanks, word_at,
};
use super::{Host, Parsed, RawLine, Runner};
use crate::ast::{Line, Statement};
use crate::warning::Warning;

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
    pub(super) fn skip(&mut self, raw: &RawLine, host: &mut dyn Host) {
        let bytes = raw.raw.bytes();
        let mut start = 0;
        // With `OPT --dirbol` a label can't stand before these words.
        if !self.syntax.directives_first && is_label_start(bytes, 0, true) {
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
        let Some(block) = self
            .frames
            .last_mut()
            .and_then(|frame| frame.blocks.last_mut())
        else {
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
            self.close(word, raw, end, host);
        }
    }

    /// Ends the innermost block's branch with `word`, which ends at `end` in
    /// `raw`. The rest of the line is substituted, as SjASMPlus does, for
    /// `ELSEIF`'s condition and for what substitution counts.
    pub(super) fn close(&mut self, word: Closing, raw: &RawLine, end: usize, host: &mut dyn Host) {
        let mut rest = Traced::default();
        rest.push_range(&raw.raw, end, raw.raw.len());
        let substituted = self.substitute(&rest, raw.line, host);
        let Some(block) = self
            .frames
            .last_mut()
            .and_then(|frame| frame.blocks.last_mut())
        else {
            return;
        };
        match word {
            Closing::Endif => {
                let name = block.kind.name();
                if let Some(frame) = self.frames.last_mut() {
                    frame.blocks.pop();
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
                    let at = raw.raw.anchor(0, end).unwrap_or(block.site);
                    self.report(at, format!("this ELSE is the second in its {name}"));
                }
            }
            Closing::Elseif => {
                let active = !block.active && !block.taken;
                block.active = false;
                if active {
                    let mut text = Traced::default();
                    text.push_range(&raw.raw, 0, end);
                    text.push_range(&substituted.text, 0, substituted.text.len());
                    let condition = self.condition(text, host);
                    if let Some(block) = self.frames.last_mut().and_then(|f| f.blocks.last_mut()) {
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
        self.evaluate(&parsed, true, host)
    }

    /// Opens the block `parsed` starts.
    pub(super) fn open(&mut self, kind: Kind, parsed: &Parsed, host: &mut dyn Host) {
        let bytes = parsed.text.bytes();
        let rest = parsed.keyword_end.unwrap_or(bytes.len());
        let active = match kind {
            Kind::If | Kind::Ifn => {
                let Some(value) = self.evaluate(parsed, false, host) else {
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
                let at = self.after_keyword(parsed);
                let name = if start >= bytes.len() {
                    let Some(name) = self.last_defined.clone() else {
                        self.report(at, "[IFUSED/IFNUSED] no label defined ahead".to_owned());
                        return;
                    };
                    name
                } else {
                    let mut end = start;
                    while bytes.get(end).is_some_and(|&b| is_label_char(b)) {
                        end += 1;
                    }
                    let written = parsed.text.slice(start, end);
                    let bare = written.strip_prefix('!').unwrap_or(written);
                    let bare = bare.strip_prefix(['.', '@']).unwrap_or(bare);
                    if !bare.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
                        self.report(
                            at,
                            format!("Invalid character at start of labelname: {bare}"),
                        );
                        return;
                    }
                    if skip_blanks(bytes, end) < bytes.len() {
                        self.report(at, format!("{} takes one label", kind.name()));
                        return;
                    }
                    names::reference(written, &self.naming())
                };
                let used = host.is_used(Some(&name));
                used == (kind == Kind::Ifused)
            }
        };
        if self.ended {
            return;
        }
        let site = self.whole(parsed);
        if let Some(frame) = self.frames.last_mut() {
            frame.blocks.push(Block {
                kind,
                site,
                active,
                taken: active,
                elses: 0,
                nested: 0,
            });
        }
    }

    /// Runs `END`. SjASMPlus's `ReadFile` and `SkipFile` read no more lines
    /// after it, so every block open ends. No Lua block is open: `END` in
    /// one is skipped.
    pub(super) fn end(&mut self) {
        self.ended = true;
        for frame in &mut self.frames {
            frame.blocks.clear();
        }
    }

    /// Evaluates the first operand of `parsed`, an `IF`, `IFN` or, where
    /// `elseif`, an `ELSEIF`. Problems after it are ignored, as SjASMPlus
    /// reads no further. A label with no value yet in this pass is warned
    /// of, quoting the line as `dirIfIfn` and `dirELSEIF` do: from the
    /// keyword, or for `ELSEIF` from the character after it.
    fn evaluate(&mut self, parsed: &Parsed, elseif: bool, host: &mut dyn Host) -> Option<i64> {
        let expr = self.operand_expr(parsed, 0, "condition")?;
        self.tell_names(host);
        match host.evaluate_condition(&expr) {
            Ok(value) => {
                if value.forward {
                    let text = parsed.text.text();
                    let from = if elseif {
                        parsed.keyword_end.map(|end| end + 1)
                    } else {
                        keyword_start(&parsed.line)
                    };
                    let quoted = from
                        .and_then(|from| text.get(from..))
                        .unwrap_or_default()
                        .trim_end()
                        .to_owned();
                    let site = self.whole(parsed);
                    self.warn(Some(site), Warning::ForwardReference(quoted));
                }
                Some(value.value)
            }
            Err(message) => {
                let at = self.whole_of(parsed, &expr);
                self.report(at, message);
                None
            }
        }
    }
}

/// Where the directive's keyword starts on `line`, its dot included.
fn keyword_start(line: &Line) -> Option<usize> {
    match line.statement()? {
        Statement::Directive(directive) => {
            Some(directive.keyword()?.text_range().start().to_usize())
        }
        _ => None,
    }
}
