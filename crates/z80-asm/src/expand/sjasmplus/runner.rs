//! Running a SjASMPlus 1.24.0 program, one segment at a time.
//!
//! SjASMPlus reads a segment, substitutes it and runs it before it reads the
//! next. The runner does the same and hands each line that assembles to the
//! host. It handles what SjASMPlus does before assembling: the conditional
//! blocks, `DEFINE` and `UNDEFINE`, `INCLUDE` and `END`. Macros, repeats,
//! `DEFARRAY` and Lua come in later steps and are reported as unsupported.
//!
//! The runner makes one pass. SjASMPlus makes three, so the host makes a
//! runner for each and keeps its labels between them.

mod conditional;
mod directive;

use std::collections::{HashMap, VecDeque};

use lang198x_syntax::{
    Diagnostic, DiagnosticKind, ExpansionBuilder, FileId, Origin, Provenance, Span, TextId,
    TextRange, TextSize,
};

use super::line::line;
use super::reader::{Reader, Segment};
use super::substitute::{Defines, Problem, Substituted, Substituter, Value};
use super::traced::Traced;
use crate::Profile;
use crate::ast::{Expr, Line, SourceFile, Statement, View};
use crate::expand::ActiveLine;
use crate::parser::{Known, parse_known};

use conditional::{Block, Kind};

/// What the runner needs from the assembler.
pub(crate) trait Host {
    /// Evaluates `expr` with what the host knows in this pass, for an `IF`,
    /// `IFN` or `ELSEIF`. A label with no value yet is not an error here:
    /// SjASMPlus warns and carries on.
    ///
    /// # Errors
    ///
    /// A message saying why the expression has no value. The runner reports
    /// it and opens no block, as SjASMPlus does for a syntax error.
    fn evaluate(&mut self, expr: &Expr) -> Result<i64, String>;

    /// Says whether the label `name` is used anywhere, for `IFUSED` and
    /// `IFNUSED`. `None` asks about the last label defined.
    fn is_used(&mut self, name: Option<&str>) -> bool;
}

/// A line substituted, registered and parsed.
struct Parsed {
    line: Line,
    text: Traced,
    id: lang198x_syntax::ExpansionId,
    /// Where the directive's keyword ends in `text`, if the line has one.
    keyword_end: Option<usize>,
    /// The directive's name in lower case, without a leading dot.
    directive: Option<String>,
    /// The lexer's and parser's problems, in `text`.
    problems: Vec<Diagnostic>,
}

/// Runs a SjASMPlus program for one pass.
pub(crate) struct Runner<L> {
    reader: Reader<L>,
    profile: Profile,
    provenance: Provenance,
    defines: Defines,
    known: Known,
    /// The block comments substitution has open, SjASMPlus's `comlin`.
    comments: u32,
    /// The conditional blocks open in each open file, innermost last.
    blocks: Vec<Vec<Block>>,
    /// Whether a `LUA` block is being skipped.
    lua: bool,
    /// A macro or repeat body being skipped, until steps 4d and 4e run them.
    body: Option<Body>,
    queue: VecDeque<ActiveLine>,
    /// A conditional whose line has a label: it opens once the host has the
    /// label.
    pending: Option<(Kind, Parsed)>,
    ended: bool,
    /// Where each line starts in each file, for `__LINE__`.
    line_starts: HashMap<FileId, Vec<usize>>,
    diagnostics: Vec<(TextId, Diagnostic)>,
}

impl<L: FnMut(&str) -> Option<String>> Runner<L> {
    /// Prepares to run `text`, the root file named `path`, with `defines`
    /// in force. [`predefined`] gives the ones SjASMPlus starts each pass
    /// with. `search_paths` and `loader` find included files, as
    /// [`Reader::new`] says.
    pub(crate) fn new(
        path: &str,
        text: &str,
        search_paths: Vec<String>,
        loader: L,
        profile: Profile,
        defines: Defines,
    ) -> Self {
        let mut runner = Self {
            reader: Reader::new(path, text, search_paths, loader),
            profile,
            provenance: Provenance::new(),
            defines,
            known: Known::default(),
            comments: 0,
            blocks: vec![Vec::new()],
            lua: false,
            body: None,
            queue: VecDeque::new(),
            pending: None,
            ended: false,
            line_starts: HashMap::new(),
            diagnostics: Vec::new(),
        };
        runner.set_file_defines(true);
        runner
    }

    /// Returns where every expansion's text came from.
    pub(crate) fn provenance(&self) -> &Provenance {
        &self.provenance
    }

    /// Returns the defines in force.
    pub(crate) fn defines(&self) -> &Defines {
        &self.defines
    }

    /// Returns the problems found so far: the reader's, then the runner's.
    pub(crate) fn diagnostics(&self) -> Vec<(TextId, Diagnostic)> {
        self.reader
            .diagnostics()
            .iter()
            .map(|(file, d)| (TextId::File(*file), d.clone()))
            .chain(self.diagnostics.iter().cloned())
            .collect()
    }

    /// Runs segments until one gives a line for the host, and returns it.
    /// Returns `None` once the program has finished.
    pub(crate) fn next_line(&mut self, host: &mut dyn Host) -> Option<ActiveLine> {
        loop {
            if let Some(line) = self.queue.pop_front() {
                return Some(line);
            }
            if let Some((kind, parsed)) = self.pending.take() {
                self.open(kind, &parsed, host);
                continue;
            }
            if self.ended {
                return None;
            }
            match self.reader.next() {
                Some(segment) => self.segment(&segment, host),
                None => self.file_ended(),
            }
        }
    }

    /// The innermost open file has no more segments.
    fn file_ended(&mut self) {
        for block in self.blocks.pop().unwrap_or_default().into_iter().rev() {
            self.report(
                block.site,
                format!("this {} has no ENDIF", block.kind.name()),
            );
        }
        self.lua = false;
        if self.reader.leave() {
            self.set_file_defines(false);
        } else {
            self.ended = true;
        }
    }

    fn segment(&mut self, segment: &Segment, host: &mut dyn Host) {
        let Some(file) = usize::try_from(segment.file.get())
            .ok()
            .and_then(|index| self.reader.files().get(index))
        else {
            return;
        };
        let (raw, problem) = line(file, segment.file, segment);
        if let Some(message) = problem {
            // SjASMPlus stops at a line that is too long.
            let site = Span::new(TextId::File(segment.file), segment.range);
            self.report(site, message);
            self.ended = true;
            return;
        }
        if let Some(body) = self.body {
            self.body = body.after(raw.bytes());
            return;
        }
        if self.lua {
            let bytes = raw.bytes();
            let start = super::words::skip_blanks(bytes, 0);
            if super::words::word_at(bytes, start, "endlua") {
                self.lua = false;
            }
            return;
        }
        match self.blocks.last().and_then(|blocks| blocks.last()) {
            Some(block) if !block.active => {
                self.skip(&raw, segment, host);
                return;
            }
            Some(_) => {
                if let Some((word, end)) = conditional::closing_word(raw.bytes()) {
                    self.close(word, &raw, end, segment, host);
                    return;
                }
            }
            None => {}
        }
        if segment.size_tag {
            let site = Span::new(TextId::File(segment.file), segment.range);
            self.report_as(
                DiagnosticKind::Unsupported,
                site,
                "size tags, `::` and `:.:`, are not supported yet".to_owned(),
            );
            return;
        }
        self.run(&raw, segment, host);
    }

    /// Runs a line that is not skipped.
    fn run(&mut self, raw: &Traced, segment: &Segment, host: &mut dyn Host) {
        let line_number = self.line_number(segment);
        let substituted = self.substitute(raw, line_number);
        if substituted.text.is_empty() {
            return;
        }
        let line_comment = substituted.line_comment;
        let text = self.join_braces(substituted.text);
        let Some(parsed) = self.parse(text) else {
            return;
        };
        // The parser reads an unknown word as a call, since a macro may come
        // from elsewhere; only a call to a macro defined above is one.
        if let Some(Statement::MacroCall(call)) = parsed.line.statement()
            && call
                .name()
                .is_some_and(|name| self.known.macros.contains(name.text()))
        {
            self.report_parse_problems(&parsed, false);
            self.unsupported(&parsed, "macro calls are not supported yet");
            return;
        }
        let directive = parsed.directive.as_deref().unwrap_or("");
        let handled = matches!(
            directive,
            "if" | "ifn"
                | "ifdef"
                | "ifndef"
                | "ifused"
                | "ifnused"
                | "else"
                | "elseif"
                | "endif"
                | "define"
                | "undefine"
                | "defarray"
                | "include"
                | "includelua"
                | "lua"
                | "macro"
                | "dup"
                | "rept"
                | "while"
        );
        self.report_parse_problems(&parsed, handled);
        if !handled {
            let ended = directive == "end";
            self.hand_over(&parsed, false);
            self.ended = ended;
            return;
        }
        // A label on a `MACRO` line names the macro instead.
        if parsed.line.label().is_some() && directive != "macro" {
            self.hand_over(&parsed, true);
        }
        if let Some(kind) = Kind::from_name(directive) {
            if parsed.line.label().is_some() {
                self.pending = Some((kind, parsed));
            } else {
                self.open(kind, &parsed, host);
            }
            return;
        }
        match directive {
            "else" | "elseif" | "endif" => {
                let message = format!(
                    "this {} has no IF before it",
                    directive.to_ascii_uppercase()
                );
                self.report(self.whole(&parsed), message);
            }
            "define" => self.define(&parsed, line_comment),
            "undefine" => self.undefine(&parsed),
            "include" => self.include(&parsed, segment),
            "lua" => {
                self.unsupported(&parsed, "Lua is not supported yet");
                self.lua = true;
            }
            "includelua" => self.unsupported(&parsed, "Lua is not supported yet"),
            "macro" => {
                self.unsupported(&parsed, "macros are not supported yet");
                self.body = Some(Body::Macro);
            }
            "dup" | "rept" | "while" => {
                self.unsupported(&parsed, "repeats are not supported yet");
                self.body = Some(Body::Repeat(1));
            }
            _ => self.unsupported(&parsed, "DEFARRAY is not supported yet"),
        }
    }

    /// Joins further segments onto `text` while it is a structure instance
    /// with a `{` still open, as SjASMPlus's `PrepareNonBlankMultiLine`
    /// reads on. Each segment is substituted, and they stay within the
    /// file.
    fn join_braces(&mut self, mut text: Traced) -> Traced {
        if open_braces(&text) == 0 || !self.is_struct_instance(&text) {
            return text;
        }
        while open_braces(&text) > 0 {
            let Some(segment) = self.reader.next() else {
                break;
            };
            let Some(file) = usize::try_from(segment.file.get())
                .ok()
                .and_then(|index| self.reader.files().get(index))
            else {
                break;
            };
            let (raw, problem) = line(file, segment.file, &segment);
            if let Some(message) = problem {
                self.report(
                    Span::new(TextId::File(segment.file), segment.range),
                    message,
                );
                self.ended = true;
                break;
            }
            let line_number = self.line_number(&segment);
            let next = self.substitute(&raw, line_number).text;
            let at = Span::new(
                TextId::File(segment.file),
                TextRange::empty(segment.range.start()),
            );
            text.push_made(
                "\n",
                Origin::Synthesised {
                    inputs: at,
                    call_site: at,
                },
            );
            text.push_range(&next, 0, next.len());
        }
        text
    }

    /// Whether `text` parses as a structure instance.
    fn is_struct_instance(&self, text: &Traced) -> bool {
        let mut known = self.known.clone();
        parse_known(text.text(), self.profile, &mut known).is_ok_and(|split| {
            split
                .tree
                .root()
                .descendants()
                .any(|element| element.kind() == crate::kinds::STRUCT_INSTANCE)
        })
    }

    /// Substitutes `raw` as the line numbered `line_number`.
    fn substitute(&mut self, raw: &Traced, line_number: u32) -> Substituted {
        let mut substituter = Substituter {
            provenance: &mut self.provenance,
            defines: &mut self.defines,
            args: None,
            line: line_number,
            comments: &mut self.comments,
            evaluate: |_: &str| None,
        };
        let substituted = substituter.substitute(raw);
        for problem in &substituted.problems {
            self.report_problem(problem);
        }
        substituted
    }

    /// Registers `text` as an expansion and parses it.
    fn parse(&mut self, text: Traced) -> Option<Parsed> {
        let mut builder = ExpansionBuilder::new();
        for (range, origin) in text.pieces() {
            builder.push(text.slice(range.start, range.end), origin);
        }
        let expansion = builder.finish().ok()?;
        let id = self.provenance.add(expansion).ok()?;
        let split = parse_known(text.text(), self.profile, &mut self.known).ok()?;
        let line = SourceFile::cast(split.tree.root())?.lines().next()?;
        let keyword = match line.statement() {
            Some(Statement::Directive(directive)) => directive.keyword(),
            _ => None,
        };
        let keyword_end = keyword
            .as_ref()
            .map(|keyword| keyword.text_range().end().to_usize());
        let directive =
            keyword.map(|keyword| keyword.text().trim_start_matches('.').to_ascii_lowercase());
        Some(Parsed {
            line,
            text,
            id,
            keyword_end,
            directive,
            problems: split.lexical.into_iter().chain(split.syntax).collect(),
        })
    }

    /// Reports `parsed`'s problems. On a line the runner `handled` itself,
    /// only those before the directive's keyword count: the runner reads
    /// the rest as SjASMPlus does. A second statement means the lexer and
    /// SjASMPlus's reader disagree about a colon, and SjASMPlus refuses it.
    fn report_parse_problems(&mut self, parsed: &Parsed, handled: bool) {
        let limit = parsed.keyword_end.filter(|_| handled).unwrap_or(usize::MAX);
        let text = TextId::Expansion(parsed.id);
        for problem in &parsed.problems {
            if problem.range().start().to_usize() < limit {
                self.diagnostics.push((text, problem.clone()));
            }
        }
        if let Some(second) = parsed.line.statements().nth(1) {
            let start = second.syntax().text_range().start();
            let range = TextRange::new(start, parsed.line.syntax().text_range().end())
                .unwrap_or(TextRange::empty(start));
            let message = "unexpected text: SjASMPlus reads no colon here, so this is part \
                           of the statement before it";
            self.report(Span::new(text, range), message.to_owned());
        }
    }

    /// Queues `parsed` for the host, or only its label.
    fn hand_over(&mut self, parsed: &Parsed, label_only: bool) {
        let line = ActiveLine::plain(
            parsed.line.clone(),
            TextId::Expansion(parsed.id),
            TextSize::ZERO,
            label_only,
        );
        self.queue.push_back(line);
    }

    /// The whole of `parsed`'s text.
    fn whole(&self, parsed: &Parsed) -> Span {
        Span::new(
            TextId::Expansion(parsed.id),
            parsed.line.syntax().text_range(),
        )
    }

    /// Where `parsed`'s text after its keyword is.
    fn after_keyword(&self, parsed: &Parsed) -> Span {
        let end = parsed.line.syntax().text_range().end();
        let start = parsed
            .keyword_end
            .and_then(|end| TextSize::try_from(end).ok())
            .unwrap_or(end);
        Span::new(
            TextId::Expansion(parsed.id),
            TextRange::new(start, end).unwrap_or(TextRange::empty(end)),
        )
    }

    fn unsupported(&mut self, parsed: &Parsed, message: &str) {
        let site = self.whole(parsed);
        self.report_as(DiagnosticKind::Unsupported, site, message.to_owned());
    }

    fn report(&mut self, at: Span, message: String) {
        self.report_as(DiagnosticKind::Invalid, at, message);
    }

    fn report_as(&mut self, kind: DiagnosticKind, at: Span, message: String) {
        self.diagnostics
            .push((at.text(), Diagnostic::new(kind, at.range(), message)));
    }

    fn report_problem(&mut self, problem: &Problem) {
        let at = problem.at.unwrap_or_else(nowhere);
        self.report(at, problem.message.clone());
    }

    /// Sets `__FILE__` and `__INCLUDE_LEVEL__` for the innermost open file,
    /// and `__BASE_FILE__` too at the `root`, as `OpenFile` does.
    fn set_file_defines(&mut self, root: bool) {
        let Some(file) = self.reader.current() else {
            return;
        };
        let path = usize::try_from(file.get())
            .ok()
            .and_then(|index| self.reader.files().get(index))
            .map(|file| file.path.clone())
            .unwrap_or_default();
        let at = Span::new(TextId::File(file), TextRange::empty(TextSize::ZERO));
        let depth = self.reader.depth().to_string();
        self.defines.set("__FILE__", Value::Text(made(&path, at)));
        self.defines
            .set("__INCLUDE_LEVEL__", Value::Text(made(&depth, at)));
        if root {
            self.defines
                .set("__BASE_FILE__", Value::Text(made(&path, at)));
        }
    }

    /// The line `segment` starts on in its file, counting from 1.
    fn line_number(&mut self, segment: &Segment) -> u32 {
        let starts = self.line_starts.entry(segment.file).or_insert_with(|| {
            let text = usize::try_from(segment.file.get())
                .ok()
                .and_then(|index| self.reader.files().get(index))
                .map(|file| file.text.clone())
                .unwrap_or_default();
            line_starts(&text)
        });
        let at = segment.range.start().to_usize();
        let line = starts.partition_point(|&start| start <= at);
        u32::try_from(line).unwrap_or(u32::MAX)
    }
}

/// Where each line of `text` starts, with SjASMPlus's line endings: `\n`,
/// `\r`, and the pairs `\r\n` and `\n\r`.
fn line_starts(text: &str) -> Vec<usize> {
    let bytes = text.as_bytes();
    let mut starts = vec![0];
    let mut i = 0;
    while i < bytes.len() {
        match (bytes[i], bytes.get(i + 1)) {
            (b'\r', Some(b'\n')) | (b'\n', Some(b'\r')) => {
                i += 2;
                starts.push(i);
            }
            (b'\r' | b'\n', _) => {
                i += 1;
                starts.push(i);
            }
            _ => i += 1,
        }
    }
    starts
}

/// A body the runner skips until a later step runs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Body {
    /// A macro's, up to the first `ENDM`, as `ReadFileToCStringsList` reads.
    Macro,
    /// A repeat's, with this many repeats open.
    Repeat(u32),
}

impl Body {
    /// What is still being skipped after the raw line `bytes`.
    fn after(self, bytes: &[u8]) -> Option<Self> {
        use super::words::{is_label_char, skip_blanks, word_at};
        match self {
            Self::Macro => {
                let mut start = skip_blanks(bytes, 0);
                if bytes.get(start) == Some(&b'.') {
                    start += 1;
                }
                (!word_at(bytes, start, "endm")).then_some(self)
            }
            Self::Repeat(depth) => {
                let mut start = 0;
                while bytes.get(start).is_some_and(|&b| is_label_char(b)) {
                    start += 1;
                }
                if bytes.get(start) == Some(&b':') {
                    start += 1;
                }
                start = skip_blanks(bytes, start);
                if bytes.get(start) == Some(&b'.') {
                    start += 1;
                }
                let any = |words: [&str; 3]| words.iter().any(|w| word_at(bytes, start, w));
                if any(["dup", "rept", "while"]) {
                    Some(Self::Repeat(depth + 1))
                } else if any(["edup", "endr", "endw"]) {
                    (depth > 1).then(|| Self::Repeat(depth - 1))
                } else {
                    Some(self)
                }
            }
        }
    }
}

/// How many `{` are open at the end of `text`, outside strings.
fn open_braces(text: &Traced) -> i64 {
    let bytes = text.bytes();
    let mut depth = 0_i64;
    let mut i = 0;
    let mut after_non_alnum = true;
    while i < bytes.len() {
        let c = bytes[i];
        let quoted = after_non_alnum && (c == b'"' || c == b'\'');
        after_non_alnum = !c.is_ascii_alphanumeric();
        i += 1;
        if quoted {
            while i < bytes.len() && bytes[i] != c {
                i += 1 + usize::from(c == b'"' && bytes[i] == b'\\');
            }
            i += 1;
            continue;
        }
        match c {
            b'{' => depth += 1,
            b'}' => depth -= 1,
            _ => {}
        }
    }
    depth
}

/// The defines SjASMPlus 1.24.0 starts each pass with, for pass `pass`,
/// with `errors` and `warnings` counted before it. `__DATE__` and
/// `__TIME__` are left for the caller, which knows the time.
pub(crate) fn predefined(pass: u32, errors: u32, warnings: u32) -> Defines {
    let mut defines = Defines::default();
    let values: [(&str, String); 15] = [
        ("_SJASMPLUS", "1".to_owned()),
        ("_RELEASE", "0".to_owned()),
        ("_VERSION", "__VERSION__".to_owned()),
        ("_ERRORS", "__ERRORS__".to_owned()),
        ("_WARNINGS", "__WARNINGS__".to_owned()),
        ("__SJASMPLUS__", "0x00011800".to_owned()),
        ("__VERSION__", "\"1.24.0\"".to_owned()),
        ("__ERRORS__", errors.to_string()),
        ("__WARNINGS__", warnings.to_string()),
        ("__PASS__", pass.to_string()),
        ("__INCLUDE_LEVEL__", "-1".to_owned()),
        ("__BASE_FILE__", "<none>".to_owned()),
        ("__FILE__", "<none>".to_owned()),
        ("__LINE__", "<dynamic value>".to_owned()),
        ("__COUNTER__", "<dynamic value>".to_owned()),
    ];
    for (name, value) in values {
        defines.set(name, Value::Text(made(&value, nowhere())));
    }
    defines
}

/// Text made up rather than copied, from `at`.
fn made(text: &str, at: Span) -> Traced {
    let mut traced = Traced::default();
    traced.push_made(
        text,
        Origin::Synthesised {
            inputs: at,
            call_site: at,
        },
    );
    traced
}

/// The empty span at the start of the root file, for text no one wrote.
fn nowhere() -> Span {
    Span::new(
        TextId::File(FileId::new(0)),
        TextRange::empty(TextSize::ZERO),
    )
}

#[cfg(test)]
mod tests;
