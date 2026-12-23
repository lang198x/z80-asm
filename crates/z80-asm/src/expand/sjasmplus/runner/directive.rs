//! The directives the runner runs itself: `DEFINE`, `UNDEFINE` and
//! `INCLUDE`, following `dirDEFINE`, `dirUNDEFINE` and `dirINCLUDE` in
//! SjASMPlus 1.24.0's `directives.cpp`. Measured on SjASMPlus 1.24.0:
//!
//! - `DEFINE name value` takes the rest of the line after one blank as the
//!   value, which may be empty. If the line had a comment, trailing spaces
//!   are trimmed.
//! - Defining a name twice is refused, but the new value still replaces the
//!   old; `DEFINE+` replaces it without complaint.
//! - `UNDEFINE name` removes a define, `UNDEFINE *` removes them all, and
//!   text after either is refused.
//! - Text after an `INCLUDE`'s file name is refused.

use lang198x_syntax::{Origin, Span, TextId, TextRange, TextSize};

use super::super::reader::file_name;
use super::super::substitute::Value;
use super::super::traced::Traced;
use super::super::words::{identifier, is_blank, skip_blanks};
use super::{Frame, Parsed, Runner, Source};
use crate::warning::Warning;

impl<L: FnMut(&str) -> Option<String>> Runner<L> {
    /// Runs `DEFINE` or `DEFINE+`. `line_comment` says whether the line had
    /// a comment.
    pub(super) fn define(&mut self, parsed: &Parsed, line_comment: bool) {
        let bytes = parsed.text.bytes();
        let mut at = parsed.keyword_end.unwrap_or(bytes.len());
        let replace = bytes.get(at) == Some(&b'+');
        if replace {
            at += 1;
        }
        let Some((start, end)) = identifier(bytes, at) else {
            let site = self.after_keyword(parsed);
            self.report(site, "DEFINE needs a name".to_owned());
            return;
        };
        let name = parsed.text.slice(start, end).to_owned();
        let mut value_start = end;
        if bytes.get(value_start).is_some_and(|&b| is_blank(b)) {
            value_start += 1;
        }
        let mut value_end = bytes.len();
        if line_comment {
            while value_end > value_start && bytes[value_end - 1] == b' ' {
                value_end -= 1;
            }
        }
        if !replace && self.defines.get(&name).is_some() {
            let site = self.span(parsed, start, end);
            self.report(
                site,
                format!("`{name}` is already defined; its value is replaced"),
            );
        }
        let value = self.copy(parsed, value_start, value_end);
        self.defines.set(&name, Value::Text(value));
    }

    /// Runs `UNDEFINE`.
    pub(super) fn undefine(&mut self, parsed: &Parsed) {
        let bytes = parsed.text.bytes();
        let at = parsed.keyword_end.unwrap_or(bytes.len());
        let end = if let Some((start, end)) = identifier(bytes, at) {
            let name = parsed.text.slice(start, end).to_owned();
            if !self.defines.remove(&name) {
                let site = self.after_keyword(parsed);
                self.warn(Some(site), Warning::UndefineNotFound(name));
            }
            end
        } else {
            let star = skip_blanks(bytes, at);
            if bytes.get(star) != Some(&b'*') {
                let site = self.after_keyword(parsed);
                self.report(site, "UNDEFINE needs a name, or `*` for all".to_owned());
                return;
            }
            self.defines.clear();
            star + 1
        };
        self.refuse_rest(parsed, end, "UNDEFINE");
    }

    /// Runs `INCLUDE`, written at `site`.
    pub(super) fn include(&mut self, parsed: &Parsed, site: Span) {
        let at = parsed.keyword_end.unwrap_or(parsed.text.len());
        match file_name(parsed.text.rest(at)) {
            Ok((name, used)) => {
                if name.written.contains('\\') {
                    self.warn(Some(site), Warning::Backslash(name.written.clone()));
                }
                let depth = self.reader.depth();
                // Its problems, and where the file was asked for, are at the
                // name.
                let start = skip_blanks(parsed.text.bytes(), at);
                let named = self.span(parsed, start, at + used);
                self.reader.include(&name, named);
                self.blocks_for_new_file(depth);
                self.refuse_rest(parsed, at + used, "the file name");
            }
            Err(message) => {
                let site = self.after_keyword(parsed);
                self.report(site, message);
            }
        }
    }

    /// If the reader opened a file below `depth`, gives it a frame and its
    /// defines.
    fn blocks_for_new_file(&mut self, depth: usize) {
        if self.reader.depth() > depth {
            let running = self.running();
            self.frames.push(Frame {
                source: Source::File,
                blocks: Vec::new(),
                dots: Vec::new(),
                running,
                instance: None,
                swaps: self.swaps,
            });
            self.set_file_defines(false);
            self.mark_size(super::SizeMark::Open);
        }
    }

    /// Refuses any text after byte `end` of `parsed`, which follows `what`.
    fn refuse_rest(&mut self, parsed: &Parsed, end: usize, what: &str) {
        let bytes = parsed.text.bytes();
        let start = skip_blanks(bytes, end);
        if start < bytes.len() {
            let site = self.span(parsed, start, bytes.len());
            self.report(site, format!("unexpected text after {what}"));
        }
    }

    /// Bytes `start..end` of `parsed`'s text, as a span.
    pub(super) fn span(&self, parsed: &Parsed, start: usize, end: usize) -> Span {
        let range = TextSize::try_from(start)
            .ok()
            .zip(TextSize::try_from(end).ok())
            .and_then(|(start, end)| TextRange::new(start, end))
            .unwrap_or(TextRange::empty(TextSize::ZERO));
        Span::new(TextId::Expansion(parsed.id), range)
    }

    /// Bytes `start..end` of `parsed`'s text, copied from its expansion so
    /// that they trace back through it.
    pub(super) fn copy(&self, parsed: &Parsed, start: usize, end: usize) -> Traced {
        let mut value = Traced::default();
        value.push_copied(
            parsed.text.slice(start, end),
            self.span(parsed, start, end),
            |from| Origin::Source { from },
        );
        value
    }
}
