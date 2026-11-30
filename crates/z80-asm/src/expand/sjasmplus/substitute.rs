//! Textual substitution of defines and macro arguments.
//!
//! This follows `ReplaceDefine` and `ReplaceDefineInternal` in SjASMPlus's
//! `parser.cpp`, `GrowSubId` in `reader.cpp` and `CDefineTable::Get` in
//! `tables.cpp`, at tag `v1.24.0`. One pass copies the line, dropping
//! comments and swapping each name for its value; passes repeat, up to 31,
//! until one swaps nothing. Measured on SjASMPlus 1.24.0:
//!
//! - A name splits into parts where an underscore run starts or ends, and
//!   every run of parts is a candidate: with `X` defined as 5, `X_lbl`
//!   reads as `5_lbl`. A part that starts with `_` is a candidate only at
//!   the start of the name.
//! - A name straight after a digit is still a name: `1X` reads as `15`.
//! - Strings and comments are never changed, and comments are dropped. A
//!   block comment that closes leaves a space, and one left open swallows
//!   the rest of the line, even on the next pass.
//! - After `DEFINE`, `UNDEFINE`, `DEFARRAY`, `IFDEF`, `IFNDEF` or `MACRO`,
//!   the rest of the line takes macro arguments but no defines.
//! - `__COUNTER__` counts up from 0 each time it is read, and `__LINE__` is
//!   the current line.
//! - A `DEFARRAY` name takes an index in `[ ]`, or `[#]` for its size.
//! - A `_` with spaces on both sides, next to a substitution, glues the
//!   text around it together once no more substitutions are made.

use std::collections::HashMap;

use lang198x_syntax::{ExpansionBuilder, Origin, Provenance, Span, TextId, TextRange, TextSize};

use super::traced::Traced;

/// How many passes `ReplaceDefine` makes before giving up.
const MAX_PASSES: usize = 31;

/// SjASMPlus's `LINEMAX`: a pass stops copying at this many bytes.
const LINE_MAX: usize = 2048;

/// The byte SjASMPlus marks a glueing `_` with until it glues. No line holds
/// one otherwise.
const GLUE: u8 = b'\n';

/// The directives after which defines are not substituted.
const DEFINE_DIRECTIVES: [&str; 8] = [
    "define+",
    "define",
    "undefine",
    "defarray+",
    "defarray",
    "ifdef",
    "ifndef",
    "macro",
];

/// What a define stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Value {
    /// Text, as `DEFINE` gives it.
    Text(Traced),
    /// The items of a `DEFARRAY`.
    Array(Vec<Traced>),
}

/// The defines in force.
#[derive(Debug, Clone, Default)]
pub(crate) struct Defines {
    values: HashMap<String, Value>,
    counter: i64,
    /// The longest name ever defined. A longer run of name parts cannot
    /// match, so it is not looked up: a long name is tried part by part, and
    /// looking each run up would cost its whole length every time.
    longest: usize,
}

impl Defines {
    /// Defines `name`, replacing any value it had.
    pub(crate) fn set(&mut self, name: &str, value: Value) {
        self.longest = self.longest.max(name.len());
        self.values.insert(name.to_owned(), value);
    }

    /// Removes `name`, and returns whether it was defined.
    pub(crate) fn remove(&mut self, name: &str) -> bool {
        self.values.remove(name).is_some()
    }

    /// Returns what `name` stands for, if it is defined.
    pub(crate) fn get(&self, name: &str) -> Option<&Value> {
        self.values.get(name)
    }
}

/// A problem found while substituting, at the text it concerns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Problem {
    pub(crate) at: Option<Span>,
    pub(crate) message: String,
}

/// What substitution needs besides the line.
///
/// Each pass that changes the line is added to `provenance` as an
/// expansion, and the next pass copies from it, so a value inside a value
/// traces through every step: with `A` defined as `B` and `B` as `3`, the
/// `3` was expanded where `B` stood, which was expanded where `A` was
/// written. Values and arguments should likewise be copied from the text
/// that defined them, so that their own steps are kept.
pub(crate) struct Substituter<'a, E> {
    /// Where each pass's text is added.
    pub(crate) provenance: &'a mut Provenance,
    /// The defines in force. `__COUNTER__` counts here.
    pub(crate) defines: &'a mut Defines,
    /// The arguments of the macro running, innermost first, or `None`
    /// outside any macro.
    pub(crate) args: Option<&'a [(String, Traced)]>,
    /// The line `__LINE__` reads as.
    pub(crate) line: u32,
    /// How many block comments are open. Like SjASMPlus's `comlin`, this is
    /// separate from the reader's count: only lines that are substituted
    /// change it.
    pub(crate) comments: &'a mut u32,
    /// Evaluates the expression at the start of a text, for a `DEFARRAY`
    /// index. Returns its value and how many bytes it took, or `None` if it
    /// is not an expression or uses a label with no value yet. Blanks after
    /// it may be taken or left.
    pub(crate) evaluate: E,
}

impl<E: FnMut(&str) -> Option<(i64, usize)>> Substituter<'_, E> {
    /// Substitutes `line`, as `ReplaceDefine` does, and returns the result
    /// with any problems found.
    pub(crate) fn substitute(&mut self, line: &Traced) -> (Traced, Vec<Problem>) {
        let mut pass = Pass {
            glue: false,
            problems: Vec::new(),
        };
        let mut current = line.clone();
        for _ in 0..MAX_PASSES {
            let (out, changed) = self.pass(&mut current, &mut pass);
            if !changed {
                return (out, pass.problems);
            }
            current = self.register(out);
        }
        for index in 0..current.len() {
            if current.byte(index) == GLUE {
                current.set_byte(index, b'_');
            }
        }
        pass.problems.push(Problem {
            at: current.anchor(0, current.len()),
            message: format!("substitution did not finish after {MAX_PASSES} passes"),
        });
        (current, pass.problems)
    }

    /// Adds `text` to the provenance as an expansion, and returns it as text
    /// copied from there. If it cannot be added, it is returned as it is.
    /// A glueing mark is added as the `_` it was, and stays marked.
    fn register(&mut self, mut text: Traced) -> Traced {
        let marks: Vec<usize> = (0..text.len()).filter(|&i| text.byte(i) == GLUE).collect();
        for &mark in &marks {
            text.set_byte(mark, b'_');
        }
        let mut builder = ExpansionBuilder::new();
        for (range, origin) in text.pieces() {
            builder.push(text.slice(range.start, range.end), origin);
        }
        let registered = builder
            .finish()
            .ok()
            .filter(|expansion| expansion.text() == text.text())
            .and_then(|expansion| self.provenance.add(expansion).ok())
            .zip(TextSize::of(text.text()).and_then(|len| TextRange::at(TextSize::ZERO, len)));
        let Some((id, range)) = registered else {
            for mark in marks {
                text.set_byte(mark, GLUE);
            }
            return text;
        };
        let mut copied = Traced::default();
        copied.push_copied(
            text.text(),
            Span::new(TextId::Expansion(id), range),
            |from| Origin::Source { from },
        );
        for mark in marks {
            copied.set_byte(mark, GLUE);
        }
        copied
    }

    /// One pass of `ReplaceDefineInternal` over `input`, which may mark
    /// glueing underscores in it. Returns the result and whether it changed
    /// anything.
    fn pass(&mut self, input: &mut Traced, state: &mut Pass) -> (Traced, bool) {
        let mut out = Traced::default();
        let mut replaced = false;
        let mut define_directive = false;
        let mut after_non_alnum_next = true;
        let mut i = 0;
        while i < input.len() && out.len() < LINE_MAX {
            let (c1, c2) = (input.byte(i), input.byte(i + 1));
            let after_non_alnum = after_non_alnum_next;
            after_non_alnum_next = !c1.is_ascii_alphanumeric();
            if c1 == b'/' && c2 == b'*' {
                i += 2;
                *self.comments = self.comments.saturating_add(1);
                continue;
            }
            if *self.comments > 0 {
                if c1 == b'*' && c2 == b'/' {
                    if *self.comments == 1
                        && let Some(at) = input.anchor(i, i + 2)
                    {
                        let origin = Origin::Synthesised {
                            inputs: at,
                            call_site: at,
                        };
                        out.push_made(" ", origin);
                    }
                    *self.comments -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
                continue;
            }
            if c1 == b';' || (c1 == b'/' && c2 == b'/') {
                break;
            }
            if after_non_alnum && (c1 == b'"' || c1 == b'\'') {
                i = copy_string(input, i, &mut out);
                continue;
            }
            if !(c1.is_ascii_alphabetic() || c1 == b'_') {
                out.push_from(input, i);
                i += 1;
                continue;
            }
            define_directive |= after_non_alnum
                && DEFINE_DIRECTIVES
                    .iter()
                    .any(|word| keyword_at(input, i, word));
            i = self.name(input, i, define_directive, &mut out, &mut replaced, state);
        }
        if out.len() + 1 >= LINE_MAX {
            state.problems.push(Problem {
                at: out.anchor(0, out.len()),
                message: format!(
                    "the line is longer than {LINE_MAX} characters after substitution"
                ),
            });
        }
        out.trim_to_valid();
        if !replaced && state.glue {
            state.glue = false;
            return (glue(&out), true);
        }
        if !state.glue && (0..out.len()).all(|index| is_blank(out.byte(index))) {
            out.truncate(0);
        }
        (out, replaced)
    }

    /// Copies or substitutes the name starting at `start`, part by part, as
    /// the loop round `GrowSubId` does. Returns where the name ends.
    fn name(
        &mut self,
        input: &mut Traced,
        start: usize,
        define_directive: bool,
        out: &mut Traced,
        replaced: &mut bool,
        state: &mut Pass,
    ) -> usize {
        let whole = start;
        let mut part = start;
        let mut i = start;
        loop {
            grow(input, &mut i);
            let inside = input.byte(part) != b'_' || part == whole;
            let possible = inside && i - part <= self.longest_name();
            let candidate = if possible { input.slice(part, i) } else { "" };
            let mut found = Found::Nothing;
            if let Some(args) = self.args.filter(|_| possible)
                && let Some((_, value)) = args.iter().find(|(name, _)| name == candidate)
            {
                found = Found::Value(value.clone());
            } else if !define_directive && possible {
                let candidate = candidate.to_owned();
                found = self.define(input, &candidate, part, &mut i, state);
            }
            if matches!(found, Found::Nothing) && !is_label_char(input.byte(i)) {
                // No run of parts from here matched: copy the first part.
                i = part;
                grow(input, &mut i);
                found = Found::Name;
            }
            if found.counts() {
                *replaced = true;
                mark_glue(out, input, i, state);
            }
            let advanced = !matches!(found, Found::Nothing);
            match found {
                Found::Nothing => {}
                Found::Name => {
                    let room = LINE_MAX.saturating_sub(out.len());
                    out.push_range(input, part, i.min(part + room));
                }
                Found::Value(value) => {
                    if let Some(call_site) = input.anchor(part, i) {
                        out.push_value(&value, call_site, LINE_MAX);
                    }
                }
                Found::Made(text) => {
                    if let Some(call_site) = input.anchor(part, i) {
                        let origin = Origin::Synthesised {
                            inputs: call_site,
                            call_site,
                        };
                        let room = LINE_MAX.saturating_sub(out.len()).min(text.len());
                        out.push_made(&text[..room], origin);
                    }
                }
            }
            if advanced {
                part = i;
            }
            if !is_label_char(input.byte(i)) {
                return i;
            }
        }
    }

    /// The longest name a run of parts could match: a define, an argument,
    /// or `__COUNTER__`.
    fn longest_name(&self) -> usize {
        let args = self.args.map_or(0, |args| {
            args.iter().map(|(name, _)| name.len()).max().unwrap_or(0)
        });
        self.defines.longest.max(args).max("__COUNTER__".len())
    }

    /// Looks `name`, which starts at `part`, up as a define, as
    /// `CDefineTable::Get` and the `DEFARRAY` code after it do. An array
    /// index moves `i` past it.
    fn define(
        &mut self,
        input: &Traced,
        name: &str,
        part: usize,
        i: &mut usize,
        state: &mut Pass,
    ) -> Found {
        match name {
            "__COUNTER__" => {
                let value = self.defines.counter;
                self.defines.counter += 1;
                return Found::Made(value.to_string());
            }
            "__LINE__" => return Found::Made(self.line.to_string()),
            _ => {}
        }
        let items = match self.defines.get(name) {
            None => return Found::Nothing,
            Some(Value::Text(value)) => return Found::Value(value.clone()),
            Some(Value::Array(items)) => items.clone(),
        };
        *i = skip_blanks(input, *i);
        if input.byte(*i) != b'[' {
            state.problems.push(Problem {
                at: input.anchor(part, *i),
                message: format!("`{name}` is an array and needs an index in [ ]"),
            });
            return Found::Name;
        }
        if input.slice(*i, *i + 3) == "[#]" {
            *i += 3;
            return Found::Made(items.len().to_string());
        }
        let expression = *i + 1;
        let evaluated = (self.evaluate)(input.rest(expression))
            .map(|(index, used)| (index, skip_blanks(input, expression + used)));
        if let Some((index, close)) = evaluated
            && input.byte(close) == b']'
        {
            *i = close + 1;
            return match usize::try_from(index)
                .ok()
                .and_then(|index| items.get(index))
            {
                Some(item) => Found::Value(item.clone()),
                None => {
                    state.problems.push(Problem {
                        at: input.anchor(part, *i),
                        message: format!(
                            "the index {index} is outside `{name}`, which has {} items",
                            items.len()
                        ),
                    });
                    Found::Made(String::new())
                }
            };
        }
        // The index cannot be worked out yet: copy the name and `[`, and
        // carry on inside the brackets.
        *i = expression;
        Found::Name
    }
}

/// The state that lasts across the passes of one substitution.
struct Pass {
    /// Whether a glueing `_` is marked and waiting.
    glue: bool,
    problems: Vec<Problem>,
}

/// What a run of name parts turned into.
enum Found {
    /// Nothing yet: the run may grow.
    Nothing,
    /// The name as written, up to where reading stopped. This does not
    /// count as a substitution.
    Name,
    /// A value to copy in.
    Value(Traced),
    /// Text made up: a count or a line number.
    Made(String),
}

impl Found {
    /// Whether this counts as a substitution, so that another pass runs.
    fn counts(&self) -> bool {
        matches!(self, Self::Value(_) | Self::Made(_))
    }
}

/// Grows a name part from `i`, as `GrowSubId` does: over label characters,
/// stopping where an underscore run starts or ends.
fn grow(input: &Traced, i: &mut usize) {
    let underscore = input.byte(*i) == b'_';
    while is_label_char(input.byte(*i)) {
        *i += 1;
        if (input.byte(*i) == b'_') != underscore {
            break;
        }
    }
}

/// Copies the string starting at `start` unchanged, and returns where it
/// ends. In `"` strings a `\` escapes the next character.
fn copy_string(input: &Traced, start: usize, out: &mut Traced) -> usize {
    let quote = input.byte(start);
    out.push_from(input, start);
    let mut i = start + 1;
    while i < input.len() && input.byte(i) != quote {
        if quote == b'"' && input.byte(i) == b'\\' && i + 1 < input.len() {
            out.push_from(input, i);
            i += 1;
        }
        out.push_from(input, i);
        i += 1;
    }
    if i < input.len() {
        out.push_from(input, i);
        i += 1;
    }
    i
}

/// Marks a `_` with blanks on both sides, just before the substitution in
/// `out` or just after it in `input` at `after`, for glueing later.
fn mark_glue(out: &mut Traced, input: &mut Traced, after: usize, state: &mut Pass) {
    let end = out.len();
    let mut g = end;
    while g > 0 {
        g -= 1;
        let byte = out.byte(g);
        if byte == GLUE || !is_blank(byte) {
            break;
        }
    }
    if g > 0 && g + 1 < end && out.byte(g) == b'_' && is_blank(out.byte(g - 1)) {
        out.set_byte(g, GLUE);
        state.glue = true;
    }
    let mut g = after;
    while input.byte(g) != GLUE && is_blank(input.byte(g)) {
        g += 1;
    }
    if after < g && input.byte(g) == b'_' && is_blank(input.byte(g + 1)) {
        input.set_byte(g, GLUE);
        state.glue = true;
    }
}

/// Glues the text round each marked `_`, dropping it and the blanks on both
/// sides. A mark with nothing on one side becomes a `_` again.
fn glue(text: &Traced) -> Traced {
    let mut out = Traced::default();
    let mut i = 0;
    while i < text.len() {
        if text.byte(i) == GLUE {
            let mut left = out.len();
            while left > 0 && is_blank(out.byte(left - 1)) {
                left -= 1;
            }
            let mut right = i;
            while is_blank(text.byte(right)) {
                right += 1;
            }
            if left == 0 || right >= text.len() {
                out.push_from(text, i);
                let last = out.len() - 1;
                out.set_byte(last, b'_');
                i += 1;
            } else {
                out.truncate(left);
                i = right;
            }
            continue;
        }
        out.push_from(text, i);
        i += 1;
    }
    out
}

/// Whether `word` starts at `i`, as `cmphstr` matches it: all lower case or
/// all upper case, and followed by the end, a blank or a block comment.
/// `cmphstr` also allows a line comment there, but that drops the rest of
/// the line, so whether the word counts makes no difference.
fn keyword_at(input: &Traced, i: usize, word: &str) -> bool {
    let upper = input.byte(i).is_ascii_uppercase();
    let matches = word.bytes().enumerate().all(|(k, c)| {
        let want = if upper { c.to_ascii_uppercase() } else { c };
        input.byte(i + k) == want
    });
    let next = i + word.len();
    matches
        && match input.byte(next) {
            0 => true,
            b'/' => input.byte(next + 1) == b'*',
            byte => is_blank(byte),
        }
}

/// The first byte from `i` on that is not a blank.
fn skip_blanks(input: &Traced, mut i: usize) -> usize {
    while is_blank(input.byte(i)) {
        i += 1;
    }
    i
}

/// Whether `c` may be part of a label, as `islabchar` decides.
fn is_label_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'?' | b'!' | b'#' | b'@')
}

/// SjASMPlus's `White`: any control character or space, but not the end.
fn is_blank(c: u8) -> bool {
    c != 0 && c <= b' '
}

#[cfg(test)]
mod tests;
