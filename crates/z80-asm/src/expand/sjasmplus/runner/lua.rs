//! SjASMPlus's `LUA` blocks, for a host that runs Lua.
//!
//! The runner never runs Lua. For a host whose [`Host::runs_lua`] says it
//! does, it reads a `LUA` block's script, up to `ENDLUA`, without
//! substituting defines, and hands it over as a line of its own kind:
//! [`ActiveLine::lua`]. While the host runs the script, it may call back:
//!
//! - [`Runner::inject`] runs one line of source now, as SjASMPlus's
//!   `_pc` and `_pl` do. The host then takes the line's expansion from
//!   [`Runner::next_line`], which returns `None` once the line is done, and
//!   applies each line before the script goes on. A line that opens a block
//!   it does not close, such as `IF` or `DUP`, is refused, as SjASMPlus
//!   1.24.0 refuses it.
//! - [`Runner::read_define`] and [`Runner::argument_text`] read a define
//!   or a macro argument, and [`Runner::set_define`] sets a define.
//! - [`Runner::calculate`] and [`Runner::label_value`] have the host evaluate
//!   an expression or a label under the names in force, and
//!   [`Runner::name_label`] names a label the script defines.
//!
//! Measured on SjASMPlus 1.24.0: the word after `LUA` is `PASS1`, `PASS2`,
//! `PASS3` or `ALLPASS`, in capitals or in lower case, and `PASS3` if it is
//! missing; any other word is an error, and the block still runs in the
//! last pass. A source that ends inside a block is an error, and so is
//! anything but a comment after `ENDLUA`.
//!
//! `INCLUDELUA` hands over a whole file as a block that runs in the first
//! pass only. SjASMPlus looks for the file as `INCLUDE` does, ignores
//! anything after its name, and never gives
//! [`Warning::LuaMachineCode`] for it.
//!
//! [`Host::runs_lua`]: super::Host::runs_lua
//! [`ActiveLine::lua`]: crate::expand::ActiveLine::lua

use std::rc::Rc;

use lang198x_syntax::{FileId, Origin, Span, TextId};

use super::{Frame, Host, Parsed, RawLine, Runner, Source, macros, made, nowhere};
use crate::expand::sjasmplus::names;
use crate::expand::sjasmplus::reader::{FileName, file_name};
use crate::expand::sjasmplus::substitute::Value;
use crate::expand::sjasmplus::traced::Traced;
use crate::warning::Warning;

/// The passes a `LUA` block runs in, from the word after `LUA`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LuaPass {
    /// `PASS1`: the first pass only.
    Pass1,
    /// `PASS2`: the second pass only.
    Pass2,
    /// `PASS3`, or no word: the last pass only.
    Pass3,
    /// `ALLPASS`: every pass.
    AllPasses,
}

impl LuaPass {
    /// Whether the block runs in `pass`, counting SjASMPlus's three passes
    /// from 1.
    #[must_use]
    pub const fn runs_in(self, pass: u32) -> bool {
        match self {
            Self::Pass1 => pass == 1,
            Self::Pass2 => pass == 2,
            Self::Pass3 => pass == 3,
            Self::AllPasses => true,
        }
    }
}

/// A `LUA` block, read up to its `ENDLUA`, for the host to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LuaBlock {
    pass: LuaPass,
    script: String,
    site: Span,
    first_line: u32,
    end: Span,
    acknowledged: bool,
    path: Option<String>,
}

impl LuaBlock {
    /// The passes the block runs in.
    #[must_use]
    pub const fn pass(&self) -> LuaPass {
        self.pass
    }

    /// The script: the lines between `LUA` and `ENDLUA`, as written, each
    /// ending with a newline.
    #[must_use]
    pub fn script(&self) -> &str {
        &self.script
    }

    /// Where the `LUA` line is.
    #[must_use]
    pub const fn site(&self) -> Span {
        self.site
    }

    /// The path of the file `INCLUDELUA` read the script from, as the loader
    /// was given it, or `None` for a `LUA` block, whose script is in the
    /// file its [`site`](Self::site) is in.
    #[must_use]
    pub fn path(&self) -> Option<&str> {
        self.path.as_deref()
    }

    /// The number of the script's first line in its file, counting from 1.
    #[must_use]
    pub const fn first_line(&self) -> u32 {
        self.first_line
    }

    /// Where the `ENDLUA` line is, which SjASMPlus gives
    /// [`Warning::LuaMachineCode`] at.
    #[must_use]
    pub const fn end(&self) -> Span {
        self.end
    }

    /// Whether `luamc-ok` on the `LUA` or `ENDLUA` line silences
    /// [`Warning::LuaMachineCode`] for the block.
    #[must_use]
    pub const fn machine_code_acknowledged(&self) -> bool {
        self.acknowledged
    }
}

/// A `LUA` block whose script is being read.
pub(super) struct Script {
    block: LuaBlock,
    /// The `LUA` line, which the block is handed over as.
    parsed: Parsed,
    /// The file and start of the physical line last read into the script
    /// from a macro or repeat body, whose lines were split at colons when
    /// the body was stored.
    physical: Option<(FileId, usize)>,
}

impl<L: FnMut(&str) -> Option<String>> Runner<L> {
    /// Starts reading the script of the `LUA` block `parsed` opens, on
    /// `raw`.
    pub(super) fn start_lua(&mut self, parsed: Parsed, raw: &RawLine) {
        let bytes = parsed.text.bytes();
        let at = super::super::words::skip_blanks(bytes, parsed.keyword_end.unwrap_or(bytes.len()));
        let end = bytes[at..]
            .iter()
            .position(|byte| byte.is_ascii_whitespace() || *byte == b';')
            .map_or(bytes.len(), |length| at + length);
        let word = &parsed.text.text()[at..end];
        let pass = match word {
            "" => LuaPass::Pass3,
            "PASS1" | "pass1" => LuaPass::Pass1,
            "PASS2" | "pass2" => LuaPass::Pass2,
            "PASS3" | "pass3" => LuaPass::Pass3,
            "ALLPASS" | "allpass" => LuaPass::AllPasses,
            other => {
                let message = format!("[LUA] Syntax error: {other}");
                self.report(self.whole(&parsed), message);
                LuaPass::Pass3
            }
        };
        let rest = super::super::words::skip_blanks(bytes, end);
        if rest < bytes.len() && !parsed.text.text()[rest..].starts_with(';') {
            self.unsupported(&parsed, "Lua on the `LUA` line itself is not supported yet");
        }
        let comment = self.line_comment.as_deref().unwrap_or_default();
        let acknowledged = self.switches.silence(&Warning::LuaMachineCode, comment);
        let site = self.whole(&parsed);
        self.script = Some(Script {
            block: LuaBlock {
                pass,
                script: String::new(),
                site,
                first_line: raw.line + 1,
                end: site,
                acknowledged,
                path: None,
            },
            parsed,
            physical: None,
        });
    }

    /// Runs `INCLUDELUA`, written at `site`: hands the file's text over as a
    /// block that runs in the first pass only.
    pub(super) fn include_lua(&mut self, parsed: &Parsed, site: Span) {
        let at = parsed.keyword_end.unwrap_or(parsed.text.len());
        let name: FileName = match file_name(parsed.text.rest(at)) {
            Ok((name, _)) => name,
            Err(message) => {
                self.report(site, message);
                return;
            }
        };
        if name.written.contains('\\') {
            self.warn(Some(site), Warning::Backslash(name.written.clone()));
        }
        let (path, text) = match self.reader.whole_file(&name) {
            Ok(found) => found,
            Err(shown) => {
                self.report(site, format!("[INCLUDELUA] File doesn't exist: {shown}"));
                return;
            }
        };
        let block = LuaBlock {
            pass: LuaPass::Pass1,
            script: text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned(),
            site,
            first_line: 1,
            end: site,
            acknowledged: true,
            path: Some(path),
        };
        let line = self.active(parsed, false).with_lua(Rc::new(block));
        self.queue.push_back(line);
    }

    /// Reads `raw` into the script being read, or ends it at `ENDLUA`,
    /// handing the block over.
    pub(super) fn lua_line(&mut self, raw: &RawLine) {
        let text = raw.raw.text();
        let bytes = text.as_bytes();
        let start = super::super::words::skip_blanks(bytes, 0);
        if !super::super::words::word_at(bytes, start, "endlua") {
            if let Some(line) = self.script_line(raw)
                && let Some(script) = self.script.as_mut()
            {
                script.block.script.push_str(&line);
                script.block.script.push('\n');
            }
            return;
        }
        let Some(Script {
            mut block, parsed, ..
        }) = self.script.take()
        else {
            return;
        };
        let after = start + "endlua".len();
        let rest = text[after..].trim_start();
        // A body's line is placed by its call; `ENDLUA` itself is wanted.
        let own = raw
            .raw
            .registered(&mut self.provenance)
            .and_then(|line| line.anchor(0, line.len()));
        block.end = own.unwrap_or(raw.site);
        let comment = if rest.starts_with(';') { rest } else { "" };
        block.acknowledged |= self.switches.silence(&Warning::LuaMachineCode, comment);
        if !rest.is_empty() && !rest.starts_with(';') && !rest.starts_with("//") {
            self.report(raw.site, format!("Unexpected: {}", rest.trim_end()));
        }
        let line = self.active(&parsed, false).with_lua(Rc::new(block));
        self.queue.push_back(line);
    }

    /// Reads the next line of the innermost open file as it is written, for
    /// a script: SjASMPlus reads a script's lines whole, so a `;`, `:` or
    /// `/*` in it is Lua's, not a comment or a new statement.
    pub(super) fn next_script_line(&mut self) -> Option<RawLine> {
        let (id, range) = self.reader.whole_line()?;
        let index = usize::try_from(id.get()).ok()?;
        let text = self
            .reader
            .files()
            .get(index)?
            .text
            .get(range.start().to_usize()..range.end().to_usize())?
            .to_owned();
        let site = Span::new(TextId::File(id), range);
        let line = self.line_number(id, range.start().to_usize());
        let mut raw = Traced::default();
        raw.push_copied(&text, site, |from| Origin::Source { from });
        Some(RawLine {
            raw,
            line,
            size_tag: false,
            site,
            copy: false,
        })
    }

    /// The script line `raw` gives. A file's line is read whole already.
    /// A macro or repeat body's line was split at colons and lost its
    /// comment when the body was stored, so its whole physical line is read
    /// again from its file, once: `None` for the rest of a line already
    /// read.
    fn script_line(&mut self, raw: &RawLine) -> Option<String> {
        let in_file = matches!(
            self.frames.last().map(|frame| &frame.source),
            Some(Source::File)
        );
        let TextId::File(id) = raw.site.text() else {
            return Some(raw.raw.text().to_owned());
        };
        if in_file || raw.copy {
            return Some(raw.raw.text().to_owned());
        }
        let file = self.reader.files().get(usize::try_from(id.get()).ok()?)?;
        let text: &str = &file.text;
        let at = raw.site.range().start().to_usize().min(text.len());
        let start = text[..at].rfind(['\n', '\r']).map_or(0, |index| index + 1);
        let end = text[at..]
            .find(['\n', '\r'])
            .map_or(text.len(), |index| at + index);
        let line = text[start..end].to_owned();
        let script = self.script.as_mut()?;
        if script.physical == Some((id, start)) {
            return None;
        }
        script.physical = Some((id, start));
        Some(line)
    }

    /// Reports a `LUA` block still being read where its frame ends, as
    /// SjASMPlus reports its script ending without `ENDLUA`, at the block's
    /// `LUA` line.
    pub(super) fn lua_unfinished(&mut self) {
        if let Some(script) = self.script.take() {
            let at = script.block.site;
            self.report(at, "[LUA] Unexpected end of lua script".to_owned());
        }
    }

    /// Runs `text` as a line of source now, from inside `block`, as
    /// SjASMPlus's `_pc` and `_pl` do: `_pl` gives its line as it is, and
    /// `_pc` gives a line with no label, which is a line starting with a
    /// blank. Defines are substituted and a macro call runs, as for any
    /// line. A line break in `text` is a blank, so what follows it is still
    /// part of the line. Take the line's expansion from [`next_line`](Self::next_line)
    /// until it returns `None`, applying each line, before the script goes
    /// on. The line is numbered as the script's first; use
    /// [`inject_at`](Self::inject_at) to give the line it is made on.
    pub fn inject(&mut self, block: &LuaBlock, text: &str) {
        self.inject_at(block, block.first_line, text);
    }

    /// As [`inject`](Self::inject), from line `line` of the script's file,
    /// which `__LINE__` in `text` reads as.
    pub fn inject_at(&mut self, block: &LuaBlock, line: u32, text: &str) {
        let text = text.replace(['\n', '\r'], " ");
        let raw = RawLine {
            raw: made(&text, block.site),
            line,
            size_tag: false,
            site: block.site,
            copy: false,
        };
        self.stops.push(self.frames.len());
        let running = self.running();
        self.frames.push(Frame {
            source: Source::Injected(Some(raw)),
            blocks: Vec::new(),
            dots: Vec::new(),
            running,
            instance: None,
            swaps: self.swaps,
        });
    }

    /// Ends an injected line's run: a repeat, structure or `LUA` block it
    /// opened and did not close is refused, as SjASMPlus 1.24.0 refuses a
    /// `_pc("dup 2")`.
    pub(super) fn injection_ended(&mut self) {
        self.finish_collecting();
        if self.building.is_some() {
            self.unfinished_structure();
        }
        self.lua_unfinished();
    }

    /// The value of the expression `text`, as `sj.calc` gives it: defines
    /// and macro arguments are substituted, its names are read as those of a
    /// line here are, and `host` evaluates it.
    ///
    /// # Errors
    ///
    /// The host's message, or one saying `text` is not a single expression.
    /// SjASMPlus evaluates as much of such a text as it can read, or gives 0,
    /// without an error; that is not supported.
    pub fn calculate(
        &mut self,
        block: &LuaBlock,
        text: &str,
        host: &mut dyn Host,
    ) -> Result<i64, String> {
        let comments = self.comments;
        let raw = made(text, block.site);
        let substituted = self.substitute(&raw, block.first_line, host);
        self.comments = comments;
        self.evaluate_text(substituted.text.text(), host)
    }

    /// The value of the label `name`, as `sj.get_label` gives it: found as a
    /// name on a line here is, with no define substituted. `host` evaluates
    /// it.
    ///
    /// # Errors
    ///
    /// The host's message, or one saying `name` is not a label's name.
    pub fn label_value(&mut self, name: &str, host: &mut dyn Host) -> Result<i64, String> {
        if !is_label(name) {
            return Err(invalid_label(name));
        }
        self.evaluate_text(name, host)
    }

    /// The full name of the label `name`, as `sj.insert_label` defines it. A
    /// plain label becomes the one the local labels after it belong to, as
    /// one on a line does. Nothing is defined: that is the host's part.
    ///
    /// # Errors
    ///
    /// A message saying `name` is not a label's name.
    pub fn name_label(&mut self, name: &str) -> Result<String, String> {
        if !is_label(name) {
            return Err(invalid_label(name));
        }
        let defined = names::definition(name, &self.naming());
        if defined.moves_last {
            self.last_label.clone_from(&defined.name);
        }
        Ok(defined.name)
    }

    /// Has `host` evaluate `text`, one expression, under the names in force.
    pub(super) fn evaluate_text(&mut self, text: &str, host: &mut dyn Host) -> Result<i64, String> {
        self.tell_names(host);
        let expr = macros::whole_expression(text, self.profile)
            .ok_or_else(|| format!("`{text}` is not one expression"))?;
        host.evaluate(&expr)
    }

    /// The text of the define `name` for a script in `block`, as
    /// `sj.get_define` reads it, or `None` if there is none or it is a
    /// `DEFARRAY`. `__LINE__` is the line of the `ENDLUA`, which SjASMPlus
    /// has read before the script runs, and each read of `__COUNTER__`
    /// counts.
    pub fn read_define(&mut self, block: &LuaBlock, name: &str) -> Option<String> {
        match name {
            "__LINE__" => self.locate(block.end).map(|at| at.line.to_string()),
            "__COUNTER__" => Some(self.defines.count().to_string()),
            _ => self.define_text(name),
        }
    }

    /// The text of the define `name` as it is kept, or `None` if there is
    /// none or it is a `DEFARRAY`. `__LINE__` and `__COUNTER__` have no text
    /// of their own; [`read_define`](Self::read_define) gives their values.
    #[must_use]
    pub fn define_text(&self, name: &str) -> Option<String> {
        match self.defines.get(name)? {
            Value::Text(text) => Some(text.text().to_owned()),
            Value::Array(_) => None,
        }
    }

    /// The value of the innermost running macro's argument `name`, as
    /// `sj.get_define` reads it when asked to look at macro arguments, or
    /// `None` if no macro is running or it has none of that name.
    #[must_use]
    pub fn argument_text(&self, name: &str) -> Option<String> {
        let arguments = self.arguments()?;
        arguments
            .iter()
            .find(|(parameter, _)| parameter == name)
            .map(|(_, value)| value.text().to_owned())
    }

    /// The module the runner is in, its parts joined with dots, as
    /// `sj.get_modules` gives it: empty outside every module.
    #[must_use]
    pub fn module(&self) -> &str {
        &self.module
    }

    /// Defines `name` as the text `value`, as `sj.insert_define` does,
    /// replacing any value it had.
    pub fn set_define(&mut self, name: &str, value: &str) {
        self.defines.set(name, Value::Text(made(value, nowhere())));
    }
}

/// Whether `name` is a label's name: an identifier, perhaps with dots in it,
/// after any `!`, `@` and `.` SjASMPlus reads before one.
fn is_label(name: &str) -> bool {
    let name = name.strip_prefix('!').unwrap_or(name);
    let name = name.strip_prefix('@').unwrap_or(name);
    let name = name.strip_prefix('.').unwrap_or(name);
    name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.bytes().all(|b| {
            b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'?' | b'!' | b'#' | b'@')
        })
}

fn invalid_label(name: &str) -> String {
    format!("Invalid character at start of labelname: {name}")
}
