//! Reading SjASMPlus 1.24.0 source into segments, and opening its includes.
//!
//! This follows `ReadBufLine`, `OpenFile`, `IncludeFile` and `GetInputFile`
//! in SjASMPlus's `sjio.cpp`, and `GetDelimitedStringEx` in `reader.cpp`, at
//! tag `v1.24.0`. Measured on SjASMPlus 1.24.0:
//!
//! - A line splits into segments at each `:` outside strings, comments and
//!   block comments. The colon straight after a label in column 0 does not
//!   split, and neither does a colon in column 0.
//! - `\` right before a line ending joins the next line on. A lone `\r`, and
//!   `\n\r`, each end a line.
//! - An `INCLUDE` opens its file when it runs, and the rest of the line
//!   carries on after the file ends.
//! - A block comment still open at the end of an included file stays open
//!   in the file that included it. An `INCLUDE` while a block comment is
//!   open is an error.
//! - Includes nest at most 20 deep below the root file.

use std::rc::Rc;

use lang198x_syntax::{Diagnostic, DiagnosticKind, FileId, Span, TextId, TextRange, TextSize};

/// How many includes may be open below the root file at once, as
/// SjASMPlus's `OpenFile` allows.
const MAX_NESTING: usize = 20;

/// How many inclusions one reader makes in all. SjASMPlus has no such limit,
/// but a file that includes itself twice would otherwise open about a
/// million files before the nesting limit stops it.
const MAX_INCLUSIONS: usize = 4096;

/// The UTF-8 byte order mark, which SjASMPlus skips at the start of a file.
const BOM: &str = "\u{feff}";

/// How a file name is written: what `GetDelimitedStringEx` calls its
/// delimiter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Delimiter {
    /// Bare, up to the next space.
    None,
    /// In `"` quotes.
    Quotes,
    /// In `'` apostrophes.
    Apostrophes,
    /// In `<` and `>`, which skips the including file's directory.
    Angles,
}

/// A file name as an `INCLUDE` writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FileName {
    /// The name, with each `\` turned into `/` as SjASMPlus does.
    pub(crate) name: String,
    /// The name as written, any `\` kept, for SjASMPlus's warning of one.
    pub(crate) written: String,
    /// How the name, or its last part, was written.
    pub(crate) delimiter: Delimiter,
}

/// Reads a file name from the start of `text`, as `GetDelimitedStringEx`
/// does. Parts joined by `..` make one name, as in `"dir/".."file.asm"`.
/// Returns the name and how many bytes it took, or a message if a closing
/// delimiter is missing.
pub(crate) fn file_name(text: &str) -> Result<(FileName, usize), String> {
    let bytes = text.as_bytes();
    let mut pos = 0;
    let mut name = String::new();
    loop {
        pos = skip_blanks(bytes, pos);
        let delimiter = match bytes.get(pos) {
            Some(b'"') => Delimiter::Quotes,
            Some(b'\'') => Delimiter::Apostrophes,
            Some(b'<') => Delimiter::Angles,
            _ => Delimiter::None,
        };
        let close = match delimiter {
            Delimiter::None => b' ',
            Delimiter::Quotes => b'"',
            Delimiter::Apostrophes => b'\'',
            Delimiter::Angles => b'>',
        };
        if delimiter != Delimiter::None {
            pos += 1;
        }
        let begin = pos;
        while bytes.get(pos).is_some_and(|&b| b != close) {
            pos += 1;
        }
        name.push_str(&text[begin..pos]);
        if delimiter != Delimiter::None {
            if pos == bytes.len() {
                return Err(format!(
                    "the file name has no closing {}",
                    char::from(close)
                ));
            }
            pos += 1;
        }
        let next = skip_blanks(bytes, pos);
        if text[next..].starts_with("..") {
            pos = next + 2;
            continue;
        }
        return Ok((
            FileName {
                written: name.clone(),
                name: name.replace('\\', "/"),
                delimiter,
            },
            pos,
        ));
    }
}

/// Skips SjASMPlus's blanks: every control character and space.
fn skip_blanks(bytes: &[u8], mut pos: usize) -> usize {
    while bytes.get(pos).is_some_and(|&b| b != 0 && b <= b' ') {
        pos += 1;
    }
    pos
}

/// A file the reader opened: the root, or one inclusion of a file.
#[derive(Debug, Clone)]
pub(crate) struct File {
    /// The path the loader found the file at, or the root's name.
    pub(crate) path: String,
    /// The file's text.
    pub(crate) text: Rc<str>,
    /// The `INCLUDE` that opened this file, or `None` for the root.
    pub(crate) included_at: Option<Span>,
}

/// What ended a segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    /// A line ending, at this range.
    LineEnding(TextRange),
    /// A colon that split the line, at this range.
    Colon(TextRange),
    /// The segment was a size tag, `::` or `:.:`, which ends without taking
    /// anything more. The next segment starts as if after a colon.
    Tag,
    /// The end of the file.
    Eof,
}

/// A piece of one file that SjASMPlus reads as one line.
///
/// The segments of a file, each followed by its [`End`], cover the file's
/// text exactly, apart from a byte order mark at the start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Segment {
    /// The file it is in.
    pub(crate) file: FileId,
    /// Its text in that file, without the colon or line ending that ends it.
    /// A line continuation stays inside it.
    pub(crate) range: TextRange,
    /// Whether it starts after a splitting colon. Such a segment never has a
    /// label.
    pub(crate) after_colon: bool,
    /// How many block comments are open where it starts.
    pub(crate) comment_depth: u32,
    /// Whether it is a size tag: `::` or `:.:`, written straight after a
    /// splitting colon. Its range starts after that colon.
    pub(crate) size_tag: bool,
    /// What ended it.
    pub(crate) end: End,
}

/// An open file and where reading has got to in it.
#[derive(Debug, Clone, Copy)]
struct Frame {
    file: FileId,
    pos: usize,
    after_colon: bool,
}

/// Reads segments from a root file and the files it includes.
///
/// [`Reader::next`] returns the next segment of the innermost open file, and
/// `None` once that file has no more. [`Reader::leave`] then closes it and
/// goes back to the file that included it. [`Reader::include`] opens a file
/// while one runs.
pub(crate) struct Reader<L> {
    loader: L,
    search_paths: Vec<String>,
    files: Vec<File>,
    stack: Vec<Frame>,
    /// How many block comments are open. Like SjASMPlus's `blockComment`, it
    /// belongs to the reader, not a file: opening a file sets it to 0, and
    /// closing one leaves it as the file left it.
    comment_depth: u32,
    diagnostics: Vec<(TextId, Diagnostic)>,
}

impl<L: FnMut(&str) -> Option<String>> Reader<L> {
    /// Starts reading `text`, the root file, named `path`.
    ///
    /// `search_paths` are the directories given with `-I` or `--inc`, in
    /// order. SjASMPlus starts the list with `.`, its launch directory, and
    /// `--inc` with no directory empties it. `loader` returns the text of the
    /// file at a path, or `None` if there is none. Paths are the root's
    /// directory, or a search path, joined to the name an `INCLUDE` gives,
    /// with `.` and `..` resolved; an absolute name is passed as written.
    pub(crate) fn new(path: &str, text: &str, search_paths: Vec<String>, loader: L) -> Self {
        let mut reader = Self {
            loader,
            search_paths,
            files: Vec::new(),
            stack: Vec::new(),
            comment_depth: 0,
            diagnostics: Vec::new(),
        };
        let file = FileId::new(0);
        if TextSize::of(text).is_none() {
            let at = Span::new(TextId::File(file), TextRange::empty(TextSize::ZERO));
            reader.report(at, TOO_LONG);
            reader.open(path.to_owned(), Rc::from(""), None);
        } else {
            reader.open(path.to_owned(), Rc::from(text), None);
        }
        reader
    }

    /// Returns every file opened so far, in order. The root is first, as
    /// `FileId` 0.
    pub(crate) fn files(&self) -> &[File] {
        &self.files
    }

    /// Returns the problems found so far, each in the file it concerns.
    pub(crate) fn diagnostics(&self) -> &[(TextId, Diagnostic)] {
        &self.diagnostics
    }

    /// Returns the innermost open file, or `None` once the root is closed.
    pub(crate) fn current(&self) -> Option<FileId> {
        self.stack.last().map(|frame| frame.file)
    }

    /// Returns how deeply the innermost open file is included: 0 for the
    /// root. This is SjASMPlus's `__INCLUDE_LEVEL__`.
    pub(crate) fn depth(&self) -> usize {
        self.stack.len().saturating_sub(1)
    }

    /// Reads the next segment of the innermost open file, or returns `None`
    /// if it has no more.
    pub(crate) fn next(&mut self) -> Option<Segment> {
        let frame = *self.stack.last()?;
        let text = Rc::clone(&self.file(frame.file)?.text);
        let (segment, pos, after_colon) = self.segment(frame, &text)?;
        if let Some(top) = self.stack.last_mut() {
            top.pos = pos;
            top.after_colon = after_colon;
        }
        Some(segment)
    }

    /// Reads the rest of the innermost open file's current line as it is
    /// written, with no comment, colon or block-comment reading, as
    /// SjASMPlus reads a `LUA` block's script. Returns the file and the
    /// line's range without its line ending, or `None` at the end of the
    /// file.
    pub(crate) fn whole_line(&mut self) -> Option<(FileId, TextRange)> {
        let frame = *self.stack.last()?;
        let text = Rc::clone(&self.file(frame.file)?.text);
        if frame.pos >= text.len() {
            return None;
        }
        let rest = &text.as_bytes()[frame.pos..];
        let length = rest
            .iter()
            .position(|byte| matches!(byte, b'\n' | b'\r'))
            .unwrap_or(rest.len());
        let end = frame.pos + length;
        let next = match &text.as_bytes()[end..] {
            [b'\r', b'\n', ..] => end + 2,
            [_, ..] => end + 1,
            [] => end,
        };
        if let Some(top) = self.stack.last_mut() {
            top.pos = next;
            top.after_colon = false;
        }
        Some((frame.file, range(frame.pos, end)?))
    }

    /// Closes the innermost open file, and returns whether a file that
    /// included it is still open.
    pub(crate) fn leave(&mut self) -> bool {
        self.stack.pop();
        !self.stack.is_empty()
    }

    /// Opens the file `name` gives, as an `INCLUDE` at `site` does. The
    /// next segment comes from that file. The `INCLUDE` may be in the
    /// innermost open file or in a macro that file runs; either way the new
    /// file is found beside the innermost open file.
    ///
    /// The file is looked for in the including file's directory, unless the
    /// name is in `<` `>`, and then in the search paths, from the last to the
    /// first. A name in `<` `>` found in none of them is still looked for in
    /// the including file's directory, as SjASMPlus falls back to that path.
    pub(crate) fn include(&mut self, name: &FileName, site: Span) {
        let Some(includer) = self.current() else {
            return;
        };
        if self.comment_depth > 0 {
            self.report(site, "an INCLUDE cannot run while a block comment is open");
            return;
        }
        if name.name.is_empty() || name.name.ends_with('/') {
            self.report(site, "the file name is empty");
            return;
        }
        if self.stack.len() > MAX_NESTING {
            let message = format!("includes nest more than {MAX_NESTING} deep");
            self.report(site, message);
            return;
        }
        if self.files.len() >= MAX_INCLUSIONS {
            let message = format!("more than {MAX_INCLUSIONS} files are included");
            let diagnostic = Diagnostic::new(DiagnosticKind::Unsupported, site.range(), message);
            self.diagnostics.push((site.text(), diagnostic));
            return;
        }
        let (path, text) = match self.find(includer, name) {
            Ok(found) => found,
            Err(shown) => {
                self.report(site, format!("`{shown}` was not found"));
                return;
            }
        };
        if TextSize::of(&text).is_none() {
            self.report(site, TOO_LONG);
            return;
        }
        self.comment_depth = 0;
        self.open(path, Rc::from(text), Some(site));
    }

    /// Reads the file `name` names for `INCLUDELUA`, giving its path and its
    /// text without opening it, or the path that was not found.
    pub(crate) fn whole_file(&mut self, name: &FileName) -> Result<(String, String), String> {
        let Some(includer) = self.current() else {
            return Err(name.name.clone());
        };
        if name.name.is_empty() || name.name.ends_with('/') {
            return Err(name.name.clone());
        }
        self.find(includer, name)
    }

    /// Finds the file `name` names from the file `includer`, giving its path
    /// and text, or the path to report when there is none.
    fn find(&mut self, includer: FileId, name: &FileName) -> Result<(String, String), String> {
        let here = self.file(includer).map_or("", |file| directory(&file.path));
        let local = join(here, &name.name);
        let mut candidates = Vec::new();
        if is_absolute(&name.name) {
            candidates.push(name.name.clone());
        } else {
            if name.delimiter != Delimiter::Angles {
                candidates.push(local.clone());
            }
            for dir in self.search_paths.iter().rev() {
                candidates.push(join(dir, &name.name));
            }
            if name.delimiter == Delimiter::Angles {
                candidates.push(local.clone());
            }
        }
        candidates
            .into_iter()
            .find_map(|path| (self.loader)(&path).map(|text| (path, text)))
            .ok_or_else(|| {
                if is_absolute(&name.name) {
                    name.name.clone()
                } else {
                    local
                }
            })
    }

    fn open(&mut self, path: String, text: Rc<str>, included_at: Option<Span>) {
        let id = u32::try_from(self.files.len()).map_or(FileId::new(u32::MAX), FileId::new);
        let pos = if text.starts_with(BOM) { BOM.len() } else { 0 };
        self.files.push(File {
            path,
            text,
            included_at,
        });
        self.stack.push(Frame {
            file: id,
            pos,
            after_colon: false,
        });
    }

    fn file(&self, id: FileId) -> Option<&File> {
        usize::try_from(id.get())
            .ok()
            .and_then(|index| self.files.get(index))
    }

    fn report(&mut self, at: Span, message: impl Into<String>) {
        let diagnostic = Diagnostic::new(DiagnosticKind::Invalid, at.range(), message);
        self.diagnostics.push((at.text(), diagnostic));
    }

    /// Reads one segment of `text` from `frame`, as `ReadBufLine` does, and
    /// returns it with where the next one starts and whether that one starts
    /// after a colon.
    fn segment(&mut self, frame: Frame, text: &str) -> Option<(Segment, usize, bool)> {
        let scan = Scan::new(text.as_bytes(), frame.pos, self.comment_depth);
        let start_depth = self.comment_depth;
        let scanned = scan.run(frame.after_colon)?;
        self.comment_depth = scanned.comment_depth;
        let range = range(scanned.start, scanned.content_end)?;
        let segment = Segment {
            file: frame.file,
            range,
            after_colon: frame.after_colon,
            comment_depth: start_depth,
            size_tag: scanned.size_tag,
            end: scanned.end,
        };
        Some((segment, scanned.next, scanned.next_after_colon))
    }
}

const TOO_LONG: &str = "the file is longer than 4 GiB";

/// A byte range as a `TextRange`. Every file the reader opens fits in one.
fn range(start: usize, end: usize) -> Option<TextRange> {
    let start = TextSize::try_from(start).ok()?;
    let end = TextSize::try_from(end).ok()?;
    TextRange::new(start, end)
}

/// What scanning one segment found.
struct Scanned {
    start: usize,
    content_end: usize,
    end: End,
    next: usize,
    next_after_colon: bool,
    size_tag: bool,
    comment_depth: u32,
}

/// The state `ReadBufLine` keeps while it copies one segment.
struct Scan<'t> {
    bytes: &'t [u8],
    pos: usize,
    comment_depth: u32,
}

impl Scan<'_> {
    fn new(bytes: &[u8], pos: usize, comment_depth: u32) -> Scan<'_> {
        Scan {
            bytes,
            pos,
            comment_depth,
        }
    }

    fn at(&self, offset: usize) -> Option<u8> {
        self.bytes.get(self.pos + offset).copied()
    }

    fn at_line_ending(&self) -> bool {
        matches!(self.at(0), Some(b'\n' | b'\r'))
    }

    /// The length of the line ending here: `\r\n` and `\n\r` are one.
    fn line_ending_len(&self) -> usize {
        match (self.at(0), self.at(1)) {
            (Some(b'\n'), Some(b'\r')) | (Some(b'\r'), Some(b'\n')) => 2,
            _ => 1,
        }
    }

    fn run(mut self, after_colon: bool) -> Option<Scanned> {
        let start = self.pos;
        if start >= self.bytes.len() {
            return None;
        }
        let mut size_tag = false;
        let mut label = false;
        // Whether anything is copied yet. A colon splits only after
        // something is: a segment after a colon starts with a copied space.
        let mut copied = after_colon;
        if after_colon {
            if self.at(0) == Some(b'.') {
                self.pos += 1;
            }
            if self.at(0) == Some(b':') {
                self.pos += 1;
                size_tag = true;
            }
        } else if self.comment_depth == 0 {
            label = true;
            while matches!(self.at(0), Some(b' ' | b'\t')) {
                self.pos += 1;
            }
            if self.at(0) == Some(b'>') {
                // The indentation and `>` are dropped, and a label may
                // follow.
                self.pos += 1;
            } else if self.pos > start {
                label = false;
                copied = true;
            }
        }
        let mut after_non_alnum_next = true;
        while !size_tag
            && self.pos < self.bytes.len()
            && !self.at_line_ending()
            && (self.comment_depth > 0 || !copied || self.at(0) != Some(b':'))
        {
            let c = self.bytes[self.pos];
            self.pos += 1;
            let after_non_alnum = after_non_alnum_next;
            after_non_alnum_next = !c.is_ascii_alphanumeric();
            if c == b'\\' && self.at_line_ending() {
                self.pos += self.line_ending_len();
                continue;
            }
            copied = true;
            if c == b'*' && self.at(0) == Some(b'/') {
                self.comment_depth = self.comment_depth.saturating_sub(1);
                self.pos += 1;
                continue;
            }
            if c == b'/' && self.at(0) == Some(b'*') {
                self.comment_depth = self.comment_depth.saturating_add(1);
                self.pos += 1;
                continue;
            }
            if self.comment_depth > 0 {
                continue;
            }
            label = label && is_label_char(c);
            if label {
                self.label_end(&mut label);
                continue;
            }
            if c == b';' || (c == b'/' && self.at(0) == Some(b'/')) {
                while self.pos < self.bytes.len() && !self.at_line_ending() {
                    self.pos += 1;
                }
                continue;
            }
            if after_non_alnum && (c == b'"' || c == b'\'') {
                self.string(c);
            }
        }
        let content_end = self.pos;
        let (end, next_after_colon) = if self.pos < self.bytes.len() && self.at_line_ending() {
            let len = self.line_ending_len();
            self.pos += len;
            (End::LineEnding(range(content_end, self.pos)?), false)
        } else if size_tag {
            (End::Tag, true)
        } else if self.at(0) == Some(b':') {
            self.pos += 1;
            (End::Colon(range(content_end, self.pos)?), true)
        } else {
            (End::Eof, false)
        };
        Some(Scanned {
            start,
            content_end,
            end,
            next: self.pos,
            next_after_colon,
            size_tag,
            comment_depth: self.comment_depth,
        })
    }

    /// After a label character: an offset `+n` or `+*` ends the label, and
    /// so does a colon, which belongs to the label instead of splitting.
    fn label_end(&mut self, label: &mut bool) {
        if self.at(0) == Some(b'+') {
            *label = false;
            self.pos += 1;
            if self.at(0).is_some_and(|b| b.is_ascii_digit() || b == b'*') {
                self.pos += 1;
            }
        }
        if self.at(0) == Some(b':') {
            self.pos += 1;
            *label = false;
        }
    }

    /// Skips a string that opened with `quote`, up to its closing quote or
    /// the end of the line. In `"` strings a `\` escapes the next character.
    fn string(&mut self, quote: u8) {
        let escapes = quote == b'"';
        let mut escaped = 0;
        loop {
            if escaped > 0 {
                escaped -= 1;
            }
            // A NUL ends the string where it stands, unread, as a line
            // ending does; the segment goes on after it.
            let Some(c) = self.at(0).filter(|&c| c != 0 && !self.at_line_ending()) else {
                return;
            };
            self.pos += 1;
            if escapes && escaped == 0 && c == b'\\' {
                escaped = 2;
            }
            if escaped == 0 && c == quote {
                return;
            }
        }
    }
}

/// Whether `c` may be part of a label, as `islabchar` decides.
fn is_label_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'?' | b'!' | b'#' | b'@')
}

/// The directory part of `path`, without its last `/`, or `""` if it has
/// none.
fn directory(path: &str) -> &str {
    path.rfind('/').map_or("", |i| &path[..i])
}

/// Whether `name` is absolute: it starts with `/`, or with a drive letter
/// and a colon.
fn is_absolute(name: &str) -> bool {
    let bytes = name.as_bytes();
    name.starts_with('/')
        || (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
}

/// `name` in the directory `dir`, with `.` and `..` resolved. A `..` that
/// would climb above the start is kept.
fn join(dir: &str, name: &str) -> String {
    let joined = if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    };
    let absolute = joined.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| *last != "..") => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    let path = parts.join("/");
    if absolute { format!("/{path}") } else { path }
}

#[cfg(test)]
mod tests;
