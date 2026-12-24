//! Structures, following `dirSTRUCT`, `ParseStructLine`,
//! `ParseStructMember` and `CStructureTable` in SjASMPlus 1.24.0. Measured
//! on SjASMPlus 1.24.0:
//!
//! - `STRUCT name` reads every line up to the first that starts with `ENDS`,
//!   after blanks and an optional `.`, as a member. Nothing else runs in
//!   between: an `IF` there is an unexpected member.
//! - A member line is a label, unless it starts with a blank, then a
//!   member: `BYTE`, `DB` or `DEFB`; `WORD`, `DW` or `DEFW`; `D24`;
//!   `DWORD`, `DD` or `DEFD`; `BLOCK`, `DS`, `DEFS` or `#`; `ALIGN` or `##`;
//!   `TEXT`; or a structure defined above, which it embeds. Each default is
//!   evaluated as the line is read, in each pass.
//! - `ENDS` defines the structure's name as its size and each member label
//!   as its offset, under the structure's name. Text after `ENDS` is
//!   refused.
//! - `STRUCT name, offset` starts the members at `offset`; a label with no
//!   value yet there is refused.
//! - A name already taken is refused, and its body is read but not kept.
//! - Structures last one pass: an instance above its `STRUCT` is never one.

use std::rc::Rc;

use lang198x_syntax::{ExpansionId, Origin, Span, TextId, TextSize};

use super::super::names;
use super::super::structure::{self, Filled, Member, Structure, Use, Width};
use super::super::traced::Traced;
use super::super::words::{
    identifier, is_blank, is_label_char, is_label_start, skip_blanks, word_at,
};
use super::{Host, Moved, Parsed, RawLine, Runner};
use crate::ast::{Line, Statement, View};
use crate::expand::ActiveLine;
use crate::warning::Warning;

/// A structure whose members are being read.
pub(super) struct Building {
    /// The structure, or `None` if its name was taken: SjASMPlus still
    /// reads the body, but keeps nothing.
    structure: Option<Structure>,
    /// The `STRUCT` line, handed over in place of an `ENDS` a file lacks.
    line: Line,
    id: ExpansionId,
}

/// What a member line asks for.
#[derive(Clone, Copy)]
enum Kind {
    Value(Width),
    Block,
    Align,
    Text,
}

/// The member words, as `GetStructMemberId` knows them.
const MEMBERS: &[(&str, Kind)] = &[
    ("byte", Kind::Value(Width::Byte)),
    ("word", Kind::Value(Width::Word)),
    ("block", Kind::Block),
    ("db", Kind::Value(Width::Byte)),
    ("dw", Kind::Value(Width::Word)),
    ("dword", Kind::Value(Width::Dword)),
    ("ds", Kind::Block),
    ("dd", Kind::Value(Width::Dword)),
    ("align", Kind::Align),
    ("defs", Kind::Block),
    ("defb", Kind::Value(Width::Byte)),
    ("defw", Kind::Value(Width::Word)),
    ("defd", Kind::Value(Width::Dword)),
    ("d24", Kind::Value(Width::D24)),
    ("text", Kind::Text),
];

/// What the values after a member's word came to.
struct Values {
    /// Each one's value, or `None` where nothing could be read.
    values: Vec<Option<i64>>,
    /// How the first moves with a relocated block, if it does.
    moves: Option<Moved>,
    /// Whether they parsed with nothing left over.
    clean: bool,
}

impl<L: FnMut(&str) -> Option<String>> Runner<L> {
    /// `dirSTRUCT`: reads the name and any offset, then the members follow.
    pub(super) fn start_structure(&mut self, parsed: &Parsed, host: &mut dyn Host) {
        let bytes = parsed.text.bytes();
        let start = skip_blanks(bytes, parsed.keyword_end.unwrap_or(bytes.len()));
        if !is_label_start(bytes, start, true) {
            let site = self.whole(parsed);
            self.report(
                site,
                format!("Invalid labelname: {}", parsed.text.rest(start).trim_end()),
            );
            return;
        }
        let mut end = start;
        while bytes.get(end).is_some_and(|&b| is_label_char(b)) {
            end += 1;
        }
        let name = names::definition(parsed.text.slice(start, end), &self.naming()).name;
        let operands: Vec<_> = match parsed.line.statement() {
            Some(Statement::Directive(directive)) => directive.operands().collect(),
            _ => Vec::new(),
        };
        let after = skip_blanks(bytes, end);
        let mut offset = 0;
        let mut expected = 1;
        if bytes.get(after) == Some(&b',') && bytes.get(after + 1) != Some(&b',') {
            expected = 2;
            let value = operands.get(1).and_then(|operand| operand.expr());
            self.tell_names(host);
            match value.map(|expr| host.evaluate_repeat(&expr)) {
                Some(Ok(value)) => {
                    offset = value.value();
                    if value.forward() {
                        let site = self.whole(parsed);
                        self.report(site, "[STRUCT] Forward reference".to_owned());
                    }
                }
                _ => {
                    let site = self.whole(parsed);
                    self.report(site, "[STRUCT] Offset syntax error".to_owned());
                    return;
                }
            }
        }
        let rest = skip_blanks(bytes, after);
        let unexpected = if expected == 1 {
            rest < bytes.len() && !at_comment(bytes, rest)
        } else {
            operands.len() > expected
        };
        if unexpected {
            let site = self.whole(parsed);
            self.report(site, "[STRUCT] syntax error, unexpected".to_owned());
        }
        let structure = if self.structures.contains_key(&name) {
            let site = self.whole(parsed);
            self.report(site, format!("[STRUCT] Structure already exist: {name}"));
            None
        } else {
            Some(Structure::new(name, offset))
        };
        self.building = Some(Building {
            structure,
            line: parsed.line.clone(),
            id: parsed.id,
        });
    }

    /// Reads a line of a structure's body: its `ENDS`, or a member.
    pub(super) fn structure_line(&mut self, raw: &RawLine, host: &mut dyn Host) {
        let bytes = raw.raw.bytes();
        let mut at = skip_blanks(bytes, 0);
        if bytes.get(at) == Some(&b'.') {
            at += 1;
        }
        if word_at(bytes, at, "ends") {
            self.end_structure(raw, host);
            return;
        }
        let substituted = self.substitute(&raw.raw, raw.line, host);
        self.line_comment = substituted.line_comment;
        let text = substituted.text;
        if text.is_empty() || self.building.as_ref().is_none_or(|b| b.structure.is_none()) {
            return;
        }
        let text = self.close_braces(text, host);
        self.member(&text, raw.site, host);
    }

    /// `ParseStructLine`: a member line's label, then its member.
    fn member(&mut self, text: &Traced, site: Span, host: &mut dyn Host) {
        let bytes = text.bytes();
        let mut at = 0;
        let mut label = None;
        if !bytes.first().is_some_and(|&b| is_blank(b)) {
            if bytes.first() == Some(&b'.') {
                at += 1;
            }
            let start = at;
            while bytes.get(at).is_some_and(|&b| is_label_char(b)) {
                at += 1;
            }
            let name = text.slice(start, at).to_owned();
            if bytes.get(at) == Some(&b':') {
                at += 1;
            }
            if name.starts_with(|c: char| c.is_ascii_digit()) {
                self.report(
                    site,
                    "[STRUCT] Number labels not allowed within structs".to_owned(),
                );
                return;
            }
            if !name.is_empty() {
                if let Some(structure) = self.building_structure() {
                    let size = structure.size();
                    structure.labels.push((name.clone(), size));
                }
                label = Some(name);
            }
        }
        at = skip_blanks(bytes, at);
        if at >= bytes.len() || at_comment(bytes, at) {
            return;
        }
        let kind = if bytes.get(at) == Some(&b'#') {
            if bytes.get(at + 1) == Some(&b'#') {
                at += 2;
                Some(Kind::Align)
            } else {
                at += 1;
                Some(Kind::Block)
            }
        } else {
            MEMBERS
                .iter()
                .find(|(word, _)| word_at(bytes, at, word))
                .map(|&(word, kind)| {
                    at += word.len();
                    kind
                })
        };
        match kind {
            Some(Kind::Value(width)) => self.value_member(text, at, width, site, host),
            Some(Kind::Block) => self.block_member(text, at, site, host),
            Some(Kind::Align) => self.align_member(text, at, site, host),
            Some(Kind::Text) => self.text_member(text, at, site, host),
            None => self.embedded(text, at, label.as_deref(), site, host),
        }
    }

    /// `BYTE`, `WORD`, `D24` or `DWORD`, with a default or 0.
    fn value_member(
        &mut self,
        text: &Traced,
        at: usize,
        width: Width,
        site: Span,
        host: &mut dyn Host,
    ) {
        let read = self.values(text, at, site, host);
        if read.values.len() > 1 {
            // The first value ends at the comma.
            let comma = text.rest(at).find(',').map_or(at, |found| at + found);
            self.unexpected(text, comma, site);
        } else if !read.clean {
            self.unexpected(text, at, site);
        }
        let default = read.values.first().copied().flatten().unwrap_or(0);
        // `check8`, `check16` or `check24` on the default, as it is read.
        let bits = match width {
            Width::Byte => Some(8),
            Width::Word => Some(16),
            Width::D24 => Some(24),
            Width::Dword => None,
        };
        if let Some(bits) = bits {
            self.warn_truncated(site, default, bits);
        }
        // Only a word, or the high byte of one, can be corrected.
        let moves = match (width, read.moves) {
            (Width::Word, Some(Moved::Otherwise)) => {
                self.warn(Some(site), Warning::RelocationDiverts);
                None
            }
            (Width::Word, moves) | (Width::Byte, moves @ (None | Some(Moved::Page))) => moves,
            (_, None) => None,
            (_, Some(moves)) => {
                self.warn(Some(site), Warning::RelocationUnstable);
                (width == Width::Byte && moves == Moved::Address).then_some(moves)
            }
        };
        self.add(Member::Value {
            width,
            default,
            moves,
        });
    }

    /// `BLOCK`, `DS`, `DEFS` or `#`: a length, then any fill byte.
    fn block_member(&mut self, text: &Traced, at: usize, site: Span, host: &mut dyn Host) {
        let read = self.values(text, at, site, host);
        let len = match read.values.first() {
            Some(Some(len)) => *len,
            _ => {
                self.report(site, "[STRUCT] Expression expected".to_owned());
                1
            }
        };
        let fill = match read.values.get(1) {
            Some(Some(fill)) => {
                self.warn_truncated(site, *fill, 8);
                Some((fill & 0xFF) as u8)
            }
            Some(None) => {
                self.report(site, "[STRUCT] Expression expected".to_owned());
                Some(0)
            }
            None => None,
        };
        if read.values.len() > 2 || !read.clean {
            self.unexpected(text, at, site);
        }
        self.add(Member::Block { len, fill });
    }

    /// `ALIGN` or `##`: a power of two, 4 if none is given, and any fill
    /// byte, through `ParseAlignArguments`. The bytes to the next multiple
    /// are a block.
    fn align_member(&mut self, text: &Traced, at: usize, site: Span, host: &mut dyn Host) {
        let read = self.values(text, at, site, host);
        let alignment = match read.values.first() {
            None | Some(None) => 4,
            Some(Some(value)) if (1..=1 << 15).contains(value) && value & (value - 1) == 0 => {
                *value
            }
            Some(Some(_)) => {
                self.report(site, "[ALIGN] Illegal align".to_owned());
                0
            }
        };
        let fill = match read.values.get(1) {
            Some(Some(fill)) if (0..=255).contains(fill) => u8::try_from(*fill).ok(),
            Some(_) if alignment > 0 => {
                self.report(site, "[ALIGN] Illegal align fill-byte".to_owned());
                None
            }
            _ => None,
        };
        let Some(structure) = self.building_structure() else {
            return;
        };
        structure.max_alignment = structure.max_alignment.max(alignment);
        if alignment > 0 {
            let len = structure.size().wrapping_neg() & (alignment - 1);
            if len > 0 {
                structure.members.push(Member::Block { len, fill });
            }
        }
    }

    /// `TEXT`: a length from 1 to 8192, then any default bytes in braces, the
    /// last of which fills what they leave.
    fn text_member(&mut self, text: &Traced, at: usize, site: Span, host: &mut dyn Host) {
        let comma = text.rest(at).find(',').map(|found| at + found);
        let mut length = text.clone();
        if let Some(comma) = comma {
            length.truncate(comma);
        }
        let read = self.values(&length, at, site, host);
        let len = match read.values.as_slice() {
            [Some(len)] if read.clean && (1..=8192).contains(len) => *len,
            _ => {
                self.report(
                    site,
                    "[STRUCT] Expression for length of text expected (1..8192)".to_owned(),
                );
                return;
            }
        };
        let len = usize::try_from(len).unwrap_or(0);
        let mut bytes = match comma {
            Some(comma) => self.default_text(text, comma + 1, len, site, host),
            None => Vec::new(),
        };
        bytes.resize(len, bytes.last().copied().unwrap_or(0));
        self.add(Member::Text(bytes));
    }

    /// The bytes in the braces at `at` in `text`, no more than `len`.
    fn default_text(
        &mut self,
        text: &Traced,
        at: usize,
        len: usize,
        site: Span,
        host: &mut dyn Host,
    ) -> Vec<u8> {
        // The braces are read as an instance's are. No structure can have
        // this one's name, which is a keyword.
        let mut line = Traced::default();
        line.push_made(" ENDS ", made_at(site));
        line.push_range(text, at, text.len());
        let known = self.known.structs.insert("ENDS".to_owned());
        let elements = self
            .parse(line)
            .and_then(|parsed| structure::instance(parsed.line.syntax()))
            .map(|(_, elements)| elements)
            .unwrap_or_default();
        if known {
            self.known.structs.remove("ENDS");
        }
        let (mut at, mut problems, mut failed) = (0, Vec::new(), Vec::new());
        self.tell_names(host);
        let given = structure::text_given(
            &elements,
            &mut at,
            len,
            |expr| match host.evaluate_member(expr) {
                Ok(value) => value.value(),
                Err(message) => {
                    failed.push(message);
                    0
                }
            },
            i64::from,
            &mut problems,
        );
        let missing = "TEXT field value must be enclosed in curly braces, missing '{'";
        if given.is_none() {
            problems.push(missing.to_owned());
        } else if at < elements.len() && problems.is_empty() {
            problems.push("[STRUCT] Syntax error - too many arguments?".to_owned());
        }
        for message in failed.into_iter().chain(problems) {
            self.report(site, message);
        }
        self.text_bytes(given.unwrap_or_default(), site)
    }

    /// `values` as bytes, warning of any too big for one.
    fn text_bytes(&mut self, values: Vec<i64>, site: Span) -> Vec<u8> {
        values
            .into_iter()
            .map(|value| {
                self.warn_truncated(site, value, 8);
                (value & 0xFF) as u8
            })
            .collect()
    }

    /// A structure defined above, embedded with its members' labels under
    /// `label`, and any initialiser read for their defaults.
    fn embedded(
        &mut self,
        text: &Traced,
        at: usize,
        label: Option<&str>,
        site: Span,
        host: &mut dyn Host,
    ) {
        let bytes = text.bytes();
        let global = bytes.get(at) == Some(&b'@');
        let from = if global { at + 1 } else { at };
        let found = identifier(bytes, from).and_then(|(start, end)| {
            let written = text.slice(start, end);
            self.find_structure(written, global).map(|s| (s, start))
        });
        let Some((embedded, start)) = found else {
            self.unexpected(text, at, site);
            return;
        };
        let elements = self.initialiser(text, start, site);
        let mut problems = Vec::new();
        self.tell_names(host);
        let filled = structure::fill(
            &embedded.members,
            &elements,
            true,
            |expr, _| match host.evaluate_member(expr) {
                Ok(value) => (value.value(), value.moves),
                Err(message) => {
                    problems.push(message);
                    (0, None)
                }
            },
            |default, _, moves| (default, moves),
        );
        for message in problems.into_iter().chain(filled.problems) {
            self.report(site, message);
        }
        let members: Vec<_> = filled
            .members
            .into_iter()
            .map(|member| match member {
                Filled::Block { len, fill } => Member::Block { len, fill },
                Filled::Value { width, value } => Member::Value {
                    width,
                    default: value.0,
                    moves: value.1,
                },
                Filled::Text(values) => {
                    let values = values.into_iter().map(|value| value.0).collect();
                    Member::Text(self.text_bytes(values, site))
                }
                Filled::Open => Member::Open,
                Filled::Close => Member::Close,
            })
            .collect();
        let Some(structure) = self.building_structure() else {
            return;
        };
        if let Some(label) = label {
            let size = structure.size();
            for (name, offset) in &embedded.labels {
                structure
                    .labels
                    .push((format!("{label}.{name}"), size + offset));
            }
        }
        structure.members.push(Member::Open);
        structure.members.extend(members);
        structure.members.push(Member::Close);
    }

    /// `ENDS`: the structure is defined, and the line is handed over to
    /// define its labels. Text after it is refused.
    fn end_structure(&mut self, raw: &RawLine, host: &mut dyn Host) {
        let Some(building) = self.building.take() else {
            return;
        };
        let text = self.substitute(&raw.raw, raw.line, host).text;
        let Some(parsed) = self.parse(text) else {
            return;
        };
        let bytes = parsed.text.bytes();
        let mut at = skip_blanks(bytes, 0);
        if bytes.get(at) == Some(&b'.') {
            at += 1;
        }
        let rest = skip_blanks(bytes, at + "ends".len());
        if rest < bytes.len() && !at_comment(bytes, rest) {
            let site = self.whole(&parsed);
            self.report(
                site,
                format!("Unexpected: {}", parsed.text.rest(rest).trim_end()),
            );
        }
        self.define_structure(building.structure, parsed.line, parsed.id);
    }

    /// The file or body ended inside a structure: it is defined as far as
    /// it was read, as SjASMPlus does after refusing it.
    pub(super) fn unfinished_structure(&mut self) {
        let Some(building) = self.building.take() else {
            return;
        };
        let at = Span::new(
            TextId::Expansion(building.id),
            building.line.syntax().text_range(),
        );
        self.report(at, "[STRUCT] Unexpected end of structure".to_owned());
        self.define_structure(building.structure, building.line, building.id);
    }

    /// Keeps `structure`, if there is one, and hands over `line` to define
    /// its labels.
    fn define_structure(&mut self, structure: Option<Structure>, line: Line, id: ExpansionId) {
        let Some(structure) = structure else {
            return;
        };
        let structure = Rc::new(structure);
        // The parser knows the name as the `STRUCT` line wrote it; an
        // instance may also write it in full, or with `@`.
        self.known.structs.insert(structure.name.clone());
        self.known.structs.insert(format!("@{}", structure.name));
        self.structures
            .insert(structure.name.clone(), Rc::clone(&structure));
        let line = ActiveLine::plain(line, TextId::Expansion(id), TextSize::ZERO, false)
            .with_running(self.running())
            .with_naming(Rc::new(self.naming()))
            .with_syntax(self.syntax)
            .with_device(self.device.clone(), Rc::clone(&self.defined))
            .with_structure(Use::Defined(structure));
        self.queue.push_back(line);
    }

    /// The structure `written` names, as `CStructureTable::zoek` finds it:
    /// under the module, or the last label for `.name`, then as written
    /// past the module's length. `global`, for `@name`, looks only as
    /// written.
    pub(super) fn find_structure(&self, written: &str, global: bool) -> Option<Rc<Structure>> {
        let full = if global {
            written.to_owned()
        } else if written.starts_with('.') {
            format!("{}{written}", self.last_label)
        } else if self.module.is_empty() {
            written.to_owned()
        } else {
            format!("{}.{written}", self.module)
        };
        if let Some(found) = self.structures.get(&full) {
            return Some(Rc::clone(found));
        }
        if global || self.module.is_empty() {
            return None;
        }
        full.get(self.module.len() + 1..)
            .and_then(|rest| self.structures.get(rest))
            .cloned()
    }

    /// The structure an instance line makes, if `line` is one SjASMPlus
    /// would find.
    pub(super) fn instance_of(&self, line: &Line) -> Option<Rc<Structure>> {
        let (written, _) = structure::instance(line.syntax())?;
        match written.strip_prefix('@') {
            Some(name) => self.find_structure(name, true),
            None => self.find_structure(&written, false),
        }
    }

    /// The structure being read, if its name was free.
    fn building_structure(&mut self) -> Option<&mut Structure> {
        self.building.as_mut()?.structure.as_mut()
    }

    fn add(&mut self, member: Member) {
        if let Some(structure) = self.building_structure() {
            structure.members.push(member);
        }
    }

    /// `[STRUCT] Unexpected`, for the text from `at` on.
    fn unexpected(&mut self, text: &Traced, at: usize, site: Span) {
        let rest = skip_blanks(text.bytes(), at);
        self.report(
            site,
            format!("[STRUCT] Unexpected: {}", text.rest(rest).trim_end()),
        );
    }

    /// Reads the values from byte `at` of `text`, separated by commas, and
    /// evaluates each with what the host knows now.
    fn values(&mut self, text: &Traced, at: usize, site: Span, host: &mut dyn Host) -> Values {
        let rest = skip_blanks(text.bytes(), at);
        if rest >= text.len() || at_comment(text.bytes(), rest) {
            return Values {
                values: Vec::new(),
                moves: None,
                clean: true,
            };
        }
        let mut line = Traced::default();
        line.push_made(" DB ", made_at(site));
        line.push_range(text, rest, text.len());
        let Some(parsed) = self.parse(line) else {
            return Values {
                values: Vec::new(),
                moves: None,
                clean: false,
            };
        };
        let operands: Vec<_> = match parsed.line.statement() {
            Some(Statement::Directive(directive)) => directive.operands().collect(),
            _ => Vec::new(),
        };
        let mut values = Vec::new();
        let mut moves = None;
        self.tell_names(host);
        for operand in operands {
            let value = match operand.expr().map(|expr| host.evaluate_member(&expr)) {
                Some(Ok(value)) => {
                    if values.is_empty() {
                        moves = value.moves;
                    }
                    Some(value.value())
                }
                Some(Err(message)) => {
                    self.report(site, message);
                    Some(0)
                }
                None => None,
            };
            values.push(value);
        }
        Values {
            values,
            moves,
            clean: parsed.problems.is_empty(),
        }
    }

    /// The pieces of the initialiser after the structure's name at byte
    /// `start` of `text`.
    fn initialiser(&mut self, text: &Traced, start: usize, site: Span) -> Vec<structure::Element> {
        let mut line = Traced::default();
        line.push_made(" ", made_at(site));
        line.push_range(text, start, text.len());
        self.parse(line)
            .and_then(|parsed| structure::instance(parsed.line.syntax()))
            .map(|(_, elements)| elements)
            .unwrap_or_default()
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

/// Where text the runner makes for a line at `site` comes from.
pub(super) fn made_at(site: Span) -> Origin {
    let at = Span::new(
        site.text(),
        lang198x_syntax::TextRange::empty(site.range().start()),
    );
    Origin::Synthesised {
        inputs: at,
        call_site: at,
    }
}
