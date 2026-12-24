//! Macros and `DEFARRAY`, following `dirMACRO`, `CMacroTable::Add`,
//! `CMacroTable::Emit`, `ReadFileToCStringsList` and `dirDEFARRAY` in
//! SjASMPlus 1.24.0. Measured on SjASMPlus 1.24.0:
//!
//! - A macro is named by the label on its `MACRO` line, or by the word after
//!   `MACRO`, and its parameters follow, separated by commas. A bad name,
//!   or a name already taken, is refused before the body is read, so the
//!   body then runs as ordinary lines.
//! - The body is every line up to the first that starts with `ENDM`, after
//!   blanks and an optional `.`: `x: ENDM` is not the end. Text after `ENDM`
//!   is refused, and so is a file that ends first.
//! - A `MACRO` inside a running macro is refused.
//! - A call gives one argument for each parameter, all by position or all
//!   as `name=value`, in any order. Too few or too many are refused, and
//!   two commas together end the arguments.
//! - Arguments are text, substituted where the parameter's name appears in
//!   the body. A call from inside a macro keeps the outer call's arguments
//!   too; a call from outside any macro starts afresh.
//! - `__LINE__` in a body is the line the body was written on.
//! - SjASMPlus 1.24.0 crashes past about 540 nested calls, so deeper nesting
//!   is reported as unsupported.

use std::collections::HashSet;
use std::rc::Rc;

use lang198x_syntax::{DiagnosticKind, Span};

use super::super::args::{any_comma, argument, comma};
use super::super::line::line;
use super::super::substitute::Value;
use super::super::traced::Traced;
use super::super::words::{identifier, is_blank, skip_blanks, word_at};
use super::{Frame, Host, Parsed, Pending, Runner, Source};
use crate::Profile;
use crate::ast::{Expr, SourceFile, Statement, View};
use crate::expand::Running;
use crate::parser::{Known, parse_known};
use crate::warning::Warning;

/// How deeply macro calls may nest.
const MAX_DEPTH: usize = 512;

/// A line of a macro's body, as SjASMPlus stores it: read, not substituted.
#[derive(Debug, Clone)]
pub(super) struct BodyLine {
    pub(super) raw: Traced,
    pub(super) line: u32,
    pub(super) size_tag: bool,
}

/// A macro: its parameters and body.
#[derive(Debug)]
pub(super) struct Macro {
    params: Vec<String>,
    pub(super) body: Vec<BodyLine>,
    /// The `MACRO` line.
    defined: Span,
}

/// A macro call, running.
pub(super) struct Call {
    name: String,
    pub(super) macro_: Rc<Macro>,
    /// The next body line to run.
    pub(super) next: usize,
    /// The call's line.
    pub(super) site: Span,
    /// The arguments in force: this call's, then those of the calls around
    /// it.
    pub(super) args: Rc<[(String, Traced)]>,
}

impl Call {
    /// The macro's name, as it was called.
    pub(super) fn name(&self) -> &str {
        &self.name
    }
}

impl<L: FnMut(&str) -> Option<String>> Runner<L> {
    /// Defines the macro `parsed` starts, reading its body from the file.
    pub(super) fn define_macro(&mut self, parsed: &Parsed, host: &mut dyn Host) {
        if self
            .frames
            .iter()
            .any(|frame| matches!(frame.source, Source::Macro(_) | Source::Repeat(_)))
        {
            let site = self.whole(parsed);
            self.report(
                site,
                "a MACRO cannot be defined inside a macro or repeat".to_owned(),
            );
            return;
        }
        let bytes = parsed.text.bytes();
        let after = parsed.keyword_end.unwrap_or(bytes.len());
        let label = parsed.line.label();
        if let Some(label) = label.as_ref().filter(|label| label.is_quiet()) {
            let site = self.whole(parsed);
            let name = label.name().map(|name| name.text().to_owned());
            let name = name.unwrap_or_default();
            self.report(site, format!("[MACRO] Illegal macroname: !{name}"));
            return;
        }
        if let Some(label) = label.as_ref()
            && !matches!(
                label.offset(),
                None | Some(crate::ast::LabelOffset::Bytes(0))
            )
        {
            let site = self.whole(parsed);
            self.report(site, "Macro name can't use SMC-offset".to_owned());
            return;
        }
        let named = match label.and_then(|label| label.name()) {
            Some(label) => {
                identifier(label.text().as_bytes(), 0).map(|_| (label.text().to_owned(), after))
            }
            None => identifier(bytes, after)
                .filter(|&(_, end)| end >= bytes.len() || is_blank(bytes[end]))
                .map(|(start, end)| (parsed.text.slice(start, end).to_owned(), end)),
        };
        let Some((name, params_start)) = named else {
            let site = self.whole(parsed);
            self.report(site, "this MACRO has no good name".to_owned());
            return;
        };
        let params = self.parameters(parsed, params_start);
        if self.macros.contains_key(&name) {
            let site = self.whole(parsed);
            self.report(site, format!("the macro `{name}` is already defined"));
            return;
        }
        let body = self.read_body(parsed, host);
        self.known.macros.insert(name.clone());
        let defined = self.whole(parsed);
        self.macros.insert(
            name,
            Rc::new(Macro {
                params,
                body,
                defined,
            }),
        );
    }

    /// Reads a macro's parameter names from byte `at` of `parsed`.
    fn parameters(&mut self, parsed: &Parsed, mut at: usize) -> Vec<String> {
        let bytes = parsed.text.bytes();
        let mut params: Vec<String> = Vec::new();
        loop {
            let Some((start, end)) = identifier(bytes, at) else {
                let rest = skip_blanks(bytes, at);
                if !params.is_empty() || rest < bytes.len() {
                    let site = self.span(parsed, rest, bytes.len());
                    self.report(site, "this is not a parameter name".to_owned());
                }
                return params;
            };
            let name = parsed.text.slice(start, end).to_owned();
            if params.contains(&name) {
                let site = self.span(parsed, start, end);
                self.report(site, format!("the parameter `{name}` is named twice"));
            }
            params.push(name);
            at = end;
            match any_comma(bytes, at) {
                Some(next) => at = next,
                None => break,
            }
        }
        let rest = skip_blanks(bytes, at);
        if rest < bytes.len() {
            let site = self.span(parsed, rest, bytes.len());
            self.report(site, "unexpected text after the parameters".to_owned());
        }
        params
    }

    /// Reads the body of the macro `parsed` starts, up to its `ENDM`.
    fn read_body(&mut self, parsed: &Parsed, host: &mut dyn Host) -> Vec<BodyLine> {
        let mut body = Vec::new();
        loop {
            let Some(segment) = self.reader.next() else {
                let site = self.whole(parsed);
                self.report(site, "this MACRO has no ENDM".to_owned());
                return body;
            };
            let Some(file) = usize::try_from(segment.file.get())
                .ok()
                .and_then(|index| self.reader.files().get(index))
            else {
                return body;
            };
            let (raw, problem) = line(file, segment.file, &segment);
            let line_number = self.line_number(segment.file, segment.range.start().to_usize());
            if let Some(message) = problem {
                let site = Span::new(lang198x_syntax::TextId::File(segment.file), segment.range);
                self.report(site, message);
                self.ended = true;
                return body;
            }
            let bytes = raw.bytes();
            let mut start = skip_blanks(bytes, 0);
            if bytes.get(start) == Some(&b'.') {
                start += 1;
            }
            if word_at(bytes, start, "endm") {
                let mut rest = Traced::default();
                rest.push_range(&raw, start + 4, raw.len());
                let rest = self.substitute(&rest, line_number, host).text;
                if (0..rest.len()).any(|i| !is_blank(rest.byte(i))) {
                    let site = rest.anchor(0, rest.len()).unwrap_or_else(super::nowhere);
                    self.report(site, "unexpected text after ENDM".to_owned());
                }
                return body;
            }
            body.push(BodyLine {
                raw,
                line: line_number,
                size_tag: segment.size_tag,
            });
        }
    }

    /// Calls the macro `name` from `parsed`, whose arguments start at byte
    /// `at`. It starts running once the host has the line's label.
    pub(super) fn call(&mut self, parsed: &Parsed, name: String, macro_: &Rc<Macro>, at: usize) {
        let text = self.copy(parsed, 0, parsed.text.len());
        let args = match arguments(&text, at, &macro_.params) {
            Ok((args, empty)) => {
                let site = self.whole(parsed);
                for rest in empty {
                    self.warn(Some(site), Warning::EmptyArgument(rest));
                }
                args
            }
            Err(message) => {
                let site = self.whole(parsed);
                self.report(site, message.replace("{macro}", &name));
                return;
            }
        };
        let depth = self
            .frames
            .iter()
            .filter(|frame| matches!(frame.source, Source::Macro(_)))
            .count();
        if depth >= MAX_DEPTH {
            let site = self.whole(parsed);
            let message = format!(
                "macro calls nest more than {MAX_DEPTH} deep, and SjASMPlus 1.24.0 crashes \
                 not far past that"
            );
            self.report_as(DiagnosticKind::Unsupported, site, message);
            // Going on would run the rest of every macro on the way out. One
            // that calls itself twice would then double the calls per level.
            self.too_deep = true;
            return;
        }
        // An argument shadows an outer one of the same name, since the
        // first match wins, so the outer one is left out. A macro calling
        // itself then keeps one scope's worth of arguments, not one for
        // every level.
        let mut scope = args;
        if let Some(outer) = self.arguments() {
            let own: HashSet<String> = scope.iter().map(|(name, _)| name.clone()).collect();
            scope.extend(
                outer
                    .iter()
                    .filter(|(name, _)| !own.contains(name))
                    .cloned(),
            );
        }
        let call = Call {
            name,
            macro_: Rc::clone(macro_),
            next: 0,
            site: self.whole(parsed),
            args: scope.into(),
        };
        if parsed.line.label().is_some() {
            self.hand_over(parsed, true);
        }
        self.pending = Some(Pending::Call(call));
    }

    /// Starts running `call`'s body.
    pub(super) fn enter(&mut self, call: Call, host: &mut dyn Host) {
        host.enter_macro(&call.name);
        let running = Rc::new(Running {
            name: call.name.clone(),
            site: call.site,
            defined: Some(call.macro_.defined),
            outer: self.running(),
        });
        // SjASMPlus names each call's local labels by a number counted
        // from 0 each pass, with the call around it after a dot.
        let mut instance = self.macro_calls.to_string();
        self.macro_calls += 1;
        if let Some(outer) = self
            .frames
            .iter()
            .rev()
            .find_map(|frame| frame.instance.as_ref())
        {
            instance.push('.');
            instance.push_str(outer);
        }
        self.frames.push(Frame {
            source: Source::Macro(call),
            blocks: Vec::new(),
            dots: Vec::new(),
            running: Some(running),
            instance: Some(instance),
            swaps: self.swaps,
        });
        self.mark_size(super::SizeMark::Open);
    }

    /// Runs `DEFARRAY` or `DEFARRAY+`.
    pub(super) fn defarray(&mut self, parsed: &Parsed) {
        let text = self.copy(parsed, 0, parsed.text.len());
        let bytes = text.bytes();
        let mut at = parsed.keyword_end.unwrap_or(bytes.len());
        let append = bytes.get(at) == Some(&b'+');
        if append {
            at += 1;
        }
        let named = bytes
            .get(at)
            .is_some_and(|&b| is_blank(b))
            .then(|| identifier(bytes, at))
            .flatten();
        let Some((start, end)) = named else {
            let site = self.after_keyword(parsed);
            self.report(site, "DEFARRAY needs a name".to_owned());
            return;
        };
        let name = text.slice(start, end).to_owned();
        let first = skip_blanks(bytes, end);
        if first >= bytes.len() {
            let site = self.after_keyword(parsed);
            self.report(site, "DEFARRAY needs at least one item".to_owned());
            return;
        }
        if first == end {
            let site = self.span(parsed, end, bytes.len());
            self.report(
                site,
                "DEFARRAY needs a blank before its first item".to_owned(),
            );
            return;
        }
        let mut items = Vec::new();
        let mut p = first;
        loop {
            let Some((item, stop)) = argument(&text, p) else {
                let site = self.span(parsed, p, bytes.len());
                self.report(site, "this DEFARRAY item has no end".to_owned());
                return;
            };
            if item.is_empty() {
                let site = self.whole(parsed);
                self.warn(Some(site), Warning::EmptyArgument(empty_rest(&text, p)));
            }
            items.push(item);
            match any_comma(bytes, stop) {
                Some(next) => p = next,
                None => break,
            }
        }
        if append {
            let Some(Value::Array(existing)) = self.defines.get(&name) else {
                let site = self.span(parsed, start, end);
                self.report(site, format!("`{name}` is not an array"));
                return;
            };
            let mut all = existing.clone();
            all.extend(items);
            self.defines.set(&name, Value::Array(all));
            return;
        }
        if self.defines.get(&name).is_some() {
            let site = self.span(parsed, start, end);
            self.report(
                site,
                format!("`{name}` is already defined; its value is replaced"),
            );
        }
        self.defines.set(&name, Value::Array(items));
    }
}

/// A call's arguments, each with its parameter's name, and the text from
/// each empty one on.
type Arguments = (Vec<(String, Traced)>, Vec<String>);

/// Reads a call's arguments from byte `at` of `text`, one for each of
/// `params`, as `CMacroTable::Emit` does. Returns them, each with its
/// parameter's name, and the text from each empty one on, which SjASMPlus
/// warns of; or a message, in which `{macro}` stands for the macro's name.
fn arguments(text: &Traced, mut at: usize, params: &[String]) -> Result<Arguments, String> {
    let bytes = text.bytes();
    let all_named = is_named(bytes, at);
    let mut seen = HashSet::new();
    let mut args = Vec::new();
    let mut empty = Vec::new();
    for (index, param) in params.iter().enumerate() {
        let name = if all_named {
            let Some((start, end)) = identifier(bytes, at) else {
                return Err(MIXED.to_owned());
            };
            let equals = skip_blanks(bytes, end);
            if bytes.get(equals) != Some(&b'=') || bytes.get(equals + 1) == Some(&b'=') {
                return Err(MIXED.to_owned());
            }
            let name = text.slice(start, end).to_owned();
            if !params.contains(&name) {
                return Err(format!("`{name}` is not a parameter of `{{macro}}`"));
            }
            if !seen.insert(name.clone()) {
                return Err(format!("the argument `{name}` is given twice"));
            }
            at = equals + 1;
            name
        } else {
            if is_named(bytes, at) {
                return Err(MIXED.to_owned());
            }
            param.clone()
        };
        let last = index + 1 == params.len();
        let Some((value, stop)) = argument(text, at) else {
            return Err(TOO_FEW.to_owned());
        };
        if value.is_empty() {
            empty.push(empty_rest(text, at));
        }
        at = stop;
        if !last {
            at = comma(bytes, at).ok_or_else(|| TOO_FEW.to_owned())?;
        }
        args.push((name, value));
    }
    if skip_blanks(bytes, at) < bytes.len() {
        return Err("too many arguments for `{macro}`".to_owned());
    }
    Ok((args, empty))
}

/// The text from byte `at` of `text` on, as SjASMPlus quotes it after an
/// empty argument: from the first character after any blanks, without
/// blanks at the end.
fn empty_rest(text: &Traced, at: usize) -> String {
    text.rest(skip_blanks(text.bytes(), at))
        .trim_end()
        .to_owned()
}

const MIXED: &str = "the arguments of `{macro}` must all be named, or none";
const TOO_FEW: &str = "not enough arguments for `{macro}`";

/// Whether a named argument, `name=`, starts at `at`, as `IsNamedMacroArg`
/// decides. `name==` is a comparison instead.
fn is_named(bytes: &[u8], at: usize) -> bool {
    identifier(bytes, at).is_some_and(|(_, end)| {
        let equals = skip_blanks(bytes, end);
        bytes.get(equals) == Some(&b'=') && bytes.get(equals + 1) != Some(&b'=')
    })
}

/// Evaluates a `DEFARRAY` index at the start of `text`, which follows the
/// `[`, and returns its value and length. The expression runs to the `]`
/// that closes the index; `None` if it does not parse as one expression, or
/// the host has no value for it yet.
pub(super) fn array_index(
    text: &str,
    profile: Profile,
    host: &mut dyn Host,
) -> Option<(i64, usize)> {
    let end = index_end(text.as_bytes())?;
    // Brackets are no expression to SjASMPlus: `arr[[1]]` is refused.
    let expr = whole_expression(&text[..end], profile)?;
    let value = host.evaluate_index(&expr)?;
    Some((value, end))
}

/// The expression `text` is, or `None` if it is not exactly one.
pub(super) fn whole_expression(text: &str, profile: Profile) -> Option<Expr> {
    let source = format!(" if {text}");
    let split = parse_known(&source, profile, &mut Known::default()).ok()?;
    if !split.lexical.is_empty() || !split.syntax.is_empty() {
        return None;
    }
    let line = SourceFile::cast(split.tree.root())?.lines().next()?;
    let Some(Statement::Directive(directive)) = line.statement() else {
        return None;
    };
    let mut operands = directive.operands();
    let operand = operands.next()?;
    if operands.next().is_some() {
        return None;
    }
    operand.expr()
}

/// Where the `]` that closes an index is in `bytes`: the first outside a
/// string, since an expression holds no other.
fn index_end(bytes: &[u8]) -> Option<usize> {
    let mut i = 0;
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
        } else if c == b']' {
            return Some(i);
        }
        i += 1;
    }
    None
}
