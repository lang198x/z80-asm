//! Running a SjASMPlus 1.24.0 program, one segment at a time.
//!
//! SjASMPlus reads a segment, substitutes it and runs it before it reads the
//! next. The runner does the same and hands each line that assembles to the
//! host. It handles what SjASMPlus does before assembling: the conditional
//! blocks, macros, repeats, `DEFINE`, `UNDEFINE`, `DEFARRAY`, `INCLUDE`
//! and `END`. Lua comes in a later step and is reported as unsupported.
//!
//! Lines come from a stack of frames: the files open, and the macro and
//! repeat bodies running, innermost last. Each keeps its own conditional
//! blocks, as SjASMPlus's `ReadFile` and `SkipFile` read from whichever is
//! innermost, and the copies its dot repeaters have still to run. While a
//! repeat's body is read, every line goes into it, whichever frame it comes
//! from.
//!
//! The runner makes one pass. SjASMPlus makes three, so the host makes a
//! runner for each and keeps its labels between them.

mod conditional;
mod directive;
mod dot;
mod lua;
mod macros;

pub use lua::{LuaBlock, LuaPass};
mod opt;
mod repeats;
mod structures;

use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use lang198x_syntax::{
    Diagnostic, DiagnosticKind, ExpansionBuilder, FileId, Origin, Provenance, Span, TextId,
    TextRange, TextSize,
};

use super::Naming;
use super::line::line;
use super::names;
use super::reader::{Reader, file_name};
use super::substitute::{Defines, Problem, Substituted, Substituter, Value};
use super::traced::Traced;
use crate::ast::{Expr, Line, SourceFile, Statement, View};
use crate::expand::{ActiveLine, Location, Running, calls_from};
use crate::parser::{Known, parse_known};
use crate::warning::{Warning, WarningSwitches};
use crate::{ParseError, Profile};

use conditional::{Block, Kind};
use dot::Dot;
use macros::{BodyLine, Call, Macro};
use repeats::{Collecting, MAX_REPEATED, MAX_TEXT, Repeat};
use structures::Building;

/// What the [`Runner`] needs from the assembler running it.
pub trait Host {
    /// Evaluates `expr` with what the host knows in this pass, for an `IF`,
    /// `IFN` or `ELSEIF`. A label with no value yet is not an error here:
    /// SjASMPlus warns and carries on.
    ///
    /// # Errors
    ///
    /// A message saying why the expression has no value. The runner reports
    /// it and opens no block, as SjASMPlus does for a syntax error.
    fn evaluate(&mut self, expr: &Expr) -> Result<i64, String>;

    /// The names in the expressions the host is asked for next are read
    /// under `names`: the module, the last label, the macro call and the
    /// temporary labels so far, as a line's names are. The runner says so
    /// before each. A host that reads names as written keeps the default,
    /// which ignores it.
    fn names(&mut self, names: &Names) {
        let _ = names;
    }

    /// Evaluates `expr`, an `IF`, `IFN` or `ELSEIF` condition, and says
    /// whether a label in it has no value yet in this pass, which SjASMPlus
    /// warns of as a forward reference. A host that does not say keeps the
    /// default: [`evaluate`](Self::evaluate), with no forward reference.
    ///
    /// # Errors
    ///
    /// As [`evaluate`](Self::evaluate).
    fn evaluate_condition(&mut self, expr: &Expr) -> Result<Evaluated, String> {
        self.evaluate(expr)
            .map(|value| Evaluated::new(value, false))
    }

    /// Evaluates `expr`, a structure member's default, and says how it moves
    /// with a relocated block. A host that does not relocate keeps the
    /// default, [`evaluate`](Self::evaluate).
    ///
    /// # Errors
    ///
    /// As [`evaluate`](Self::evaluate).
    fn evaluate_member(&mut self, expr: &Expr) -> Result<Evaluated, String> {
        self.evaluate(expr)
            .map(|value| Evaluated::new(value, false))
    }

    /// Evaluates `expr`, a `DEFARRAY` index, or returns `None` if it has no
    /// value yet, as when a label it uses is defined further on. SjASMPlus
    /// then leaves the array's name as written.
    fn evaluate_index(&mut self, expr: &Expr) -> Option<i64> {
        self.evaluate_member(expr)
            .ok()
            .filter(|index| !index.forward)
            .map(|index| index.value)
    }

    /// Says whether a line has read the value of the label `name`, for
    /// `IFUSED` and `IFNUSED`. The name is in full, with its module and the
    /// label it is under, and the last label defined is asked about by name,
    /// so `name` is never `None`. An assembler hears of each use from
    /// [`Known::uses`](crate::lower::Known::uses).
    fn is_used(&mut self, name: Option<&str>) -> bool;

    /// The macro `name` has started running. Its lines follow, until
    /// [`Host::leave_macro`].
    fn enter_macro(&mut self, name: &str) {
        let _ = name;
    }

    /// The macro last entered has finished.
    fn leave_macro(&mut self) {}

    /// Whether the host runs SjASMPlus's `LUA` blocks. If it does, the
    /// runner hands each block over, read up to its `ENDLUA`, as a line of
    /// its own kind: see [`LuaBlock`]. If not, the default, a `LUA` block
    /// is reported as not supported and skipped.
    fn runs_lua(&self) -> bool {
        false
    }

    /// Evaluates `expr`, a `DUP` or `REPT` count, or a `WHILE` condition or
    /// limit, with what the host knows in this pass.
    ///
    /// # Errors
    ///
    /// A message saying why the expression has no value. The runner reports
    /// it, and the repeat does not run.
    fn evaluate_repeat(&mut self, expr: &Expr) -> Result<Evaluated, String>;

    /// Sets the `DEFL` label `name`, a `DUP` or `REPT` index, to `value`
    /// before each pass through the body.
    ///
    /// # Errors
    ///
    /// A message if `name` cannot be set, as when it is an `EQU`. The runner
    /// reports it only before the first pass, as SjASMPlus does; SjASMPlus
    /// also reports it only in its first pass, which the host knows.
    fn set_index(&mut self, name: &str, value: i64) -> Result<(), String>;
}

/// The value of a repeat's count or condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Evaluated {
    /// The value, using what each label is worth in this pass.
    pub(crate) value: i64,
    /// Whether a label in the expression has no value yet in this pass.
    /// SjASMPlus refuses such a count, though it still uses the value, and
    /// stops a `WHILE` whose condition has one.
    pub(crate) forward: bool,
    /// How the value moves with a relocated block, if it does.
    pub(crate) moves: Option<Moved>,
}

/// How a value changes when a SjASMPlus `RELOCATE_START` block moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moved {
    /// As an address in the block does.
    Address,
    /// As the high byte of one does, in a `HIGH` block.
    Page,
    /// In some other way, which no table can correct.
    Otherwise,
}

impl Evaluated {
    /// A `value`, and whether a label in its expression has no value yet in
    /// this pass.
    #[must_use]
    pub const fn new(value: i64, forward: bool) -> Self {
        Self {
            value,
            forward,
            moves: None,
        }
    }

    /// The same value, which moves with a relocated block as `moves` says.
    #[must_use]
    pub const fn with_moves(mut self, moves: Option<Moved>) -> Self {
        self.moves = moves;
        self
    }

    /// Returns the value.
    #[must_use]
    pub const fn value(self) -> i64 {
        self.value
    }

    /// Returns whether a label in the expression has no value yet.
    #[must_use]
    pub const fn forward(self) -> bool {
        self.forward
    }
}

/// A line read from a file or a macro's body, before substitution.
struct RawLine {
    raw: Traced,
    /// The line it was written on, for `__LINE__`.
    line: u32,
    size_tag: bool,
    /// Where it is, for reporting.
    site: Span,
    /// Whether it is a dot repeater's copy, which runs whatever block it
    /// is in.
    copy: bool,
}

/// `text` without the blanks SjASMPlus allows after an `@` that keeps a
/// macro from being used, as in `@ nop`, which the parser reads as one word.
fn without_gap(text: Traced) -> Traced {
    let bytes = text.bytes();
    let mut at = 0;
    while bytes
        .get(at)
        .is_some_and(|&c| super::words::is_label_char(c))
    {
        at += 1;
    }
    if at > 0 && bytes.get(at) == Some(&b':') {
        at += 1;
    }
    at = super::words::skip_blanks(bytes, at);
    let word = super::words::skip_blanks(bytes, at + 1);
    if bytes.get(at) != Some(&b'@')
        || word == at + 1
        || !super::words::is_label_start(bytes, word, true)
    {
        return text;
    }
    let mut joined = Traced::default();
    joined.push_range(&text, 0, at + 1);
    joined.push_range(&text, word, text.len());
    joined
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

/// Where lines come from.
enum Source {
    /// The innermost open file, through the reader.
    File,
    /// A macro's body, running.
    Macro(Call),
    /// A repeat's body, running.
    Repeat(Repeat),
    /// A line a host's Lua script gave through [`Runner::inject`], until
    /// it has been read.
    Injected(Option<RawLine>),
}

/// A file open or a macro or repeat running, with its conditional blocks
/// and dot repeaters.
struct Frame {
    source: Source,
    blocks: Vec<Block>,
    /// The dot repeaters with copies still to run, innermost last.
    dots: Vec<Dot>,
    /// The macro call or repeat running its lines, linked to those around
    /// it, or `None` outside them all.
    running: Option<Rc<Running>>,
    /// A macro call's instance, `3.1`, which its local labels are named
    /// under; `None` for any other frame.
    instance: Option<String>,
    /// How many more `SLDOPT swapon` than `swapoff` had run when it
    /// started, SjASMPlus's `sldSwapSrcPos`.
    swaps: i64,
}

/// What SjASMPlus names a name under where the runner evaluates an
/// expression: see [`Host::names`].
#[derive(Debug, Clone)]
pub struct Names(#[cfg_attr(not(feature = "ir"), allow(dead_code))] pub(crate) Rc<Naming>);

/// A place in a SjASMPlus program that `SIZEOF` counts by, which no line
/// shows: see [`Runner::take_size_marks`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SizeMark {
    /// A macro or an included file starts. Its labels are further in than
    /// those around it.
    Open,
    /// A `MODULE` starts, which stops every count, and is further in.
    Module,
    /// A macro, a file or a module ends, and with it the counts of its
    /// labels.
    Close,
    /// `::`, which stops counts as a main label does.
    Main,
    /// `:.:`, which stops counts as a local label does.
    Local,
}

/// A device a SjASMPlus program has open: see [`Runner::open_device`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct OpenDevice {
    /// Its number among those made this pass, from 0.
    pub number: usize,
    /// Its RAMTOP: -1 for memory left blank, or 0 for a device that keeps
    /// none, which is any but a Spectrum before the Next.
    pub ramtop: i64,
}

/// A device set before a pass begins, because the pass before ran one
/// `DEVICE` line only: see [`Runner::global_device`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlobalDevice {
    device: super::devices::Key,
    ramtop: i64,
}

/// The devices `DEFDEVICE` made in a pass, for the passes after it: see
/// [`Runner::defined_devices`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefinedDevices(super::devices::Defined);

/// How much of `text` is one value, up to a blank: all of it, if no shorter
/// part ending at one is.
fn value_length(text: &str, profile: Profile) -> usize {
    let blanks = text.rmatch_indices(char::is_whitespace).map(|(at, _)| at);
    std::iter::once(text.len())
        .chain(blanks)
        .find(|&end| macros::whole_expression(&text[..end], profile).is_some())
        .unwrap_or(text.len())
}

/// What runs once the host has seen a line's label.
enum Pending {
    /// A conditional block opens.
    Open(Kind, Parsed),
    /// A macro starts running.
    Call(Call),
    /// A repeat starts reading its body.
    Repeat(Parsed),
    /// A dot repeater at a byte of the line, written on a line of the file,
    /// starts.
    Dot(Parsed, usize, u32),
}

/// Runs a SjASMPlus 1.24.0 program for one pass.
///
/// It reads the program a piece at a time, as SjASMPlus does, and runs its
/// conditionals, macros, repeats, defines and includes. Each line that
/// assembles comes back from [`Runner::next_line`], with any label first on
/// a line of its own when a directive follows it, so the label is defined
/// before the directive asks about it. Lua is reported as unsupported.
///
/// ```
/// use lang198x_z80_asm::Profile;
/// use lang198x_z80_asm::ast::{Expr, View};
/// use lang198x_z80_asm::expand::sjasmplus::{Defines, Evaluated, Host, Runner};
///
/// /// Knows numbers and nothing else.
/// struct Numbers;
///
/// impl Host for Numbers {
///     fn evaluate(&mut self, expr: &Expr) -> Result<i64, String> {
///         let text = expr.syntax().text();
///         text.trim().parse().map_err(|_| format!("no value for {text}"))
///     }
///     fn is_used(&mut self, _: Option<&str>) -> bool {
///         false
///     }
///     fn evaluate_repeat(&mut self, expr: &Expr) -> Result<Evaluated, String> {
///         self.evaluate(expr).map(|value| Evaluated::new(value, false))
///     }
///     fn set_index(&mut self, _: &str, _: i64) -> Result<(), String> {
///         Ok(())
///     }
/// }
///
/// let text = " DEFINE X 2\n DUP X\n nop\n EDUP\n IF 0\n halt\n ENDIF\n";
/// let mut runner = Runner::new(
///     "main.asm",
///     text,
///     Vec::new(),
///     |_: &str| None,
///     Profile::SJASMPLUS_1_24_0,
///     Defines::predefined(3, 0, 0),
/// )
/// .expect("a SjASMPlus profile");
/// let mut lines = Vec::new();
/// while let Some(line) = runner.next_line(&mut Numbers) {
///     lines.push(line.line().syntax().text().trim().to_owned());
/// }
/// assert_eq!(lines, ["nop", "nop"]);
/// assert!(runner.diagnostics().is_empty());
/// ```
pub struct Runner<L> {
    reader: Reader<L>,
    profile: Profile,
    provenance: Provenance,
    defines: Defines,
    known: Known,
    macros: HashMap<String, Rc<Macro>>,
    /// The block comments substitution has open, SjASMPlus's `comlin`.
    comments: u32,
    /// The comment the line being run ends with, from its `;` or `//`.
    line_comment: Option<String>,
    /// How many more `SLDOPT swapon` than `swapoff` have run.
    swaps: i64,
    /// Whether `ENCODING "dos"` is on, changing each line as it is read.
    dos: bool,
    frames: Vec<Frame>,
    /// Whether a `LUA` block is being skipped.
    lua: bool,
    /// The `LUA` block whose script is being read for the host, if any.
    script: Option<lua::Script>,
    /// For each line [`Runner::inject`] gave that is still running, how
    /// many frames were open before it: `next_line` returns `None` once
    /// they are all that are left.
    stops: Vec<usize>,
    /// The repeat whose body is being read, if any.
    collecting: Option<Collecting>,
    /// How many lines repeats have run, counting one for each pass.
    repeated: usize,
    /// How many they may run before the runner stops.
    max_repeated: usize,
    /// How much text has been parsed, counting each time a line runs.
    text_run: usize,
    /// How much may be before the run stops.
    max_text: usize,
    /// Set when macro calls nest too deeply for the run to go on.
    too_deep: bool,
    queue: VecDeque<ActiveLine>,
    pending: Option<Pending>,
    /// Whether `END` ran. Macro bodies already running still finish, as
    /// SjASMPlus's `CMacroTable::Emit` does not stop for it.
    ended: bool,
    /// Where each line starts in each file, for `__LINE__`.
    line_starts: HashMap<FileId, Vec<usize>>,
    diagnostics: Vec<(TextId, Diagnostic)>,
    /// Warnings given and not yet taken, each where it was given, if it was
    /// given at a line.
    warnings: Vec<(Option<Span>, Warning)>,
    /// The module, its parts joined with dots: SjASMPlus's `ModuleName`.
    module: String,
    /// The last plain label, fully qualified: SjASMPlus's `vorlab`.
    last_label: String,
    /// The last label a line defined, local ones included but not a `DEFL`:
    /// SjASMPlus's `LastParsedLabel`, which `IFUSED` alone asks about.
    last_defined: Option<String>,
    /// How many macro calls have started this pass, SjASMPlus's
    /// `macronummer`, which names each call's local labels.
    macro_calls: u32,
    /// How many times each temporary label has been defined this pass.
    temporary: std::collections::BTreeMap<String, u32>,
    /// The structures defined so far this pass, by their full names.
    structures: HashMap<String, Rc<super::structure::Structure>>,
    /// The structure whose members are being read, if any.
    building: Option<Building>,
    /// The syntax options `OPT` set, and those `OPT push` kept.
    syntax: super::Syntax,
    /// The device `DEVICE` chose, if any.
    device: Option<Rc<super::devices::Device>>,
    /// The devices `DEFDEVICE` has made.
    defined: super::devices::Defined,
    /// Whether those came from the pass before, so that this one's
    /// `DEFDEVICE` lines do nothing.
    defined_before: bool,
    /// The devices `DEVICE` has made this pass, each with its RAMTOP, as
    /// SjASMPlus's `Devices` list keeps them: a name finds one only as its
    /// ID is written, in capitals.
    opened: Vec<(Rc<super::devices::Device>, super::devices::Key, i64)>,
    /// What `SIZEOF` counts by, each with how many lines were handed over
    /// before it.
    sizes: Vec<(usize, SizeMark)>,
    /// How many lines [`next_line`](Self::next_line) has given.
    given: usize,
    /// Which of those is open.
    open: Option<usize>,
    /// How many `DEVICE` lines have run this pass, SjASMPlus's
    /// `deviceDirectivesCount`.
    device_lines: usize,
    /// The device set before the pass began, if the pass before ran one
    /// `DEVICE` line only.
    global_device: Option<GlobalDevice>,
    syntax_stack: Vec<super::Syntax>,
    /// Which named warnings `OPT -W` has left on.
    switches: WarningSwitches,
}

impl<L: FnMut(&str) -> Option<String>> Runner<L> {
    /// Prepares to run `text`, the root file named `path`, with `profile`
    /// and with `defines` in force. [`Defines::predefined`] gives the ones
    /// SjASMPlus starts each pass with.
    ///
    /// `loader` reads an included file, given a path, or returns `None` if
    /// there is none. An `INCLUDE "name"` tries `name` beside the file that
    /// includes it, then in each of `search_paths`; `INCLUDE <name>` tries
    /// only `search_paths`.
    ///
    /// # Errors
    ///
    /// [`ParseError::Unsupported`] if `profile` is not SjASMPlus's.
    pub fn new(
        path: &str,
        text: &str,
        search_paths: Vec<String>,
        loader: L,
        profile: Profile,
        defines: Defines,
    ) -> Result<Self, ParseError> {
        if !profile.is_sjasmplus() {
            return Err(ParseError::unsupported(profile));
        }
        let mut runner = Self {
            reader: Reader::new(path, text, search_paths, loader),
            profile,
            provenance: Provenance::new(),
            defines,
            known: Known::default(),
            macros: HashMap::new(),
            comments: 0,
            line_comment: None,
            swaps: 0,
            dos: false,
            frames: vec![Frame {
                source: Source::File,
                blocks: Vec::new(),
                dots: Vec::new(),
                running: None,
                instance: None,
                swaps: 0,
            }],
            lua: false,
            script: None,
            stops: Vec::new(),
            collecting: None,
            repeated: 0,
            max_repeated: MAX_REPEATED,
            text_run: 0,
            max_text: MAX_TEXT,
            too_deep: false,
            queue: VecDeque::new(),
            pending: None,
            ended: false,
            line_starts: HashMap::new(),
            diagnostics: Vec::new(),
            warnings: Vec::new(),
            module: String::new(),
            last_label: Naming::first_label(""),
            last_defined: None,
            macro_calls: 0,
            temporary: std::collections::BTreeMap::new(),
            structures: HashMap::new(),
            building: None,
            syntax: super::Syntax::default(),
            device: None,
            opened: Vec::new(),
            sizes: Vec::new(),
            given: 0,
            open: None,
            device_lines: 0,
            global_device: None,
            defined: Rc::default(),
            defined_before: false,
            syntax_stack: Vec::new(),
            switches: WarningSwitches::default(),
        };
        runner.set_file_defines(true);
        Ok(runner)
    }

    /// Returns where every expansion's text came from, so a line's span
    /// leads back to the files.
    #[must_use]
    pub fn provenance(&self) -> &Provenance {
        &self.provenance
    }

    /// Returns the defines in force.
    #[cfg(test)]
    pub(crate) fn defines(&self) -> &Defines {
        &self.defines
    }

    /// Returns where `span` starts in a file the program read, following it
    /// back through includes, macros, repeats and substitution. Text the
    /// runner made, such as the blank it puts before a segment after a
    /// colon, is passed over to the first character a file holds. Returns
    /// `None` for a span the runner did not make, or one no file holds any
    /// of, such as a define given by the caller.
    #[must_use]
    pub fn locate(&self, span: Span) -> Option<Location> {
        let from_file = |at: TextSize, len: u32| {
            let piece = Span::new(span.text(), TextRange::at(at, TextSize::new(len))?);
            let traced = self.provenance.trace(piece)?;
            matches!(traced.text(), TextId::File(_)).then_some(traced)
        };
        let start = span.range().start();
        let within = from_file(start, 0).or_else(|| {
            (start.get()..span.range().end().get()).find_map(|at| from_file(TextSize::new(at), 1))
        });
        // An empty span at the end of a line, where a value was expected,
        // covers no byte a file holds: it is just after the line's last.
        let (traced, after) = match within {
            Some(traced) => (traced, 0),
            None => (from_file(TextSize::new(start.get().checked_sub(1)?), 1)?, 1),
        };
        let TextId::File(file) = traced.text() else {
            return None;
        };
        let offset = traced.range().start().to_usize() + after;
        let computed;
        let starts = match self.line_starts.get(&file) {
            Some(starts) => starts,
            None => {
                let text = self.reader.files().get(usize::try_from(file.get()).ok()?)?;
                computed = line_starts(&text.text);
                &computed
            }
        };
        let line = starts.partition_point(|&start| start <= offset);
        let line_start = *starts.get(line.checked_sub(1)?)?;
        // A stand-in for a byte that is not UTF-8 is longer than its byte.
        let text = self.reader.files().get(usize::try_from(file.get()).ok()?)?;
        let before = text
            .text
            .get(line_start..offset)
            .map_or(offset - line_start, crate::source_bytes::len);
        Some(Location {
            file,
            line: u32::try_from(line).ok()?,
            column: u32::try_from(before + 1).ok()?,
        })
    }

    /// Returns the macro calls and repeats running `line`, innermost first.
    /// A line outside them has none.
    #[must_use]
    pub fn calls(&self, line: &ActiveLine) -> Vec<crate::expand::Call> {
        calls_from(line.running(), &|span| self.locate(span))
    }

    /// Returns the path the loader found the file `file` at, or the root's
    /// name, as [`Runner::locate`] names files.
    #[must_use]
    pub fn path(&self, file: FileId) -> Option<&str> {
        self.reader
            .files()
            .get(usize::try_from(file.get()).ok()?)
            .map(|file| file.path.as_str())
    }

    /// Returns where the `INCLUDE` that opened `file` is, or `None` for the
    /// root.
    #[must_use]
    pub fn included_at(&self, file: FileId) -> Option<Location> {
        let file = self.reader.files().get(usize::try_from(file.get()).ok()?)?;
        self.locate(file.included_at?)
    }

    /// Returns how many files the program has opened so far, the root among
    /// them. [`FileId`]s count from 0, the root, in the order opened.
    #[must_use]
    pub fn file_count(&self) -> usize {
        self.reader.files().len()
    }

    /// Returns the problems found so far, each in the text it is in: the
    /// reader's, then the runner's. Problems on lines the runner hands over
    /// are reported only before the directive's keyword; the rest of such a
    /// line is the caller's to check.
    #[must_use]
    pub fn diagnostics(&self) -> Vec<(TextId, Diagnostic)> {
        self.reader
            .diagnostics()
            .iter()
            .cloned()
            .chain(self.diagnostics.iter().cloned())
            .collect()
    }

    /// Whether SjASMPlus's `OPT --syntax=w` is on now, making every warning
    /// an error: for the warnings [`take_warnings`](Self::take_warnings)
    /// gives, and any the source's end gives.
    #[must_use]
    pub fn warnings_are_errors(&self) -> bool {
        self.syntax.warnings_as_errors
    }

    /// Takes the warnings SjASMPlus gives for what the runner has read
    /// since they were last taken, each with where it was given; a warning
    /// for the whole source, such as a module left open, has no place. A
    /// named warning that `-ok` after its name in the line's comment
    /// silences is not given.
    pub fn take_warnings(&mut self) -> Vec<(Option<Span>, Warning)> {
        std::mem::take(&mut self.warnings)
    }

    /// Runs lines until one is for the host, and returns it. Returns `None`
    /// once the program has finished.
    pub fn next_line(&mut self, host: &mut dyn Host) -> Option<ActiveLine> {
        loop {
            if let Some(line) = self.queue.pop_front() {
                self.given += 1;
                return Some(line);
            }
            match self.pending.take() {
                Some(Pending::Open(kind, parsed)) => {
                    self.open(kind, &parsed, host);
                    continue;
                }
                Some(Pending::Call(call)) => {
                    self.enter(call, host);
                    continue;
                }
                Some(Pending::Repeat(parsed)) => {
                    self.start_repeat(&parsed, host);
                    continue;
                }
                Some(Pending::Dot(parsed, at, line)) => {
                    self.dot_repeat(&parsed, at, line, host);
                    continue;
                }
                None => {}
            }
            // A line `inject` gave has finished running.
            if let Some(&depth) = self.stops.last()
                && self.frames.len() <= depth
            {
                self.stops.pop();
                self.injection_ended();
                return None;
            }
            if self.too_deep {
                self.abandon(host);
            } else if self.repeated > self.max_repeated {
                self.halt(host);
            } else if self.text_run > self.max_text {
                self.halt_on_text(host);
            }
            // A dot repeater's copies still run after `END`, as
            // `ParseDirective` does not stop for it.
            let stopped = self.ended && !self.has_copies();
            match self.frames.last().map(|frame| &frame.source) {
                None => {
                    self.finish_collecting();
                    self.finish_module();
                    return None;
                }
                Some(Source::File) if stopped => {
                    self.finish_collecting();
                    self.finish_module();
                    return None;
                }
                // `END` stops a repeat, as `dirEDUP` checks `IsRunning`.
                Some(Source::Repeat(_)) if stopped => {
                    self.frames.pop();
                    continue;
                }
                _ => {}
            }
            match self.next_raw() {
                Some(raw) => self.process(raw, host),
                // A line too long ended the run.
                None if self.ended
                    && matches!(
                        self.frames.last().map(|frame| &frame.source),
                        Some(Source::File)
                    ) => {}
                // `dirSTRUCT` stops at the end of what it reads.
                None if self.building.is_some() => self.unfinished_structure(),
                None => self.frame_ended(host),
            }
        }
    }

    /// Reads the next line of the innermost frame, a dot repeater's copy
    /// first, or returns `None` if it has no more.
    fn next_raw(&mut self) -> Option<RawLine> {
        if let Some(copy) = self.next_copy() {
            return Some(copy);
        }
        let frame = self.frames.last_mut()?;
        match &mut frame.source {
            Source::Macro(call) => {
                let body_line = call.macro_.body.get(call.next)?;
                call.next += 1;
                Some(brought_in(body_line, call.site))
            }
            Source::Repeat(repeat) => {
                let body_line = repeat.body.get(repeat.next)?;
                repeat.next += 1;
                self.repeated += 1;
                Some(brought_in(body_line, repeat.site()))
            }
            Source::File => self.next_file_line(),
            Source::Injected(line) => line.take(),
        }
    }

    /// Reads the next segment of the innermost open file as a line, or
    /// returns `None` if it has no more. A line too long is reported, and
    /// stops the run, as SjASMPlus's `ReadBufData` does.
    fn next_file_line(&mut self) -> Option<RawLine> {
        if self.script.is_some() {
            return self.next_script_line();
        }
        let segment = self.reader.next()?;
        let file = usize::try_from(segment.file.get())
            .ok()
            .and_then(|index| self.reader.files().get(index))?;
        let (raw, problem) = line(file, segment.file, &segment);
        let site = Span::new(TextId::File(segment.file), segment.range);
        if let Some(message) = problem {
            self.report(site, message);
            self.ended = true;
            return None;
        }
        let line = self.line_number(segment.file, segment.range.start().to_usize());
        Some(RawLine {
            raw,
            line,
            size_tag: segment.size_tag,
            site,
            copy: false,
        })
    }

    /// The innermost frame has no more lines. Blocks still open in it are
    /// refused, as SjASMPlus's `ReadFile` and `SkipFile` find no `ENDIF`.
    /// A dot repeater's copy may run first, and a repeat may go round again
    /// instead.
    fn frame_ended(&mut self, host: &mut dyn Host) {
        if let Some(frame) = self.frames.last()
            && !matches!(frame.source, Source::Injected(_))
        {
            self.lua_unfinished();
        }
        if self.release_copy() || self.repeat_again(host) {
            return;
        }
        let Some(frame) = self.frames.pop() else {
            return;
        };
        for block in frame.blocks.into_iter().rev() {
            self.report(
                block.site,
                format!("this {} has no ENDIF", block.kind.name()),
            );
        }
        // A macro or included file that leaves `SLDOPT swapon` and
        // `swapoff` unpaired is warned of by name, as `ReadFile` and
        // `CMacroTable::Emit` do; the root file is not.
        let unpaired = frame.swaps != self.swaps;
        match frame.source {
            Source::Macro(call) => {
                if unpaired {
                    self.warn(Some(call.site), Warning::SldSwap(call.name().to_owned()));
                }
                host.leave_macro();
                self.mark_size(SizeMark::Close);
            }
            Source::Repeat(_) | Source::Injected(_) => {}
            Source::File => {
                self.lua = false;
                self.mark_size(SizeMark::Close);
                if unpaired && self.reader.depth() > 0 {
                    let file = self
                        .reader
                        .current()
                        .and_then(|id| usize::try_from(id.get()).ok())
                        .and_then(|index| self.reader.files().get(index))
                        .map(|file| (file.path.clone(), file.included_at));
                    if let Some((path, at)) = file {
                        self.warn(at, Warning::SldSwap(path));
                    }
                }
                if self.reader.leave() {
                    self.set_file_defines(false);
                }
            }
        }
    }

    /// Runs, skips or collects one line.
    fn process(&mut self, raw: RawLine, host: &mut dyn Host) {
        if self.collecting.is_some() {
            self.collect(raw);
            return;
        }
        // `dirSTRUCT` reads its members itself, running nothing.
        if self.building.is_some() {
            self.structure_line(&raw, host);
            return;
        }
        // SjASMPlus parses a copy as it stands, not through `ReadFile`.
        if raw.copy {
            self.run(&raw, host);
            return;
        }
        if self.script.is_some() {
            self.lua_line(&raw);
            return;
        }
        if self.lua {
            let bytes = raw.raw.bytes();
            let start = super::words::skip_blanks(bytes, 0);
            if super::words::word_at(bytes, start, "endlua") {
                self.lua = false;
            }
            return;
        }
        match self.frames.last().and_then(|frame| frame.blocks.last()) {
            Some(block) if !block.active => {
                self.skip(&raw, host);
                return;
            }
            Some(_) => {
                if let Some((word, end)) = conditional::closing_word(raw.raw.bytes()) {
                    self.close(word, &raw, end, host);
                    return;
                }
            }
            None => {}
        }
        // SjASMPlus reads a size tag as a line of its own that does nothing.
        if raw.size_tag {
            let local = raw.raw.bytes().contains(&b'.');
            self.mark_size(if local {
                SizeMark::Local
            } else {
                SizeMark::Main
            });
            return;
        }
        self.run(&raw, host);
    }

    /// Runs a line that is not skipped.
    fn run(&mut self, raw: &RawLine, host: &mut dyn Host) {
        let substituted = self.substitute(&raw.raw, raw.line, host);
        if substituted.text.is_empty() {
            return;
        }
        let line_comment = substituted.line_comment.is_some();
        self.line_comment = substituted.line_comment;
        let text = self.indent_directive(without_gap(substituted.text), raw.site);
        // A copy is only its own text, so it reads no further lines.
        let text = if raw.copy {
            text
        } else {
            self.join_braces(text, host)
        };
        let Some(parsed) = self.parse(text) else {
            return;
        };
        // The parser reads an unknown word as a call, since a macro may come
        // from elsewhere; only a call to a macro defined above is one.
        if let Some(Statement::MacroCall(call)) = parsed.line.statement()
            && let Some(name) = call.name()
            && let Some(macro_) = self.macros.get(name.text()).cloned()
        {
            self.report_parse_problems(&parsed, false);
            let at = name.text_range().end().to_usize();
            self.call(&parsed, name.text().to_owned(), &macro_, at);
            return;
        }
        if let Some(at) = dot::repeater_at(&parsed) {
            // What follows the count is parsed again when it runs.
            self.report_problems_before(&parsed, at);
            if parsed.line.label().is_some() {
                self.hand_over(&parsed, true);
                self.pending = Some(Pending::Dot(parsed, at, raw.line));
            } else {
                self.dot_repeat(&parsed, at, raw.line, host);
            }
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
                | "endm"
                | "dup"
                | "rept"
                | "while"
                | "edup"
                | "endr"
                | "endw"
                | "struct"
                | "opt"
                | "encoding"
                | "defdevice"
        );
        self.report_parse_problems(&parsed, handled);
        if directive == "sldopt" {
            self.count_swaps(&parsed);
        }
        if !handled {
            self.hand_over(&parsed, false);
            if directive == "device" {
                self.device_directive(&parsed, host);
            }
            if directive == "end" {
                self.end();
            }
            return;
        }
        // A label on a `MACRO` line names the macro instead, and is the last
        // label as written.
        if directive == "macro"
            && let Some(name) = parsed.line.label().and_then(|label| label.name())
        {
            self.last_defined = Some(name.text().to_owned());
        }
        if parsed.line.label().is_some() && directive != "macro" {
            self.hand_over(&parsed, true);
        }
        if let Some(kind) = Kind::from_name(directive) {
            if parsed.line.label().is_some() {
                self.pending = Some(Pending::Open(kind, parsed));
            } else {
                self.open(kind, &parsed, host);
            }
            return;
        }
        match directive {
            "dup" | "rept" | "while" => {
                if parsed.line.label().is_some() {
                    self.pending = Some(Pending::Repeat(parsed));
                } else {
                    self.start_repeat(&parsed, host);
                }
            }
            "else" | "elseif" | "endif" => {
                let message = format!(
                    "this {} has no IF before it",
                    directive.to_ascii_uppercase()
                );
                self.report(self.whole(&parsed), message);
                self.break_repeat(&parsed);
            }
            "edup" | "endr" | "endw" => {
                let message = format!(
                    "this {} has no DUP, REPT or WHILE before it",
                    directive.to_ascii_uppercase()
                );
                self.report(self.whole(&parsed), message);
            }
            "endm" => {
                let message = "this ENDM has no MACRO before it".to_owned();
                self.report(self.whole(&parsed), message);
            }
            "define" => self.define(&parsed, line_comment),
            "undefine" => self.undefine(&parsed),
            "defarray" => self.defarray(&parsed),
            "include" => self.include(&parsed, raw.site),
            "macro" => self.define_macro(&parsed, host),
            "struct" => self.start_structure(&parsed, host),
            "opt" => self.opt(&parsed),
            "encoding" => self.encoding(&parsed),
            "defdevice" => self.define_device(&parsed, host),
            "lua" if host.runs_lua() && !self.ended => self.start_lua(parsed, raw),
            "lua" => {
                self.unsupported(&parsed, "Lua is not supported yet");
                // After `END` it reads no lines.
                self.lua = !self.ended;
            }
            "includelua" if host.runs_lua() => self.include_lua(&parsed, raw.site),
            _ => self.unsupported(&parsed, "Lua is not supported yet"),
        }
    }

    /// `text` with a blank before the directive in its column 0, if `OPT
    /// --dirbol` lets one stand there, so that it isn't read as a label.
    /// `END` stays a label, and so does a word with a colon after it.
    fn indent_directive(&self, text: Traced, site: Span) -> Traced {
        let bytes = text.bytes();
        if !self.syntax.directives_first
            || !bytes
                .first()
                .is_some_and(|c| c.is_ascii_alphabetic() || *c == b'.')
        {
            return text;
        }
        let rest = &bytes[1..];
        let end = 1 + rest
            .iter()
            .position(|c| !c.is_ascii_alphanumeric() && *c != b'_')
            .unwrap_or(rest.len());
        let word = text.slice(0, end);
        let name = word.trim_start_matches('.');
        let dots = word.starts_with('.')
            && (rest.first().is_some_and(u8::is_ascii_digit)
                || (name.is_empty() && bytes.get(end) == Some(&b'(')));
        let directive =
            self.profile.grammar.directive(word).is_some() && !name.eq_ignore_ascii_case("end");
        if bytes.get(end) == Some(&b':') || !(dots || directive) {
            return text;
        }
        // A macro of the directive's name isn't looked for here.
        let blank = if self.known.macros.contains(name) {
            " @"
        } else {
            " "
        };
        let mut indented = Traced::default();
        indented.push_made(blank, structures::made_at(site));
        indented.push_range(&text, 0, text.len());
        indented
    }

    /// Joins further segments onto `text` while it is a structure instance
    /// with a `{` still open, as SjASMPlus's `PrepareNonBlankMultiLine`
    /// reads on. Each segment is substituted, and they stay within the
    /// file.
    fn join_braces(&mut self, text: Traced, host: &mut dyn Host) -> Traced {
        if open_braces(&text) == 0 || !self.is_struct_instance(&text) {
            return text;
        }
        self.close_braces(text, host)
    }

    /// Joins further segments onto `text` while a `{` is open.
    fn close_braces(&mut self, mut text: Traced, host: &mut dyn Host) -> Traced {
        while open_braces(&text) > 0 {
            let Some(raw) = self.next_raw() else {
                break;
            };
            let next = self.substitute(&raw.raw, raw.line, host).text;
            let at = Span::new(raw.site.text(), TextRange::empty(raw.site.range().start()));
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

    /// Substitutes `raw` as the line numbered `line_number`, with the
    /// arguments of the innermost macro running, as SjASMPlus keeps them
    /// while any macro runs.
    fn substitute(&mut self, raw: &Traced, line_number: u32, host: &mut dyn Host) -> Substituted {
        // A line a macro brought in is added as an expansion first, so a
        // name substituted in it traces to its place in the body, then to
        // the call.
        let brought_in = (0..raw.len()).any(|i| {
            raw.origin(i)
                .is_some_and(|origin| matches!(origin, Origin::Expanded { .. }))
        });
        let registered = brought_in
            .then(|| raw.registered(&mut self.provenance))
            .flatten();
        let raw = registered.as_ref().unwrap_or(raw);
        let args = self.arguments();
        // A `DEFARRAY` index is an expression the host evaluates.
        self.tell_names(host);
        let profile = self.profile;
        let mut substituter = Substituter {
            provenance: &mut self.provenance,
            defines: &mut self.defines,
            args: args.as_deref(),
            line: line_number,
            whole_names: self.syntax.whole_names,
            comments: &mut self.comments,
            evaluate: |text: &str| macros::array_index(text, profile, host),
        };
        let mut substituted = substituter.substitute(raw);
        // `ReadLine` alone reads a structure's lines, and changes nothing.
        if self.dos && self.building.is_none() && !substituted.text.bytes().is_ascii() {
            substituted.text = substituted.text.to_dos();
        }
        for problem in &substituted.problems {
            self.report_problem(problem);
        }
        substituted
    }

    /// The arguments of the innermost macro running, if any is.
    fn arguments(&self) -> Option<Rc<[(String, Traced)]>> {
        self.frames
            .iter()
            .rev()
            .find_map(|frame| match &frame.source {
                Source::Macro(call) => Some(Rc::clone(&call.args)),
                Source::File | Source::Repeat(_) | Source::Injected(_) => None,
            })
    }

    /// Registers `text` as an expansion and parses it.
    fn parse(&mut self, text: Traced) -> Option<Parsed> {
        self.text_run = self.text_run.saturating_add(text.len());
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
        let directive = keyword.map(|keyword| {
            keyword
                .text()
                .trim_start_matches(['.', '@'])
                .to_ascii_lowercase()
        });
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
        self.report_problems_before(parsed, limit);
        let text = TextId::Expansion(parsed.id);
        if let Some(second) = parsed.line.statements().nth(1) {
            let start = second.syntax().text_range().start();
            let range = TextRange::new(start, parsed.line.syntax().text_range().end())
                .unwrap_or(TextRange::empty(start));
            let message = "unexpected text: SjASMPlus reads no colon here, so this is part \
                           of the statement before it";
            self.report(Span::new(text, range), message.to_owned());
        }
    }

    /// Reports `parsed`'s problems that start before byte `limit`.
    fn report_problems_before(&mut self, parsed: &Parsed, limit: usize) {
        let text = TextId::Expansion(parsed.id);
        for problem in &parsed.problems {
            if problem.range().start().to_usize() < limit
                && !(self.syntax.double_comma && between_commas(&parsed.text, problem))
            {
                self.diagnostics.push((text, problem.clone()));
            }
        }
    }

    /// Queues `parsed` for the host, or only its label, named as
    /// SjASMPlus names it once the label is defined. `MODULE` and
    /// `ENDMODULE` change the module after the line.
    fn hand_over(&mut self, parsed: &Parsed, label_only: bool) {
        // An instance finds its structure before its label is defined, as
        // `ParseLabel` asks `CStructureTable::Emit` first.
        let instance = if label_only {
            None
        } else {
            self.instance_of(&parsed.line)
        };
        // An assignment, and the address after a structure's `=`, are read
        // under the label before the line. Any other value is read under the
        // line's own.
        let assigns = assigns(&parsed.line);
        let placed = instance.is_some()
            && super::structure::instance(parsed.line.syntax())
                .is_some_and(|(_, elements)| super::structure::is_placed(&elements));
        let before = (placed || assigns).then(|| self.last_label.clone());
        if let Some(label) = parsed.line.label()
            && let Some(written) = label.name()
        {
            if names::is_temporary(written.text()) {
                *self.temporary.entry(written.text().to_owned()).or_default() += 1;
            } else {
                let defined = names::labelled(written.text(), label.is_quiet(), &self.naming());
                if !reassigns(&parsed.line) {
                    self.last_defined = Some(defined.name.clone());
                }
                if defined.moves_last {
                    self.last_label = defined.name;
                }
            }
        }
        let line = self.active(parsed, label_only);
        let line = match before {
            Some(last_label) => line.with_naming(Rc::new(Naming {
                last_label,
                ..self.naming()
            })),
            None => line,
        };
        let line = match instance {
            Some(structure) => line.with_structure(super::structure::Use::Instance(structure)),
            None => line,
        };
        self.queue.push_back(line);
        if label_only {
            return;
        }
        match parsed.directive.as_deref() {
            Some("module") => {
                if let Some(name) = names::module_name(&parsed.line) {
                    if !self.module.is_empty() {
                        self.module.push('.');
                    }
                    self.module.push_str(&name);
                    self.last_label = Naming::first_label(&self.module);
                    self.mark_size(SizeMark::Module);
                }
            }
            Some("endmodule" | "endmod") if !self.module.is_empty() => {
                self.mark_size(SizeMark::Close);
                let kept = self.module.rfind('.').unwrap_or(0);
                self.module.truncate(kept);
                self.last_label = Naming::first_label(&self.module);
            }
            _ => {}
        }
    }

    /// What the next line is named by.
    /// Tells `host` the names its next expressions are read under.
    fn tell_names(&self, host: &mut dyn Host) {
        host.names(&Names(Rc::new(self.naming())));
    }

    fn naming(&self) -> Naming {
        Naming {
            module: self.module.clone(),
            last_label: self.last_label.clone(),
            macro_instance: self
                .frames
                .iter()
                .rev()
                .find_map(|frame| frame.instance.clone()),
            temporary: self.temporary.clone(),
        }
    }

    /// The macro call or repeat running the innermost frame's lines.
    fn running(&self) -> Option<Rc<Running>> {
        self.frames.last().and_then(|frame| frame.running.clone())
    }

    /// `parsed` as a line for the host, under what is in force now.
    fn active(&self, parsed: &Parsed, label_only: bool) -> ActiveLine {
        ActiveLine::plain(
            parsed.line.clone(),
            TextId::Expansion(parsed.id),
            TextSize::ZERO,
            label_only,
        )
        .with_running(self.running())
        .with_naming(Rc::new(self.naming()))
        .with_syntax(self.syntax)
        .with_device(self.device.clone(), Rc::clone(&self.defined))
        .with_comment(self.line_comment.clone())
        .with_switches(self.switches)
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

    /// Gives `warning` at `at`, unless `OPT -Wno-` or `-ok` in the line's
    /// comment silences it.
    fn warn(&mut self, at: Option<Span>, warning: Warning) {
        let comment = self.line_comment.as_deref().unwrap_or_default();
        if !self.switches.silence(&warning, comment) {
            self.warnings.push((at, warning));
        }
    }

    /// Warns at `at` of `value` where it must fit in `bits` bits, as
    /// `check8`, `check16` and `check24` do: each takes from minus the
    /// width's size to its largest unsigned number.
    fn warn_truncated(&mut self, at: Span, value: i64, bits: u8) {
        let size = 1i64 << bits;
        if !(-size..size).contains(&value) {
            self.warn(Some(at), Warning::Truncated { value, bits });
        }
    }

    /// Runs a `DEVICE` line, as `dirDEVICE` and `SetDevice` do: the lines
    /// after it are assembled for the device, and the Next turns on its
    /// instructions, which stay on. A device not made yet this pass is made,
    /// warning that a RAMTOP is ignored where the device keeps none; one
    /// made already warns if given a RAMTOP other than its own. Where the
    /// device was set before the pass began, the pass's first `DEVICE` line
    /// does nothing.
    fn device_directive(&mut self, parsed: &Parsed, host: &mut dyn Host) {
        use super::devices::{Named, named};
        self.device_lines += 1;
        if self.device_lines == 1 && self.global_device.is_some() {
            return;
        }
        let bytes = parsed.text.bytes();
        let Some((start, end)) =
            super::words::identifier(bytes, parsed.keyword_end.unwrap_or(bytes.len()))
        else {
            return;
        };
        let written = parsed.text.slice(start, end).to_owned();
        let (device, key) = match named(&written, &self.defined) {
            Named::Device(device, key) => (device, key),
            Named::None => {
                self.device = None;
                self.open = None;
                return;
            }
            Named::Unknown => return,
        };
        let ramtop = match parsed.line.statement() {
            Some(Statement::Directive(directive)) => directive
                .operands()
                .nth(1)
                .and_then(|operand| operand.expr())
                .and_then(|expr| {
                    self.tell_names(host);
                    host.evaluate(&expr).ok()
                })
                .unwrap_or(0),
            _ => 0,
        };
        let site = self.whole(parsed);
        let current = self.device.as_ref().map(|device| &*device.name);
        if current != Some(written.as_str()) {
            // The name is compared as written, and kept in capitals, so one
            // in small letters always makes a device afresh.
            let made = self
                .opened
                .iter()
                .position(|(made, ..)| made.name == written);
            if let Some(found) = made {
                self.device = Some(Rc::clone(&self.opened[found].0));
                self.open = Some(found);
            } else {
                // Only the Spectrums keep a RAMTOP.
                let spectrum = device.is_spectrum();
                if ramtop != 0 && !spectrum {
                    self.warn(Some(site), Warning::NoRamtop);
                }
                let kept = if spectrum {
                    if ramtop == -1 || (0x5D00..=0xFFFF).contains(&ramtop) {
                        ramtop
                    } else {
                        0x5D5B
                    }
                } else {
                    0
                };
                self.opened.push((Rc::clone(&device), key, kept));
                self.device = Some(device);
                self.open = Some(self.opened.len() - 1);
            }
        }
        let kept = self.open_device().map_or(0, |open| open.ramtop);
        if ramtop != 0 && kept != 0 && ramtop != kept {
            self.warn(Some(site), Warning::DevRamtop);
        }
        if self.device.as_ref().is_some_and(|device| device.is_next()) {
            self.turn_on_next();
        }
    }

    /// Notes `mark` after the lines handed over so far.
    fn mark_size(&mut self, mark: SizeMark) {
        self.sizes.push((self.given + self.queue.len(), mark));
    }

    /// Takes the marks that `SIZEOF` counts by, in order, that came before
    /// the line [`next_line`](Self::next_line) gave last; or all of them, if
    /// it gave none.
    pub fn take_size_marks(&mut self, ended: bool) -> Vec<SizeMark> {
        let before = |&(at, _): &(usize, SizeMark)| ended || at < self.given;
        let taken = self.sizes.iter().take_while(|mark| before(mark)).count();
        self.sizes.drain(..taken).map(|(_, mark)| mark).collect()
    }

    /// Which device is open, after the line [`next_line`](Self::next_line)
    /// gave last. A `DEVICE` line may open one made before, whose memory and
    /// pages are as they were left, or make one of the same name afresh.
    #[must_use]
    pub fn open_device(&self) -> Option<OpenDevice> {
        let number = self.open?;
        let &(_, _, ramtop) = self.opened.get(number)?;
        Some(OpenDevice { number, ramtop })
    }

    /// The device to set before the next pass begins, if this pass ran one
    /// `DEVICE` line only: SjASMPlus then assembles the whole of the next
    /// pass for it, the lines above that `DEVICE` included.
    #[must_use]
    pub fn global_device(&self) -> Option<GlobalDevice> {
        (self.device_lines == 1)
            .then(|| self.opened.first())
            .flatten()
            .map(|&(_, device, ramtop)| GlobalDevice { device, ramtop })
    }

    /// The page each slot of the open device starts with, if `DEFDEVICE`
    /// made it. `None` is for no device, or one built in.
    #[must_use]
    pub fn first_pages(&self) -> Option<&[usize]> {
        self.device.as_ref()?.first.as_deref()
    }

    /// Whether `name` is a device `DEVICE` takes now, `NONE` included: for
    /// a host answering a script's `sj.set_device`.
    #[must_use]
    pub fn knows_device(&self, name: &str) -> bool {
        let named = super::devices::named(name, &self.defined);
        !matches!(named, super::devices::Named::Unknown)
    }

    /// The devices `DEFDEVICE` has made. SjASMPlus runs it only in the first
    /// pass, so an assembler hands these to each pass after that.
    #[must_use]
    pub fn defined_devices(&self) -> DefinedDevices {
        DefinedDevices(Rc::clone(&self.defined))
    }

    /// Gives the pass the devices the first one made, before it begins and
    /// before [`set_global_device`](Self::set_global_device). Its own
    /// `DEFDEVICE` lines then do nothing.
    pub fn set_defined_devices(&mut self, devices: DefinedDevices) {
        self.defined = devices.0;
        self.defined_before = true;
    }

    /// Which named warnings are on after the lines so far. SjASMPlus keeps
    /// them from pass to pass, so an assembler hands them to the next.
    #[must_use]
    pub fn warning_switches(&self) -> WarningSwitches {
        self.switches
    }

    /// Starts the pass with the warning switches the last one left.
    pub fn set_warning_switches(&mut self, switches: WarningSwitches) {
        self.switches = switches;
    }

    /// Runs a `DEFDEVICE` line: a name, the size of a slot, how many pages,
    /// and perhaps the page each slot starts with.
    fn define_device(&mut self, parsed: &Parsed, host: &mut dyn Host) {
        if self.defined_before {
            return;
        }
        if let Err(message) = self.defined_device(parsed, host) {
            let site = self.whole(parsed);
            self.report(site, message);
        }
    }

    fn defined_device(&mut self, parsed: &Parsed, host: &mut dyn Host) -> Result<(), String> {
        let syntax = || {
            "[DEFDEVICE] expected syntax is <deviceid>, <slot_size>, <page_count>\
             [, <slot_0_initial_page>[, ...]]"
                .to_owned()
        };
        let bytes = parsed.text.bytes();
        let after = parsed.keyword_end.unwrap_or(bytes.len());
        let (start, end) = super::words::identifier(bytes, after).ok_or_else(syntax)?;
        let name = parsed.text.slice(start, end).to_owned();
        if self
            .defined
            .iter()
            .any(|device| device.name.eq_ignore_ascii_case(&name))
        {
            return Err(format!(
                "[DEFDEVICE] device with such ID is already defined: {name}"
            ));
        }
        let rest = parsed.text.slice(end, bytes.len()).trim().to_owned();
        let rest = rest.strip_prefix(',').ok_or_else(syntax)?;
        // SjASMPlus stops reading at an argument left out, or at anything
        // after a value but a comma.
        let mut values = Vec::new();
        let mut arguments = rest.split(',').map(str::trim).peekable();
        while let Some(text) = arguments.next() {
            if text.is_empty() {
                if arguments.peek().is_none() {
                    return Err(syntax());
                }
                break;
            }
            let read = value_length(text, self.profile);
            values.push(self.evaluate_text(&text[..read], host).unwrap_or(0));
            if read < text.len() {
                break;
            }
        }
        let [slot_size, pages, first @ ..] = values.as_slice() else {
            return Err(syntax());
        };
        let device = super::devices::Device::defined(&name, *slot_size, *pages, first)?;
        Rc::make_mut(&mut self.defined).push(Rc::new(device));
        Ok(())
    }

    /// Sets what `__WARNINGS__` stands for from the next line on. The
    /// assembler keeps the count, as it gives warnings of its own.
    pub fn set_warning_count(&mut self, count: u32) {
        self.defines.define("__WARNINGS__", &count.to_string());
    }

    /// Sets `device` before the pass begins, as the pass before's
    /// [`global_device`](Self::global_device) asks.
    pub fn set_global_device(&mut self, device: GlobalDevice) {
        self.global_device = Some(device);
        let Some(opened) = super::devices::keyed(device.device, &self.defined) else {
            return;
        };
        self.device = Some(Rc::clone(&opened));
        self.opened = vec![(opened, device.device, device.ramtop)];
        self.open = Some(0);
        if self.device.as_ref().is_some_and(|device| device.is_next()) {
            self.turn_on_next();
        }
    }

    /// Turns on the Next's instructions, as `DEVICE ZXSPECTRUMNEXT` and
    /// `OPT --zxnext` do. The profile then reads their words from here on,
    /// and lowering refuses them while an `OPT` has turned them off.
    fn turn_on_next(&mut self) {
        self.syntax.next = true;
        if !self.profile.zxnext() {
            self.profile = self.profile.with_zxnext();
        }
    }

    /// `ENCODING`: whether the lines after it are changed to DOS-866.
    fn encoding(&mut self, parsed: &Parsed) {
        let rest = parsed.text.rest(parsed.keyword_end.unwrap_or(0));
        let message = match file_name(rest) {
            Err(_) => {
                let quote = rest.trim_start().chars().next().unwrap_or(' ');
                let quote = if quote == '<' { '>' } else { quote };
                format!("No closing delimiter: {quote}")
            }
            Ok((name, end)) => {
                let left = rest[end..].trim().to_owned();
                match name.written.as_str() {
                    "dos" | "DOS" => self.dos = true,
                    "win" | "WIN" => self.dos = false,
                    other => {
                        let message = format!(
                            "[ENCODING] Invalid argument (valid values: \"dos\" and \"win\"): {other}"
                        );
                        self.report(self.whole(parsed), message);
                        return;
                    }
                }
                if left.is_empty() {
                    return;
                }
                format!("Unexpected: {left}")
            }
        };
        self.report(self.whole(parsed), message);
    }

    /// Counts `SLDOPT swapon` and `swapoff`, as `dirSLDOPT` does.
    fn count_swaps(&mut self, parsed: &Parsed) {
        let bytes = parsed.text.bytes();
        let at = super::words::skip_blanks(bytes, parsed.keyword_end.unwrap_or(bytes.len()));
        if super::words::word_at(bytes, at, "swapon") {
            self.swaps += 1;
        } else if super::words::word_at(bytes, at, "swapoff") {
            self.swaps -= 1;
        }
    }

    /// Warns of a module still open where the source ends, once, as
    /// SjASMPlus's `Close` does.
    fn finish_module(&mut self) {
        if !self.module.is_empty() {
            let module = std::mem::take(&mut self.module);
            self.warn(None, Warning::EndmoduleMissing(module));
        }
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
    /// and `__BASE_FILE__` too at the `root`, as `OpenFile` does. A file is
    /// named without its folder, as it is unless `--fullpath` asks for more.
    fn set_file_defines(&mut self, root: bool) {
        let Some(file) = self.reader.current() else {
            return;
        };
        let path = usize::try_from(file.get())
            .ok()
            .and_then(|index| self.reader.files().get(index))
            .and_then(|file| file.path.rsplit(['/', '\\']).next())
            .unwrap_or_default()
            .to_owned();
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

    /// The line that byte `at` of `file` is on, counting from 1.
    fn line_number(&mut self, file: FileId, at: usize) -> u32 {
        let starts = self.line_starts.entry(file).or_insert_with(|| {
            let text = usize::try_from(file.get())
                .ok()
                .and_then(|index| self.reader.files().get(index))
                .map(|file| file.text.clone())
                .unwrap_or_default();
            line_starts(&text)
        });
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

impl Defines {
    /// The defines SjASMPlus 1.24.0 starts a pass with: pass `pass`, 1 to
    /// 3, with `errors` and `warnings` counted before it. `__DATE__` and
    /// `__TIME__` are left for the caller, which knows the time.
    #[must_use]
    pub fn predefined(pass: u32, errors: u32, warnings: u32) -> Self {
        predefined(pass, errors, warnings)
    }

    /// Defines `name` as the text `value`, as `-Dname=value` does, replacing
    /// any value it had. Use `1` for `-Dname` alone.
    pub fn define(&mut self, name: &str, value: &str) {
        self.set(name, Value::Text(made(value, nowhere())));
    }
}

/// Whether `line` gives its label a value: `EQU`, `DEFL` or `=`.
fn assigns(line: &Line) -> bool {
    assigned_by(line, &["equ", "defl"])
}

/// Whether `line` is a `DEFL` or `=`, which can give its name another value.
fn reassigns(line: &Line) -> bool {
    assigned_by(line, &["defl"])
}

fn assigned_by(line: &Line, words: &[&str]) -> bool {
    let Some(Statement::Directive(directive)) = line.statement() else {
        return false;
    };
    match directive.keyword() {
        Some(word) => words.contains(
            &word
                .text()
                .trim_start_matches('.')
                .to_ascii_lowercase()
                .as_str(),
        ),
        // `=` is no word, and no other directive has none.
        None => true,
    }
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

/// A line of a macro's or repeat's body, brought in by the call or repeat
/// at `site`.
fn brought_in(body_line: &BodyLine, site: Span) -> RawLine {
    let mut raw = Traced::default();
    raw.push_value(&body_line.raw, site, usize::MAX);
    let at = raw.anchor(0, raw.len()).unwrap_or(site);
    RawLine {
        raw,
        line: body_line.line,
        size_tag: body_line.size_tag,
        site: at,
        copy: false,
    }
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

/// Whether `problem` is the empty operand of a `,,`, which `OPT
/// --syntax=a` makes the separator between repeated instructions.
fn between_commas(text: &Traced, problem: &Diagnostic) -> bool {
    let bytes = text.bytes();
    let start = problem.range().start().to_usize();
    let before = bytes[..start.min(bytes.len())]
        .iter()
        .rev()
        .find(|b| !b.is_ascii_whitespace());
    let after = bytes
        .get(start..)
        .unwrap_or(&[])
        .iter()
        .find(|b| !b.is_ascii_whitespace());
    before == Some(&b',') && after == Some(&b',')
}

#[cfg(test)]
mod tests;
