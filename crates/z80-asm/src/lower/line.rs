//! One line, as the expander hands it over, lowered to IR statements.

use asm198x_ir::{Expr as Ir, Operation};
use lang198x_syntax::{Diagnostic, TextRange};

use super::expr::{self, Known, Problem};
use super::{Cpu, Quirk, directive, instruction};
use crate::ast::{self, Statement, View};
use crate::expand::ActiveLine;
use crate::expand::sjasmplus::structure::Use;
use crate::expand::sjasmplus::{Naming, names};
use crate::kinds;
use crate::profile::Profile;

/// A statement a line lowers to: a label, an operation, or both.
///
/// The label is the name the line defines. With [`Operation::Equ`] or
/// [`Operation::Set`] it takes that value, and otherwise the address of the
/// operation.
#[derive(Clone)]
#[non_exhaustive]
pub struct Item {
    /// The name defined, if any.
    pub label: Option<String>,
    /// What the statement does, if anything.
    pub op: Option<Operation>,
}

/// A lowered line: its statements, in order, and what PasmoNext did with it
/// that another assembler might not.
#[derive(Clone)]
#[non_exhaustive]
pub struct Lowered {
    /// The statements. Most lines make one. A label before `ORG` makes a
    /// second, since it takes the new address.
    pub items: Vec<Item>,
    /// The quirks lowering applied, for a tool that ports the source.
    pub quirks: Vec<Quirk>,
    /// The change the line makes to the scopes names live in, made after
    /// its statements.
    pub scope: Option<Scope>,
    /// A name the line defines that only the assembler can give a value, or
    /// a value it sets for later lines: a structure or one of its fields, or
    /// a name `RB` or `RW` reserves.
    pub definition: Option<Definition>,
    /// What the line asks the assembler to tell whoever runs it.
    pub message: Option<Message>,
    /// The warnings the tool gives for the line that no quirk explains.
    pub warned: Vec<Warning>,
}

/// A warning the profile's tool gives for a line, about how it read the
/// source rather than what it assembled. Each was measured on the tool.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Warning {
    /// An empty string literal, which SjASMPlus warns of, as data or a
    /// value: `db "",1`. The text is the line's code from the literal on,
    /// as SjASMPlus prints it.
    EmptyString(String),
    /// An empty string literal read as a value, which SjASMPlus reads as 0
    /// and warns of beside [`EmptyString`](Self::EmptyString): `dw ""`. The
    /// text is the line's code from the literal on.
    EmptyStringValue(String),
    /// A string literal read as a value with more than four bytes, of which
    /// SjASMPlus keeps the last four: `x equ "abcde"` is `$62636465`.
    TruncatedString {
        /// The value kept, as an unsigned 32-bit number.
        value: u32,
        /// The literal, quotes included.
        literal: String,
    },
    /// An escape SjASMPlus does not know, kept with its backslash:
    /// `db "\q"` is `\` and `q`. The text is the line's code from the
    /// backslash on.
    UnknownEscape(String),
    /// More bytes after a `BLOCK` count than it counts, of which SjASMPlus
    /// keeps that many: `block 2,1,2,3` is `1,2`. The number is the count.
    ShortBlock(usize),
    /// A value too wide for where it goes, of which SjASMPlus keeps the low
    /// bits: `bit 256,e` is `bit 0,e`.
    Truncated {
        /// The value as written, before it was cut down.
        value: i64,
        /// How many bits it was cut to: 8, 16 or 24.
        bits: u8,
    },
    /// A fake instruction, under SjASMPlus's `OPT --syntax=f`: `ld bc,de`.
    /// The text is the instruction as written.
    Fake(String),
    /// SjASMPlus's `SLOT` or `PAGE` with no `DEVICE`, which does nothing.
    /// The text is the directive's name.
    DeviceOnly(String),
    /// An `INCBIN` that asks for no bytes.
    NoData,
    /// `out (c),0`, which a CMOS Z80 runs as `out (c),255`.
    Out0,
    /// SjASMPlus's `?name`, which it reads as `name` and warns will go. The
    /// text is the line's code from the `?` on.
    QuestionName(String),
    /// A number with a decimal part that is not zero, which SjASMPlus
    /// throws away: `1.5` is 1. The text is the line's code from the
    /// number on.
    DecimalPart(String),
    /// A SjASMPlus label named as one of its operator words, such as
    /// `low` or `XOR`. The text is the label's full name.
    OpKeyword(String),
    /// A `\` in a file name, which SjASMPlus turns into `/`. The text is
    /// the name as written.
    Backslash(String),
    /// A labelled instance of a SjASMPlus structure whose definition used
    /// `ALIGN`, at an address that alignment does not divide.
    Misaligned {
        /// The structure's full name.
        name: String,
        /// The largest `ALIGN` its definition used.
        align: i64,
        /// How many bytes short of the next aligned address it is.
        by: i64,
    },
    /// A SjASMPlus structure instance at a designed address, `s = $8000`,
    /// with no label, which makes nothing.
    DesignedWithoutLabel,
}

impl Warning {
    /// SjASMPlus's name for the warning, which it prints in brackets and
    /// which `-ok` after it in the line's comment silences, as in
    /// `out (c),0 ; out0-ok`; `None` for a warning it gives no name.
    #[must_use]
    pub fn id(&self) -> Option<&'static str> {
        match self {
            Self::EmptyString(_) => Some("emptystr"),
            Self::ShortBlock(_) => Some("shortblock"),
            Self::Fake(_) => Some("fake"),
            Self::Out0 => Some("out0"),
            Self::DecimalPart(_) => Some("decimaln"),
            Self::OpKeyword(_) => Some("opkeyword"),
            Self::Backslash(_) => Some("backslash"),
            _ => None,
        }
    }

    /// The warning as the tool words it, without its location.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::EmptyString(rest) => format!("empty string: {rest}"),
            Self::EmptyStringValue(rest) => {
                format!("Empty string literal converted to value 0!: {rest}")
            }
            Self::TruncatedString { value, literal } => {
                format!("String literal truncated to 0x{value:X}: {literal}")
            }
            Self::UnknownEscape(rest) => format!("Unknown escape: {rest}"),
            Self::ShortBlock(count) => format!("init data for block truncated to length: {count}"),
            // SjASMPlus prints both as 32-bit numbers.
            Self::Truncated { value, bits } => {
                let mask = (1u64 << bits) - 1;
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let whole = *value as u32;
                let kept = u64::from(whole) & mask;
                let digits = usize::from(*bits / 4);
                format!("value 0x{whole:X} is truncated to {bits}bit value: 0x{kept:0digits$X}")
            }
            Self::Fake(instruction) => format!("Fake instruction: {instruction}"),
            Self::DeviceOnly(word) => {
                format!("{word} only allowed in real device emulation mode (See DEVICE)")
            }
            Self::NoData => "include data: requested to include no data (length=0)".to_owned(),
            Self::Out0 => {
                "'out (c),0' is unstable, on CMOS based chips it does `out (c),255`".to_owned()
            }
            Self::QuestionName(rest) => {
                format!("?<symbol> operator is deprecated and will be removed in v2.x: {rest}")
            }
            Self::DecimalPart(rest) => format!("decimal part is ignored: {rest}"),
            Self::Misaligned { name, align, by } => format!(
                "Struct {name} did use ALIGN {align} in definition, but here it is misaligned by \
                 {by} bytes"
            ),
            Self::DesignedWithoutLabel => {
                "[STRUCT] designed address without label = no effect".to_owned()
            }
            Self::OpKeyword(name) => format!(
                "Label collides with one of the operator keywords, try capitalizing it or other \
                 name: {name}"
            ),
            Self::Backslash(name) => format!(
                "File name contains \\, use / instead (\\ fails on most of the supported \
                 platforms): {name}"
            ),
        }
    }
}

/// What a `.WARNING` or `MESSAGE` line asks the assembler to say.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Message {
    /// A warning: the text of `.WARNING text` as written, or PasmoNext's
    /// "not a 8080 instruction", which a profile made by
    /// [`with_8080_warnings`](Profile::with_8080_warnings) gives each
    /// instruction the 8080 lacks.
    Warning(String),
    /// `MESSAGE items`: a line made of these pieces, printed on the last
    /// pass only, as PasmoNext prints it.
    Print(Vec<Piece>),
}

/// One item of a `MESSAGE` line.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Piece {
    /// Text printed as it is: a string's contents, or a word or number as
    /// PasmoNext spells it, such as `A` or `000A`.
    Text(String),
    /// A value printed in four hex digits, or in decimal after `%d`: a name,
    /// or `$` or `PC`, the line's address.
    Value {
        /// The value, for the assembler to evaluate on the last pass.
        value: Ir,
        /// Whether `%d` asked for decimal.
        decimal: bool,
    },
}

/// PasmoNext's warning for an instruction the 8080 lacks.
const NOT_8080: &str = "not a 8080 instruction";

impl Lowered {
    /// `items`, and nothing else.
    pub(super) fn of(items: Vec<Item>) -> Self {
        Self {
            items,
            quirks: Vec::new(),
            scope: None,
            definition: None,
            message: None,
            warned: Vec::new(),
        }
    }
}

/// What a structure, `RB`, `RW`, `RSSET`, `STACK`, `SETBANK` or `SAVEBIN`
/// line defines or sets.
///
/// These are PasmoNext additions its manual does not describe; each rule was
/// measured on PasmoNext 0.1.3. The values depend on lines before, which
/// lowering does not keep, so the assembler gives them:
///
/// - between `STRUCT name` and `ENDS`, each field `name.field` is its offset,
///   and at `ENDS`, `name` is the structure's size;
/// - each `RB` or `RW` name is the reserve counter, which then moves on by its
///   size; `RSSET` sets the counter.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Definition {
    /// `STRUCT name`: the lines up to `ENDS` are its fields.
    Struct(String),
    /// A field of the open structure: its own name, without the structure's,
    /// and how many bytes it takes.
    Field {
        /// The field's name, such as `xx` in `xx db 0`.
        name: String,
        /// How many bytes the field takes.
        size: i64,
    },
    /// `ENDS`: the open structure ends.
    EndStruct,
    /// `name RB n` or `name RW n`: `name` is the reserve counter, which moves
    /// on by `size` bytes.
    Reserve {
        /// The name reserved.
        name: String,
        /// How many bytes it reserves: `n` for `RB`, `2n` for `RW`.
        size: i64,
    },
    /// `RSSET n`: the reserve counter is now `n`.
    ReserveFrom(i64),
    /// `STACK n`: where a snapshot's stack starts. It changes no bytes.
    Stack(i64),
    /// `SETBANK address, bank`: from here, the 8K slot holding `address`
    /// holds memory bank `bank`. Each name defined after records the bank of
    /// its value's slot, for `??`. Both values read as PasmoNext reads an
    /// ordinary operand, and may be defined further on.
    Bank {
        /// An address in the slot.
        address: Ir,
        /// The bank the slot holds.
        bank: Ir,
    },
    /// `SAVEBIN "file", start, size`: write `size` bytes of memory from
    /// `start` to `file`, on the last pass, as memory stands at that line.
    SaveBinary {
        /// The file's name, without its quotes.
        file: String,
        /// The first address written.
        start: Ir,
        /// How many bytes are written.
        size: Ir,
    },
}

/// A change to the scopes names live in, from `LOCAL`, `PROC`, `ENDP` or
/// `PUBLIC`.
///
/// Lowering only reports these: the names in a line's statements are left as
/// written. The assembler keeps the scopes, because PasmoNext ties them to
/// its symbols and passes. Every macro call, `REPT` and `IRP` is a scope too;
/// the expander reports those through its host.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Scope {
    /// `LOCAL`: from the next line, these names are local to the innermost
    /// scope. Naming one twice in a scope changes nothing.
    Local(Vec<String>),
    /// `PROC`: a new scope starts.
    Proc,
    /// `ENDP`: the scope `PROC` started ends. It must be the innermost.
    Endp,
    /// `PUBLIC`: these names are listed in the public symbol file. It does
    /// not change what they mean.
    Public(Vec<String>),
}

impl Lowered {
    /// The warnings the line calls for: those its quirks call for, where
    /// what PasmoNext really assembled differs from what the source says,
    /// then those the tool gives for how it read the source.
    pub fn warnings(&self) -> impl Iterator<Item = String> + '_ {
        self.quirks
            .iter()
            .filter_map(Quirk::warning)
            .chain(self.warned.iter().map(Warning::message))
    }
}

/// Lowers `expr`, such as an `IF` condition or a `REPT` count the expander
/// asks about, to an IR expression whose value, kept to 16 bits, is the one
/// PasmoNext gives it. Names stay names; `DEFINED` is answered by `known`.
///
/// # Errors
///
/// A diagnostic, with its range in `expr`'s tree, if PasmoNext rejects the
/// expression.
pub fn expression(
    expr: &ast::Expr,
    profile: &Profile,
    known: &dyn Known,
) -> Result<Ir, Diagnostic> {
    expr::lower(expr, profile, known)
        .map_err(|problem| Diagnostic::new(problem.kind, problem.range, problem.message))
}

/// Lowers `line` as PasmoNext 0.1.3 assembles it for `cpu`.
///
/// `known` answers for the values PasmoNext needs as soon as it reads the
/// line; everything else is left for the back end. `binaries` reads the
/// file an `INCBIN` names.
///
/// # Errors
///
/// A diagnostic, with its range in the line's [text](ActiveLine::text), if
/// PasmoNext rejects the line. Its kind is
/// [`Unsupported`](lang198x_syntax::DiagnosticKind::Unsupported) for a
/// directive PasmoNext accepts that is not lowered yet.
pub fn line(
    line: &ActiveLine,
    profile: &Profile,
    cpu: Cpu,
    known: &dyn Known,
    binaries: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
) -> Result<Lowered, Diagnostic> {
    let syntax = line.line();
    // `DEVICE ZXSPECTRUMNEXT` turns on the Next's instructions.
    let next_profile;
    let (profile, cpu) = if line.syntax().is_some_and(|options| options.next) {
        next_profile = profile.with_zxnext();
        (&next_profile, Cpu::Z80N)
    } else {
        (profile, cpu)
    };
    // SjASMPlus names the line's label and the names it uses under the
    // module, the last label and the macro call its runner says it is in.
    let named = line.naming().map(|naming| Named { known, naming });
    let known: &dyn Known = match &named {
        Some(named) => named,
        None => known,
    };
    let label = syntax
        .label()
        .and_then(|label| label.name())
        .map(|name| profile.grammar.name(name.text()))
        .map(|name| match line.naming() {
            Some(naming) => names::definition(&name, naming).name,
            None => name,
        });
    let only_label = || Lowered {
        items: label
            .iter()
            .map(|name| Item {
                label: Some(name.clone()),
                op: None,
            })
            .collect(),
        quirks: Vec::new(),
        scope: None,
        definition: None,
        message: None,
        warned: Vec::new(),
    };
    // SjASMPlus warns of a label named as an operator word.
    let keyword = |name: Option<&String>| {
        name.filter(|name| profile.is_sjasmplus() && super::sjasmplus::warnings::is_keyword(name))
            .map(|name| Warning::OpKeyword(name.clone()))
    };
    if line.label_only() {
        let mut lowered = only_label();
        lowered.warned.extend(keyword(label.as_ref()));
        return Ok(lowered);
    }
    if line.in_struct() {
        return directive::field(syntax, profile, known)
            .map(|(definition, quirks)| Lowered {
                definition,
                quirks,
                ..Lowered::of(Vec::new())
            })
            .map_err(|problem| at_line(line, problem));
    }
    // A SjASMPlus structure the runner found: its `ENDS`, or an instance.
    let structure = line.structure().map(|used| match used {
        Use::Defined(structure) => Ok(super::sjasmplus::structure::defined(structure)),
        Use::Instance(structure) => {
            super::sjasmplus::structure::instance(syntax, structure, label.clone(), profile, known)
        }
    });
    let lowered = match structure {
        Some(lowered) => lowered,
        None => match syntax.statement() {
            None => Ok(only_label()),
            // SjASMPlus may turn one instruction into several: a fake, or one
            // repeated for each operand. The label takes the first.
            Some(Statement::Instruction(instruction)) if profile.is_sjasmplus() => {
                super::sjasmplus::instruction::lower(
                    &instruction,
                    profile,
                    cpu,
                    known,
                    line.syntax().unwrap_or_default(),
                )
                .map(|(real, warned)| {
                    let items = real
                        .into_iter()
                        .enumerate()
                        .map(|(at, lowered)| Item {
                            label: if at == 0 { label.clone() } else { None },
                            op: Some(lowered.op),
                        })
                        .collect();
                    Lowered {
                        warned,
                        ..Lowered::of(items)
                    }
                })
            }
            Some(Statement::Instruction(instruction)) => {
                instruction::lower(&instruction, profile, cpu, known).map(|lowered| Lowered {
                    quirks: lowered.quirks,
                    message: (profile.warns_8080() && !instruction::is_8080(&lowered.op, cpu))
                        .then(|| Message::Warning(NOT_8080.to_owned())),
                    ..Lowered::of(vec![Item {
                        label: label.clone(),
                        op: Some(lowered.op),
                    }])
                })
            }
            Some(Statement::Directive(d)) if profile.is_sjasmplus() => {
                super::sjasmplus::directive::lower(
                    &d,
                    label.clone(),
                    profile,
                    known,
                    line.naming(),
                    line.device(),
                    binaries,
                )
            }
            Some(Statement::Directive(d)) => {
                directive::lower(&d, label.clone(), profile, known, binaries)
            }
            Some(Statement::MacroCall(call)) => Err(Problem::at(
                &call,
                format!(
                    "unknown instruction `{}`: it is not an instruction or a macro defined above",
                    call.name().map(|t| t.text().to_owned()).unwrap_or_default()
                ),
            )),
        },
    };
    lowered
        .map(|mut lowered| {
            // A name the tool strips other than as its manual says.
            if let Some(ignored) = profile.grammar.name_ignores {
                let differs = syntax
                    .syntax()
                    .descendants()
                    .filter_map(|element| element.into_token())
                    .filter(|token| token.kind() == kinds::IDENT)
                    .any(|token| {
                        let text = token.text();
                        let manual: String = text.chars().filter(|&c| c != ignored).collect();
                        crate::profile::strip(text, ignored) != manual
                    });
                if differs {
                    lowered.quirks.push(Quirk::NameStripped);
                }
            }
            // Text the tool never reads, kept by the parser as `IGNORED`.
            if syntax
                .syntax()
                .children()
                .any(|child| child.kind() == kinds::IGNORED)
            {
                lowered.quirks.push(Quirk::RestIgnored);
            }
            if profile.is_sjasmplus() {
                lowered
                    .warned
                    .extend(super::sjasmplus::warnings::quoted(syntax, profile));
                lowered
                    .warned
                    .extend(super::sjasmplus::warnings::pairs(syntax, profile, known));
                let defined = match line.structure() {
                    Some(Use::Defined(structure)) => Some(&structure.name),
                    _ => label.as_ref(),
                };
                lowered.warned.extend(keyword(defined));
                let comment = line.comment().unwrap_or_default();
                lowered
                    .warned
                    .retain(|warning| !super::sjasmplus::warnings::silenced(warning, comment));
            }
            lowered
        })
        .map_err(|problem| at_line(line, problem))
}

/// `Known` for a line SjASMPlus names: each name resolves as
/// `SearchLabel` finds it, the first of its qualified forms the table holds.
struct Named<'a> {
    known: &'a dyn Known,
    naming: &'a Naming,
}

impl Known for Named<'_> {
    fn defined(&self, name: &str) -> bool {
        self.known.defined(name)
    }

    fn value(&self, name: &str) -> Option<i64> {
        self.known.value(name)
    }

    fn pc(&self) -> Option<i64> {
        self.known.pc()
    }

    fn bank(&self, name: &str) -> Option<i64> {
        self.known.bank(name)
    }

    fn resolve(&self, name: &str) -> String {
        names::resolve(name, self.naming, &|candidate| {
            self.known.defined(candidate)
        })
    }

    fn last_pass(&self) -> bool {
        self.known.last_pass()
    }
}

/// `problem`, found in `line`'s tree, as a diagnostic in the line's text.
fn at_line(line: &ActiveLine, problem: Problem) -> Diagnostic {
    let range = TextRange::at(
        problem
            .range
            .start()
            .checked_add(line.offset())
            .unwrap_or(problem.range.start()),
        problem.range.len(),
    )
    .unwrap_or(problem.range);
    Diagnostic::new(problem.kind, range, problem.message)
}

#[cfg(test)]
mod tests;
