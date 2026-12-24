//! Repeats: `DUP`, `REPT` and `WHILE`, following `DupWhileImplementation`,
//! `shouldRepeat` and `dirEDUP` in SjASMPlus 1.24.0's `directives.cpp`,
//! and `PrepareLine` in `parser.cpp`. Measured on SjASMPlus 1.24.0:
//!
//! - A repeat's body is read raw, up to its `EDUP`, `ENDR` or `ENDW`, then
//!   run once for each pass. Defines are substituted afresh on each pass,
//!   and a repeat inside the body is read again each time.
//! - While a body is read, a line's first word is checked after any label
//!   at the start of the line. `DUP`, `REPT` and `WHILE` open another
//!   level, and `EDUP`, `ENDR`, `ENDW` or `ENDM` close one. They are all
//!   lower or all upper case, with an optional `.`, and a word in column 0
//!   is that label. The word ends at the first character that is not a
//!   letter, digit or `_`, and text after it is ignored.
//! - Reading carries on past the end of a file or macro body, so a body
//!   may start in an included file and end in the file that included it.
//! - `DUP n` and `REPT n` run `n` times, as a 32-bit count; a negative
//!   count is refused, and so is a label with no value yet, though its value
//!   in this pass is still used. `DUP n, name` sets the `DEFL` label `name`
//!   to 0, 1, 2 and so on before each pass.
//! - `WHILE` keeps its condition as substituted on its own line, and
//!   evaluates it before each pass, with labels as they are then. It stops
//!   if the condition uses a label with no value yet. `WHILE cond, limit`
//!   runs at most `limit + 1` times, and plain `WHILE` at most 100,001,
//!   then refuses to go on.
//! - An `IF` must end within one pass through the body. An `ELSE`,
//!   `ELSEIF` or `ENDIF` whose `IF` is outside the repeat is refused, and
//!   ends the repeat.
//! - `END` stops the repeat running, and one reached after `END` does not
//!   run at all.

use std::rc::Rc;

use lang198x_syntax::{DiagnosticKind, Span};

use super::super::Syntax;
use super::super::args::comma;
use super::super::words::{identifier, is_label_char, skip_blanks};
use super::macros::BodyLine;
use super::{Frame, Host, Parsed, RawLine, Runner, Source};
use crate::ast::{Expr, Statement, View};
use crate::expand::Running;
use crate::warning::Warning;

/// How many lines repeats may run in one pass, counting one for each time
/// through a body. SjASMPlus sets no limit.
pub(super) const MAX_REPEATED: usize = 10_000_000;

/// How much text a program may run in all, counting each time a line runs.
/// SjASMPlus has no such limit, but a macro that calls itself with a growing
/// argument makes a long line of every line it has, at every level. A fuzzing
/// build stops far sooner, to stay within the fuzzer's time limit.
pub(super) const MAX_TEXT: usize = if cfg!(fuzzing) { 64 * 1024 } else { 1 << 30 };

/// How many times a `WHILE` without a limit may run.
const WHILE_LIMIT: i32 = 100_001;

/// What decides whether a repeat goes round again.
#[derive(Clone)]
enum Test {
    /// A `DUP` or `REPT`: the count left.
    Count,
    /// A `WHILE`: its condition.
    While(Expr),
    /// A `WHILE` whose condition could not be read: it never runs.
    Never,
}

/// A repeat started, without its body.
#[derive(Clone)]
struct Start {
    /// `DUP`, `REPT` or `WHILE`, as SjASMPlus's messages name it.
    name: &'static str,
    test: Test,
    /// SjASMPlus's `RepeatCount`: the count left, or for a `WHILE`, the
    /// passes left before its limit.
    left: i32,
    /// The index label, if any.
    index: Option<String>,
    /// The line that started it.
    site: Span,
    /// A `WHILE`'s condition as SjASMPlus quotes it when warning of a
    /// forward reference in it: from straight after the keyword.
    quoted: String,
}

/// A repeat whose body is being read.
pub(super) struct Collecting {
    start: Start,
    body: Vec<BodyLine>,
    /// How many repeats inside the body are open.
    level: u32,
}

/// A repeat running.
pub(super) struct Repeat {
    start: Start,
    pub(super) body: Rc<[BodyLine]>,
    /// The next body line to run.
    pub(super) next: usize,
    /// How many passes have started.
    passes: i64,
    /// The line that ended its body, where SjASMPlus evaluates a `WHILE`
    /// condition.
    closed_at: Span,
}

impl Repeat {
    /// The line that started it.
    pub(super) fn site(&self) -> Span {
        self.start.site
    }
}

/// What a line's first word does while a body is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Word {
    Opens,
    /// A closing word; `endm` is `ENDM`, which SjASMPlus warns of here.
    Closes {
        endm: bool,
    },
}

/// The repeat word on a raw line read into a body, as `PrepareLine` looks
/// for it: after any label at the start of the line, the first word, read
/// as `getinstr` reads it. With `directives_first`, which `OPT --dirbol`
/// sets, the word may be in column 0 itself.
fn repeat_word(bytes: &[u8], syntax: Syntax) -> Option<Word> {
    let any_case = syntax.any_case;
    if syntax.directives_first
        && let Some(word) = repeat_word_at(bytes, 0, any_case)
    {
        return Some(word);
    }
    let mut at = 0;
    if bytes.first().is_some_and(|&b| is_label_char(b)) {
        while bytes.get(at).is_some_and(|&b| is_label_char(b)) {
            at += 1;
        }
        if bytes.get(at) == Some(&b':') {
            at += 1;
        }
    }
    repeat_word_at(bytes, at, any_case)
}

/// The repeat word after any blanks from `at`, in a mixed case only if
/// `any_case`.
fn repeat_word_at(bytes: &[u8], at: usize, any_case: bool) -> Option<Word> {
    let start = skip_blanks(bytes, at);
    let first = *bytes.get(start)?;
    if !first.is_ascii_alphabetic() && first != b'.' {
        return None;
    }
    let mut end = start + 1;
    while bytes
        .get(end)
        .is_some_and(|&b| b.is_ascii_alphanumeric() || b == b'_')
    {
        end += 1;
    }
    // `getinstr` refuses a word followed by `:`, but the reader has
    // already split the line there.
    let word = &bytes[start..end];
    let word = word.strip_prefix(b".").unwrap_or(word);
    let lower = word.to_ascii_lowercase();
    if !any_case && word != lower.as_slice() && word != lower.to_ascii_uppercase().as_slice() {
        return None;
    }
    match lower.as_slice() {
        b"dup" | b"rept" | b"while" => Some(Word::Opens),
        b"edup" | b"endr" | b"endw" => Some(Word::Closes { endm: false }),
        b"endm" => Some(Word::Closes { endm: true }),
        _ => None,
    }
}

impl<L: FnMut(&str) -> Option<String>> Runner<L> {
    /// Starts reading the body of the repeat `parsed` starts.
    pub(super) fn start_repeat(&mut self, parsed: &Parsed, host: &mut dyn Host) {
        let start = if parsed.directive.as_deref() == Some("while") {
            Some(self.start_while(parsed, host))
        } else {
            self.start_dup(parsed, host)
        };
        if let Some(start) = start {
            self.collecting = Some(Collecting {
                start,
                body: Vec::new(),
                level: 0,
            });
        }
    }

    /// Reads the count and index of a `DUP` or `REPT`. Returns `None`, having
    /// said why, if the repeat does not start, and its body then runs as
    /// ordinary lines.
    fn start_dup(&mut self, parsed: &Parsed, host: &mut dyn Host) -> Option<Start> {
        let name = if parsed.directive.as_deref() == Some("rept") {
            "REPT"
        } else {
            "DUP"
        };
        let expr = self.operand_expr(parsed, 0, "count")?;
        let at = self.whole_of(parsed, &expr);
        self.tell_names(host);
        let value = match host.evaluate_repeat(&expr) {
            Ok(value) => value,
            Err(message) => {
                self.report(at, message);
                return None;
            }
        };
        if value.forward {
            self.report(
                at,
                format!("this {name} count uses a label defined further on"),
            );
        }
        let left = count(value.value);
        if left < 0 {
            self.report(at, format!("a {name} count cannot be negative: {left}"));
            return None;
        }
        let bytes = parsed.text.bytes();
        let mut end = expr.syntax().text_range().end().to_usize();
        let mut index = None;
        if let Some(next) = comma(bytes, end) {
            if let Some((start, stop)) = identifier(bytes, next) {
                index = Some(parsed.text.slice(start, stop).to_owned());
                end = stop;
            } else {
                let site = self.span(parsed, skip_blanks(bytes, next), bytes.len());
                self.report(site, "this is not a name for the index".to_owned());
                end = bytes.len();
            }
        }
        let rest = skip_blanks(bytes, end);
        if rest < bytes.len() {
            let site = self.span(parsed, rest, bytes.len());
            self.report(site, format!("unexpected text after the {name}"));
        }
        Some(Start {
            name,
            test: Test::Count,
            left,
            index,
            site: self.whole(parsed),
            quoted: String::new(),
        })
    }

    /// Reads the condition and limit of a `WHILE`. One that cannot be read
    /// still has its body read, but never runs it.
    fn start_while(&mut self, parsed: &Parsed, host: &mut dyn Host) -> Start {
        let mut start = Start {
            name: "WHILE",
            test: Test::Never,
            left: WHILE_LIMIT,
            index: None,
            site: self.whole(parsed),
            quoted: String::new(),
        };
        let Some(condition) = self.operand_expr(parsed, 0, "condition") else {
            return start;
        };
        let bytes = parsed.text.bytes();
        let condition_end = condition.syntax().text_range().end().to_usize();
        start.quoted = parsed
            .keyword_end
            .and_then(|from| parsed.text.text().get(from..condition_end))
            .unwrap_or_default()
            .trim_end()
            .to_owned();
        let end = skip_blanks(bytes, condition_end);
        if end < bytes.len() {
            if comma(bytes, end).is_none() {
                let site = self.span(parsed, end, bytes.len());
                self.report(site, "unexpected text after the condition".to_owned());
                return start;
            }
            let Some(limit) = self.operand_expr(parsed, 1, "limit") else {
                return start;
            };
            self.tell_names(host);
            match host.evaluate_repeat(&limit) {
                Ok(value) => start.left = count(value.value).wrapping_add(1),
                Err(message) => {
                    let at = self.whole_of(parsed, &limit);
                    self.report(at, message);
                    return start;
                }
            }
        }
        start.test = Test::While(condition);
        start
    }

    /// Reads `raw` into the body being read, and starts the repeat if it
    /// ends the body.
    pub(super) fn collect(&mut self, raw: RawLine) {
        let Some(collecting) = self.collecting.as_mut() else {
            return;
        };
        let mut nested_endm = false;
        match repeat_word(raw.raw.bytes(), self.syntax) {
            Some(Word::Opens) => collecting.level += 1,
            // SjASMPlus warns of each `ENDM` that closes a repeat as the
            // body is read, nested ones included, and again whenever a
            // nested repeat's body is read as it runs.
            Some(Word::Closes { endm }) if collecting.level > 0 => {
                collecting.level -= 1;
                nested_endm = endm;
            }
            Some(Word::Closes { endm }) => {
                let Some(collecting) = self.collecting.take() else {
                    return;
                };
                if endm {
                    self.warn(Some(raw.site), Warning::EndmEndsRepeat);
                }
                // After `END` the frame is dropped before it runs.
                let running = Rc::new(Running {
                    name: collecting.start.name.to_owned(),
                    site: collecting.start.site,
                    defined: None,
                    outer: self.running(),
                });
                self.frames.push(Frame {
                    source: Source::Repeat(Repeat {
                        start: collecting.start,
                        next: collecting.body.len(),
                        body: collecting.body.into(),
                        passes: 0,
                        closed_at: raw.site,
                    }),
                    blocks: Vec::new(),
                    dots: Vec::new(),
                    running: Some(running),
                    instance: None,
                    swaps: self.swaps,
                });
                return;
            }
            None => {}
        }
        collecting.body.push(BodyLine {
            raw: raw.raw,
            line: raw.line,
            size_tag: raw.size_tag,
        });
        if nested_endm {
            self.warn(Some(raw.site), Warning::EndmEndsRepeat);
        }
    }

    /// The innermost repeat has finished a pass through its body, or is
    /// about to start the first. Reports the blocks left open in it, and
    /// starts the next pass if it should. Returns whether it did.
    pub(super) fn repeat_again(&mut self, host: &mut dyn Host) -> bool {
        let Some(frame) = self.frames.last_mut() else {
            return false;
        };
        let Source::Repeat(repeat) = &mut frame.source else {
            return false;
        };
        let blocks = std::mem::take(&mut frame.blocks);
        let start = repeat.start.clone();
        let closed_at = repeat.closed_at;
        for block in blocks.into_iter().rev() {
            self.report(
                block.site,
                format!("this {} has no ENDIF", block.kind.name()),
            );
        }
        let again = match &start.test {
            Test::Never => false,
            Test::Count => {
                let left = start.left.wrapping_sub(1);
                self.set_left(left);
                left >= 0
            }
            Test::While(condition) => {
                self.set_left(start.left.wrapping_sub(1));
                if start.left == 0 {
                    self.report(
                        start.site,
                        "this WHILE has reached its limit, and is not ending".to_owned(),
                    );
                    false
                } else {
                    self.tell_names(host);
                    match host.evaluate_repeat(condition) {
                        Ok(value) => {
                            if value.forward {
                                self.warn(
                                    Some(closed_at),
                                    Warning::ForwardReference(start.quoted.clone()),
                                );
                            }
                            !value.forward && value.value != 0
                        }
                        Err(message) => {
                            self.report(start.site, message);
                            false
                        }
                    }
                }
            }
        };
        if !again {
            return false;
        }
        self.repeated += 1;
        let Some(Frame {
            source: Source::Repeat(repeat),
            ..
        }) = self.frames.last_mut()
        else {
            return false;
        };
        repeat.next = 0;
        let pass = repeat.passes;
        repeat.passes += 1;
        if let Some(index) = &start.index
            && let Err(message) = host.set_index(index, pass)
            && pass == 0
        {
            self.report(start.site, message);
        }
        true
    }

    /// Sets the innermost repeat's count left.
    fn set_left(&mut self, left: i32) {
        if let Some(Frame {
            source: Source::Repeat(repeat),
            ..
        }) = self.frames.last_mut()
        {
            repeat.start.left = left;
        }
    }

    /// An `ELSE`, `ELSEIF` or `ENDIF` whose `IF` is outside the innermost
    /// repeat running ends that repeat, as `dirElseCheckLiveDup` does.
    pub(super) fn break_repeat(&mut self, parsed: &Parsed) {
        let Some(repeat) = self
            .frames
            .iter_mut()
            .rev()
            .find_map(|frame| match &mut frame.source {
                Source::Repeat(repeat) => Some(repeat),
                _ => None,
            })
        else {
            return;
        };
        repeat.start.left = 0;
        repeat.next = repeat.body.len();
        let site = self.whole(parsed);
        self.report(
            site,
            "a conditional block must start and end inside its repeat".to_owned(),
        );
    }

    /// Reports a body still being read when the program ends.
    pub(super) fn finish_collecting(&mut self) {
        if let Some(collecting) = self.collecting.take() {
            let start = collecting.start;
            self.report(
                start.site,
                format!("this {} has no EDUP, ENDR or ENDW", start.name),
            );
        }
    }

    /// Stops the run once repeats have run too many lines, leaving every
    /// macro running.
    pub(super) fn halt(&mut self, host: &mut dyn Host) {
        let site = self
            .frames
            .iter()
            .rev()
            .find_map(|frame| match &frame.source {
                Source::Repeat(repeat) => Some(repeat.site()),
                _ => None,
            })
            .unwrap_or_else(super::nowhere);
        self.report_as(
            DiagnosticKind::Unsupported,
            site,
            format!(
                "repeats ran more than {} lines, and this runner stops there",
                self.max_repeated
            ),
        );
        self.abandon(host);
    }

    /// Stops the run once it has made too much text.
    pub(super) fn halt_on_text(&mut self, host: &mut dyn Host) {
        self.report_as(
            DiagnosticKind::Unsupported,
            super::nowhere(),
            format!(
                "the program ran more than {} bytes of text, and this runner stops there",
                self.max_text
            ),
        );
        self.abandon(host);
    }

    /// Ends the run where it is, leaving every macro running.
    pub(super) fn abandon(&mut self, host: &mut dyn Host) {
        while let Some(frame) = self.frames.pop() {
            if matches!(frame.source, Source::Macro(_)) {
                host.leave_macro();
            }
        }
        self.collecting = None;
    }

    /// The expression that is operand `index` of `parsed`'s directive, if
    /// it parsed cleanly. Otherwise reports why, calling it `what`.
    pub(super) fn operand_expr(
        &mut self,
        parsed: &Parsed,
        index: usize,
        what: &str,
    ) -> Option<Expr> {
        let operand = match parsed.line.statement() {
            Some(Statement::Directive(directive)) => directive.operands().nth(index),
            _ => None,
        };
        let expr = operand
            .as_ref()
            .and_then(|operand| operand.expr().or_else(|| operand.indirect()?.expr()));
        let Some(expr) = expr else {
            let at = self.after_keyword(parsed);
            self.report(at, format!("this {what} is not an expression"));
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
            let text = lang198x_syntax::TextId::Expansion(parsed.id);
            self.diagnostics
                .extend(inside.into_iter().map(|d| (text, d)));
            return None;
        }
        Some(expr)
    }

    /// Where `expr`, from `parsed`, is.
    pub(super) fn whole_of(&self, parsed: &Parsed, expr: &Expr) -> Span {
        let range = expr.syntax().text_range();
        self.span(parsed, range.start().to_usize(), range.end().to_usize())
    }
}

/// A value as SjASMPlus's 32-bit `int` count holds it.
pub(super) fn count(value: i64) -> i32 {
    let low = u32::try_from(value & 0xFFFF_FFFF).unwrap_or(0);
    low.cast_signed()
}
