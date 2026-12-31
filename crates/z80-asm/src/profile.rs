//! Dialect profiles.

use std::fmt;

use lang198x_syntax::SyntaxKind;

use crate::kinds;

/// One Z80 assembler dialect, as a particular version of its reference tool
/// accepts it.
///
/// A profile names the exact tool and version it describes, because dialects
/// change between versions and the recorded verdicts come from one version.
/// It also holds, as data, where the dialect sits on each of the details Z80
/// assemblers disagree about, such as how comments start and how numbers are
/// written. The lexer and parser read those details from here.
///
/// ```
/// use lang198x_z80_asm::Profile;
///
/// let profile = Profile::PASMONEXT_0_1_3;
/// assert_eq!(profile.tool(), "PasmoNext");
/// assert_eq!(profile.version(), "0.1.3");
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Profile {
    id: &'static str,
    tool: &'static str,
    version: &'static str,
    pub(crate) lexical: Lexical,
    pub(crate) grammar: Grammar,
    /// Whether an instruction the 8080 lacks gets a warning.
    pub(crate) warns_8080: bool,
}

/// How a dialect splits text into tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Lexical {
    /// What starts a comment that runs to the end of the line.
    pub(crate) comment_markers: &'static [&'static str],
    /// A comment with an opening and a closing marker, such as `/* */`, if
    /// the dialect has one. It may span lines.
    pub(crate) block_comment: Option<BlockComment>,
    /// Whether a lone `\r`, and `\n\r`, end a line, as well as `\n` and
    /// `\r\n`. Otherwise a lone `\r` is whitespace.
    pub(crate) bare_cr_line_endings: bool,
    /// Whether a `\` right before a line ending joins the line to the next.
    /// Outside strings and line comments, the two are whitespace.
    pub(crate) line_continuation: bool,
    /// What ends a string early when its opening quote comes straight after
    /// a letter or digit, as in `db"a:b"`. SjASMPlus's reader does not
    /// protect such a string, so a `:` there splits the line and a `;`
    /// starts a comment. Empty if every string is protected.
    pub(crate) unprotected_string_stops: &'static [&'static str],
    /// What starts a hexadecimal number. The prefix must be followed directly
    /// by a hexadecimal digit, or it is not a number.
    pub(crate) hex_prefixes: &'static [&'static str],
    /// The hexadecimal prefixes that may have [`Self::digit_separator`]
    /// between them and the first digit, such as PasmoNext's `#`, whose
    /// `#$12` is 12h. After any other prefix a digit must come first.
    pub(crate) separated_hex_prefixes: &'static [&'static str],
    /// What always starts a number, digits or not, with the number's base.
    /// The number takes hexadecimal digits, and is invalid without any or
    /// with one outside its base, rather than being something else.
    pub(crate) committed_prefixes: &'static [(&'static str, u32)],
    /// What starts a binary number. The prefix must be followed directly by a
    /// binary digit.
    pub(crate) binary_prefixes: &'static [&'static str],
    /// A prefix that makes a binary number only where an operand belongs,
    /// such as SjASMPlus's `%`. Elsewhere it is an operator, so the lexer
    /// leaves it as one and the parser decides.
    pub(crate) operand_binary_prefix: Option<&'static str>,
    /// What starts a number when a letter or digit follows it, with the
    /// number's base. The number then runs over every letter and digit, and
    /// is invalid if one is outside its base.
    pub(crate) alnum_prefixes: &'static [(&'static str, u32)],
    /// How a number that starts with a digit sets its base. The rules are
    /// tried in order, and the first whose shape fits decides the base,
    /// whether or not the digits then fit it. A run that no rule fits is
    /// decimal.
    pub(crate) digit_led: &'static [DigitLed],
    /// A character that can sit between the digits of a number and is
    /// ignored, if the dialect has one.
    pub(crate) digit_separator: Option<char>,
    /// Characters that separate digits only between two digits of the
    /// number's base, such as `'` in `1'000`. Anywhere else, including
    /// straight after a prefix or before a suffix, they are not allowed.
    pub(crate) between_digit_separators: &'static [char],
    /// The character that, on its own, means the current address.
    pub(crate) current_address: Option<char>,
    /// Characters other than letters that start a name.
    pub(crate) name_start: &'static [char],
    /// Characters that start a name only when a name character follows, and
    /// are operators on their own, such as `?`.
    pub(crate) name_start_before_name: &'static [char],
    /// Characters other than letters and digits that continue a name.
    pub(crate) name_continue: &'static [char],
    /// Operators and punctuation, each with its kind. They are tried in
    /// order, so a longer one must come before any shorter one it starts
    /// with, as `<<` comes before `<`.
    pub(crate) operators: &'static [(&'static str, SyntaxKind)],
    /// Register names that take a prime, as `af'` does. Only these do;
    /// elsewhere an apostrophe starts a string.
    pub(crate) primed_registers: &'static [&'static str],
    /// The operator that pastes two tokens together inside a macro body,
    /// such as `##`. It is tried before any number prefix, so `##FF` is the
    /// operator then `FF`.
    pub(crate) token_paste: Option<&'static str>,
    /// Whether a backslash starts an escape inside double-quoted strings.
    pub(crate) double_quote_escapes: bool,
    /// The largest value a number written with a prefix may have, if there
    /// is a limit. A larger one is out of range.
    pub(crate) prefixed_max: Option<u64>,
    /// The largest value a number that starts with a digit may have, if
    /// there is a limit.
    pub(crate) digit_led_max: Option<u64>,
    /// Whether a number may have a decimal part, which is read and thrown
    /// away, as SjASMPlus's `GetConstant` does: `1.5` is 1. A `.` then a
    /// letter or digit starts it, unless a suffix letter sets the number's
    /// base, as in `12h.5`. Its digits must be in the number's base.
    pub(crate) fraction_ignored: bool,
}

/// A comment's opening and closing markers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct BlockComment {
    pub(crate) open: &'static str,
    pub(crate) close: &'static str,
    /// Whether an opening marker inside the comment opens another level,
    /// which needs its own closing marker.
    pub(crate) nests: bool,
}

/// One way a number that starts with a digit can set its base.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum DigitLed {
    /// The number starts with this text, in either case, such as `0x`.
    Prefix(&'static str, u32),
    /// The number ends with this letter, in either case, such as `h`.
    Suffix(char, u32),
}

/// PasmoNext 0.1.3's operators and punctuation, longest first.
const PASMONEXT_OPERATORS: &[(&str, SyntaxKind)] = &[
    ("<<", kinds::SHL),
    ("<=", kinds::LE),
    (">>", kinds::SHR),
    (">=", kinds::GE),
    ("!=", kinds::NE),
    ("&&", kinds::AMP_AMP),
    ("||", kinds::PIPE_PIPE),
    (",", kinds::COMMA),
    (":", kinds::COLON),
    ("(", kinds::L_PAREN),
    (")", kinds::R_PAREN),
    ("[", kinds::L_BRACK),
    ("]", kinds::R_BRACK),
    ("+", kinds::PLUS),
    ("-", kinds::MINUS),
    ("*", kinds::STAR),
    ("/", kinds::SLASH),
    ("%", kinds::PERCENT),
    ("&", kinds::AMP),
    ("|", kinds::PIPE),
    ("!", kinds::BANG),
    ("~", kinds::TILDE),
    ("?", kinds::QUESTION),
    ("=", kinds::EQ),
    ("<", kinds::LT),
    (">", kinds::GT),
];

/// SjASMPlus 1.24.0's expression levels, measured by evaluating expressions
/// whose result depends on which operator binds tighter. They follow C: from
/// loosest to tightest, `||`; `&&`; `|` and `OR`; `^` and `XOR`; `&` and
/// `AND`; the equalities; the comparisons; `<?` and `>?`, the smaller and the
/// larger; the shifts; `+` and `-`; `*`, `/`, `%` and `MOD`; then the
/// prefixes, which may follow any operator, so `2*-3` is -6.
const SJASMPLUS_LEVELS: &[Level] = &[
    Level::Binary(&[Symbol(kinds::PIPE_PIPE)]),
    Level::Binary(&[Symbol(kinds::AMP_AMP)]),
    Level::Binary(&[Symbol(kinds::PIPE), Word("OR")]),
    Level::Binary(&[Symbol(kinds::CARET), Word("XOR")]),
    Level::Binary(&[Symbol(kinds::AMP), Word("AND")]),
    Level::Binary(&[Symbol(kinds::EQ), Symbol(kinds::EQ_EQ), Symbol(kinds::NE)]),
    Level::Binary(&[
        Symbol(kinds::LT),
        Symbol(kinds::LE),
        Symbol(kinds::GT),
        Symbol(kinds::GE),
    ]),
    Level::Binary(&[Symbol(kinds::LT_QUESTION), Symbol(kinds::GT_QUESTION)]),
    Level::Binary(&[
        Symbol(kinds::SHL),
        Symbol(kinds::SHR),
        Symbol(kinds::SHR_SHR_SHR),
        Word("SHL"),
        Word("SHR"),
    ]),
    Level::Binary(&[Symbol(kinds::PLUS), Symbol(kinds::MINUS)]),
    Level::Binary(&[
        Symbol(kinds::STAR),
        Symbol(kinds::SLASH),
        Symbol(kinds::PERCENT),
        Word("MOD"),
    ]),
    Level::Unary(&[
        Symbol(kinds::MINUS),
        Symbol(kinds::PLUS),
        Symbol(kinds::BANG),
        Symbol(kinds::TILDE),
        Word("NOT"),
        Word("LOW"),
        Word("HIGH"),
        Word("ABS"),
        Word("U16"),
        Word("NOREL"),
        Word("PAIR"),
    ]),
];

/// SjASMPlus 1.24.0's operators and punctuation, longest first.
const SJASMPLUS_OPERATORS: &[(&str, SyntaxKind)] = &[
    (">>>", kinds::SHR_SHR_SHR),
    ("<<", kinds::SHL),
    ("<=", kinds::LE),
    ("<?", kinds::LT_QUESTION),
    (">>", kinds::SHR),
    (">=", kinds::GE),
    (">?", kinds::GT_QUESTION),
    ("!=", kinds::NE),
    ("==", kinds::EQ_EQ),
    ("&&", kinds::AMP_AMP),
    ("||", kinds::PIPE_PIPE),
    (",", kinds::COMMA),
    (":", kinds::COLON),
    ("(", kinds::L_PAREN),
    (")", kinds::R_PAREN),
    ("[", kinds::L_BRACK),
    ("]", kinds::R_BRACK),
    ("{", kinds::L_BRACE),
    ("}", kinds::R_BRACE),
    ("+", kinds::PLUS),
    ("-", kinds::MINUS),
    ("*", kinds::STAR),
    ("/", kinds::SLASH),
    ("%", kinds::PERCENT),
    ("&", kinds::AMP),
    ("|", kinds::PIPE),
    ("^", kinds::CARET),
    ("!", kinds::BANG),
    ("~", kinds::TILDE),
    ("?", kinds::QUESTION),
    ("=", kinds::EQ),
    ("<", kinds::LT),
    (">", kinds::GT),
];

/// SjASMPlus 1.24.0's instructions in its default Z80 mode, from the opcode
/// table `Z80::Init` in its `z80.cpp` fills. `exa`, `exd`, `inf` and `sli`
/// are its own spellings, and `mulub` and `muluw` are the R800's.
const SJASMPLUS_MNEMONICS: &[&str] = &[
    "adc", "add", "and", "bit", "call", "ccf", "cp", "cpd", "cpdr", "cpi", "cpir", "cpl", "daa",
    "dec", "di", "djnz", "ei", "ex", "exa", "exd", "exx", "halt", "im", "in", "inc", "ind", "indr",
    "inf", "ini", "inir", "jp", "jr", "ld", "ldd", "lddr", "ldi", "ldir", "mulub", "muluw", "neg",
    "nop", "or", "otdr", "otir", "out", "outd", "outi", "pop", "push", "res", "ret", "reti",
    "retn", "rl", "rla", "rlc", "rlca", "rld", "rr", "rra", "rrc", "rrca", "rrd", "rst", "sbc",
    "scf", "set", "sla", "sli", "sll", "sra", "srl", "sub", "xor",
];

/// The instructions SjASMPlus 1.24.0 adds for the Z80N with `--zxnext`, from
/// `InitNextExtensions`, including CSpect's `exit`, `break`, `setbrk` and
/// `clrbrk`. Its `ldirscale` is commented out there, so it is not one.
const SJASMPLUS_Z80N_MNEMONICS: &[&str] = &[
    "brlc", "bsla", "bsra", "bsrf", "bsrl", "lddrx", "lddx", "ldirx", "ldix", "ldpirx", "ldws",
    "mirror", "mul", "nextreg", "outinb", "pixelad", "pixeldn", "setae", "swapnib", "test", "exit",
    "break", "setbrk", "clrbrk",
];

/// SjASMPlus 1.24.0's register names, from `GetRegister`: each half of `ix`
/// and `iy` has three spellings, so `ixh`, `xh` and `hx` are one register.
const SJASMPLUS_REGISTERS: &[&str] = &[
    "a", "b", "c", "d", "e", "h", "l", "i", "r", "af", "af'", "bc", "de", "hl", "sp", "ix", "iy",
    "ixh", "ixl", "iyh", "iyl", "xh", "xl", "yh", "yl", "hx", "lx", "hy", "ly",
];

/// SjASMPlus 1.24.0's directives: every name `InsertDirectives` registers,
/// plus `EQU` and `DEFL`, which it reads after a label. Each may also be
/// written with a leading dot. Directives with a syntax of their own, such as
/// `DISPLAY`'s `/D` or `MMU 0 3, 5`, keep their operands as tokens; what each
/// means is settled when preprocessing or lowering implements it.
const SJASMPLUS_DIRECTIVES: &[Directive] = &[
    // An offset, then the bytes after a space: `abyte 4 1,2`.
    directive("ABYTE", Operands::Tokens),
    directive("ABYTEC", Operands::Tokens),
    directive("ABYTEZ", Operands::Tokens),
    directive("ALIGN", Operands::Expressions),
    directive("ASSERT", Operands::Expressions),
    directive("BINARY", Operands::Tokens),
    directive("BLOCK", Operands::Expressions),
    directive("BPLIST", Operands::Tokens),
    directive("BYTE", Operands::Expressions),
    directive("CSPECTMAP", Operands::Tokens),
    directive("D24", Operands::Expressions),
    directive("DB", Operands::Expressions),
    directive("DC", Operands::Expressions),
    directive("DD", Operands::Expressions),
    directive("DEFARRAY", Operands::Tokens),
    directive("DEFB", Operands::Expressions),
    directive("DEFD", Operands::Expressions),
    directive("DEFDEVICE", Operands::Tokens),
    directive("DEFG", Operands::Raw),
    directive("DEFH", Operands::Raw),
    directive("DEFINE", Operands::Tokens),
    directive("DEFM", Operands::Expressions),
    directive("DEFP", Operands::Expressions),
    directive("DEFS", Operands::Expressions),
    directive("DEFW", Operands::Expressions),
    directive("DEPHASE", Operands::Expressions),
    directive("DEVICE", Operands::Expressions),
    directive("DG", Operands::Raw),
    directive("DH", Operands::Raw),
    directive("DISP", Operands::Expressions),
    directive("DISPLAY", Operands::Tokens),
    directive("DM", Operands::Expressions),
    directive("DP", Operands::Expressions),
    directive("DS", Operands::Expressions),
    directive("DUP", Operands::Expressions),
    directive("DW", Operands::Expressions),
    directive("DWORD", Operands::Expressions),
    directive("DZ", Operands::Expressions),
    directive("EDUP", Operands::Expressions),
    directive("ELSE", Operands::Expressions),
    directive("ELSEIF", Operands::Expressions),
    directive("EMPTYTAP", Operands::Tokens),
    directive("EMPTYTRD", Operands::Tokens),
    directive("ENCODING", Operands::Expressions),
    directive("END", Operands::Expressions),
    directive("ENDIF", Operands::Expressions),
    directive("ENDLUA", Operands::Expressions),
    directive("ENDM", Operands::Expressions),
    directive("ENDMOD", Operands::Expressions),
    directive("ENDMODULE", Operands::Expressions),
    directive("ENDR", Operands::Expressions),
    directive("ENDS", Operands::Expressions),
    directive("ENDT", Operands::Expressions),
    directive("ENDW", Operands::Expressions),
    directive("ENT", Operands::Expressions),
    directive("EXPORT", Operands::Expressions),
    directive("FPOS", Operands::Expressions),
    directive("HEX", Operands::Raw),
    directive("HEXEND", Operands::Expressions),
    directive("HEXOUT", Operands::Tokens),
    directive("IF", Operands::Expressions),
    directive("IFDEF", Operands::Expressions),
    directive("IFN", Operands::Expressions),
    directive("IFNDEF", Operands::Expressions),
    directive("IFNUSED", Operands::Expressions),
    directive("IFUSED", Operands::Expressions),
    directive("INCBIN", Operands::Tokens),
    directive("INCHOB", Operands::Tokens),
    directive("INCLUDE", Operands::Include),
    directive("INCLUDELUA", Operands::Include),
    directive("INCTRD", Operands::Tokens),
    directive("INSERT", Operands::Tokens),
    directive("LABELSLIST", Operands::Tokens),
    directive("LUA", Operands::Tokens),
    directive("MACRO", Operands::MacroNameThenParameters),
    directive("MMU", Operands::Tokens),
    directive("MODULE", Operands::Expressions),
    directive("OPT", Operands::Tokens),
    directive("ORG", Operands::Expressions),
    directive("OUTEND", Operands::Expressions),
    directive("OUTPUT", Operands::Tokens),
    directive("PAGE", Operands::Expressions),
    directive("PHASE", Operands::Expressions),
    directive("RELOCATE_END", Operands::Tokens),
    directive("RELOCATE_START", Operands::Tokens),
    directive("RELOCATE_TABLE", Operands::Tokens),
    directive("REPT", Operands::Expressions),
    directive("SAVE3DOS", Operands::Tokens),
    directive("SAVEAMSDOS", Operands::Tokens),
    directive("SAVEBIN", Operands::Tokens),
    directive("SAVECDT", Operands::Tokens),
    directive("SAVECPCSNA", Operands::Tokens),
    directive("SAVECPR", Operands::Tokens),
    directive("SAVEDEV", Operands::Tokens),
    directive("SAVEHEX", Operands::Tokens),
    directive("SAVEHOB", Operands::Tokens),
    directive("SAVENEX", Operands::Tokens),
    directive("SAVESNA", Operands::Tokens),
    directive("SAVETAP", Operands::Tokens),
    directive("SAVETRD", Operands::Tokens),
    directive("SETBP", Operands::Tokens),
    directive("SETBREAKPOINT", Operands::Tokens),
    directive("SHELLEXEC", Operands::Tokens),
    directive("SIZE", Operands::Expressions),
    directive("SLDOPT", Operands::Tokens),
    directive("SLOT", Operands::Expressions),
    directive("STRUCT", Operands::Expressions),
    directive("TAPEND", Operands::Expressions),
    directive("TAPOUT", Operands::Tokens),
    directive("TEXTAREA", Operands::Expressions),
    directive("UNDEFINE", Operands::Expressions),
    directive("UNPHASE", Operands::Expressions),
    directive("WHILE", Operands::Expressions),
    directive("WINEXEC", Operands::Tokens),
    directive("WORD", Operands::Expressions),
    directive("EQU", Operands::Expressions),
    directive("DEFL", Operands::Expressions),
];

/// How a dialect arranges tokens into lines, statements and expressions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Grammar {
    /// Instruction mnemonics, in lower case. Matching ignores case.
    pub(crate) mnemonics: &'static [&'static str],
    /// Directives, in upper case. Matching ignores case.
    pub(crate) directives: &'static [Directive],
    /// Expression operators, from the loosest-binding level to the tightest.
    /// A conditional `? :`, if the dialect has one, sits below them all.
    pub(crate) levels: &'static [Level],
    /// Whether the dialect has `condition ? then : else`.
    pub(crate) conditional: bool,
    /// The word that asks whether a name is defined, such as `DEFINED`.
    pub(crate) defined: Option<&'static str>,
    /// The word that asks whether the rest of the line is empty, such as
    /// `NUL`. It takes everything after it, commas included, up to any
    /// comment.
    pub(crate) nul: Option<&'static str>,
    /// Registers that take a signed displacement inside parentheses, such as
    /// `ix` in `(ix+5)`. Matching ignores case.
    pub(crate) index_registers: &'static [&'static str],
    /// Whether an instruction's indirect operand may be written in square
    /// brackets, `[hl]`, as well as parentheses. Brackets never group an
    /// expression.
    pub(crate) bracket_indirection: bool,
    /// Whether `(` opens an indirection, as well as grouping a value.
    pub(crate) paren_indirection: bool,
    /// Register names, in lower case. They are reserved: none can be a label
    /// or a macro parameter.
    pub(crate) registers: &'static [&'static str],
    /// Condition names, such as `nz`, in lower case. Also reserved.
    pub(crate) conditions: &'static [&'static str],
    /// Words that mean the current address, like `$`, such as `PC`.
    pub(crate) current_address_words: &'static [&'static str],
    /// The word that asks which memory bank a name is in, such as `??`. It
    /// takes one name and is a whole expression on its own.
    pub(crate) getbank: Option<&'static str>,
    /// A character a name may contain that the tool strips, if the dialect
    /// has one, as [`strip`] strips it: `a$b` is `ab`, and `ab$c` is `ac`.
    pub(crate) name_ignores: Option<char>,
    /// Whether names match whatever their case, as with PasmoNext's
    /// `--nocase`. A name then means its upper-case spelling.
    pub(crate) names_ignore_case: bool,
    /// Which spellings of a keyword count: mnemonics, directives, registers,
    /// conditions and word operators.
    pub(crate) keyword_case: KeywordCase,
    /// Whether mnemonics and directives count in any case whatever
    /// `keyword_case` says, as under SjASMPlus's `OPT --syntax=i`.
    pub(crate) mixed_statements: bool,
    /// Whether every directive may also be written with a leading dot, as
    /// `.db` for `db`.
    pub(crate) dotted_directives: bool,
    /// Mnemonics that are instructions only when the target is the Spectrum
    /// Next's Z80N, and otherwise names a macro may take.
    pub(crate) z80n_mnemonics: &'static [&'static str],
    /// Whether the target is the Z80N, so `z80n_mnemonics` are instructions.
    pub(crate) z80n: bool,
    /// How the parser finds a line's label.
    pub(crate) label_rule: LabelRule,
    /// Whether a number in label position is a temporary label.
    pub(crate) temporary_labels: bool,
    /// Whether `:` separates several statements on one line.
    pub(crate) statement_separator: bool,
    /// Directives, in capitals, after whose operands the tool reads nothing
    /// more, so text there is dropped rather than refused.
    pub(crate) rest_ignored_after: &'static [&'static str],
    /// Data directives, in capitals, whose items may be missing as far as
    /// the parser is concerned, as in `db 1,`. Lowering refuses them as data
    /// and counts them in a structure, as the tool does.
    pub(crate) empty_items: &'static [&'static str],
    /// Whether a known macro's name is a call even where it spells an
    /// instruction or directive, with `@` before the word to skip macros.
    pub(crate) macros_before_instructions: bool,
    /// Whether `label = value` defines a label that may be defined again, as
    /// `DEFL` does.
    pub(crate) assignment: bool,
    /// Instructions whose operand may be a temporary label reference without
    /// an underscore, such as `jr 1B`, read before anything else in the
    /// operand. Elsewhere one needs the underscore, as in `1_B`, and `1B` is
    /// a number.
    pub(crate) temporary_label_jumps: &'static [&'static str],
    /// Whether `{address}` and `{b address}` read the device's memory.
    pub(crate) memory_reads: bool,
    /// Whether `$$`, `$$$` and `$$$$`, alone or before a label, ask for a
    /// page or a physical address.
    pub(crate) page_operators: bool,
    /// Whether `?name` means `name`, so a label may share a word operator's
    /// name, as SjASMPlus's deprecated operator does.
    pub(crate) question_names: bool,
    /// Whether a word operator counts only where a blank, a comment or the
    /// line's end follows it, or `(` after a prefix word, as SjASMPlus's
    /// `cmphstr` reads them: `low-5` is the label `low` minus 5. A prefix
    /// word also takes `PAIR(hi,lo)`, `NOREL` before a primary only, and
    /// the `DEFINED` word with its name in parentheses, as in `EXIST(x)`.
    pub(crate) word_operator_breaks: bool,
    /// The directive that defines a structure, if the dialect has instances
    /// of one: a known structure's name, after any macro's, starts an
    /// instance, as in SjASMPlus.
    pub(crate) struct_directive: Option<&'static str>,
}

/// How the parser finds a line's label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum LabelRule {
    /// A line's first word is a label unless it is a keyword or a macro, in
    /// any column, as in PasmoNext.
    ByWord,
    /// A label is whatever starts in column 0, or after a `>` that follows
    /// the indentation, keyword or not; an indented word never is. It may
    /// start with `!`, and end with an offset, `+0` to `+9` or `+*`, before
    /// its colon, as in SjASMPlus.
    Column0,
}

/// Which spellings of a keyword count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum KeywordCase {
    /// Any mix of upper and lower case.
    Any,
    /// All lower case or all upper case. A mixed spelling, such as `Ld`, is
    /// an ordinary name.
    LowerOrUpper,
}

/// A directive and the shape of its operands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Directive {
    pub(crate) name: &'static str,
    pub(crate) operands: Operands,
    /// What the directive does to the flow of lines, if anything.
    pub(crate) role: Role,
}

/// What a directive does to the flow of lines. Preprocessing acts on these;
/// every other directive passes through to lowering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Role {
    /// Nothing: an ordinary directive.
    None,
    /// Starts a conditional block, such as `IF`.
    If,
    /// Switches to the other branch, such as `ELSE`.
    Else,
    /// Ends a conditional block, such as `ENDIF`.
    Endif,
    /// Starts a macro definition, such as `MACRO`.
    Macro,
    /// Ends a macro, repeat or `IRP` block, such as `ENDM`.
    Endm,
    /// Leaves a macro, repeat or `IRP` early, such as `EXITM`.
    Exitm,
    /// Drops a macro's first argument, such as `.SHIFT`.
    Shift,
    /// Repeats a block, such as `REPT`.
    Rept,
    /// Repeats a block once for each value, such as `IRP`.
    Irp,
    /// Ends the program, such as `END`.
    End,
    /// Reads in another file, such as `INCLUDE`.
    Include,
    /// Starts a structure, such as `STRUCT`, whose lines are read as its
    /// fields rather than run.
    Struct,
    /// Ends a structure, such as `ENDS`.
    Ends,
}

/// The shape of a directive's operands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Operands {
    /// Expressions separated by commas, or none.
    Expressions,
    /// A file name, such as `INCLUDE`'s: a string, or the text up to the
    /// next space.
    FileName,
    /// A file whose text is read in at this point, such as `INCLUDE`'s. It is
    /// written like [`Operands::FileName`], but what follows it may use
    /// macros the file defines.
    Include,
    /// Free text to the end of the line, comments included, such as
    /// `.ERROR`'s message.
    Text,
    /// Expressions, where the first names a new macro. The keyword-first
    /// form, `MACRO name, params`.
    MacroHeader,
    /// A quoted file name, then expressions after a comma, such as
    /// `SAVEBIN "out.bin",start,length`.
    FileNameThenExpressions,
    /// Tokens to the end of the line, up to any comment, kept as written
    /// rather than read as expressions, such as `MESSAGE`'s items. Unlike
    /// [`Operands::Text`], they are lexed, so the lexer's problems count.
    Tokens,
    /// Characters to the end of the statement, up to any comment, read as
    /// they are rather than as tokens, such as SjASMPlus's `DG` bit
    /// graphics, `#-#-#-#-`. The lexer's problems there do not count.
    Raw,
    /// A macro's name, if a label does not give it, then its parameters after
    /// a space, separated by commas, as in SjASMPlus's `MACRO name a, b`.
    MacroNameThenParameters,
}

/// One level of expression operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Level {
    /// Operators between two operands, grouped from the left.
    Binary(&'static [Operator]),
    /// Operators before one operand. They can be repeated, as in `- -5`, and
    /// their operand is the next level, so `-1 + 2` can mean `-(1 + 2)`.
    Unary(&'static [Operator]),
}

/// An operator, written as a symbol or as a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Operator {
    /// A symbol token, such as `+`.
    Symbol(SyntaxKind),
    /// A word, matched ignoring case, such as `AND`.
    Word(&'static str),
}

use Operator::{Symbol, Word};

/// PasmoNext 0.1.3's expression levels, measured by evaluating expressions
/// whose result depends on which operator binds tighter. From loosest to
/// tightest: `||`; `&&`; `|`, `OR` and `XOR` together; `&` and `AND`; the
/// prefix operators; comparisons; `+` and `-`; then `*`, `/`, `MOD`, `%` and
/// the shifts together. Two consequences surprise most readers: `1 << 2 + 1`
/// is 5, and `-1 + 2` is `-(1 + 2)`. A prefix operator cannot follow a tighter
/// operator at all, so `2 * -3` is rejected.
const PASMONEXT_LEVELS: &[Level] = &[
    Level::Binary(&[Symbol(kinds::PIPE_PIPE)]),
    Level::Binary(&[Symbol(kinds::AMP_AMP)]),
    Level::Binary(&[Symbol(kinds::PIPE), Word("OR"), Word("XOR")]),
    Level::Binary(&[Symbol(kinds::AMP), Word("AND")]),
    Level::Unary(&[
        Symbol(kinds::MINUS),
        Symbol(kinds::PLUS),
        Symbol(kinds::BANG),
        Symbol(kinds::TILDE),
        Word("NOT"),
        Word("HIGH"),
        Word("LOW"),
    ]),
    Level::Binary(&[
        Symbol(kinds::EQ),
        Symbol(kinds::NE),
        Symbol(kinds::LT),
        Symbol(kinds::GT),
        Symbol(kinds::LE),
        Symbol(kinds::GE),
        Word("EQ"),
        Word("NE"),
        Word("LT"),
        Word("GT"),
        Word("LE"),
        Word("GE"),
    ]),
    Level::Binary(&[Symbol(kinds::PLUS), Symbol(kinds::MINUS)]),
    Level::Binary(&[
        Symbol(kinds::STAR),
        Symbol(kinds::SLASH),
        Symbol(kinds::PERCENT),
        Symbol(kinds::SHL),
        Symbol(kinds::SHR),
        Word("MOD"),
        Word("SHL"),
        Word("SHR"),
    ]),
];

/// The mnemonics PasmoNext 0.1.3 recognises: the Z80's, its undocumented
/// `sll`, and the Spectrum Next's Z80N additions. Which of them a target CPU
/// allows is checked later; the parser needs only to know they are
/// instructions, so that they are never read as labels.
const PASMONEXT_MNEMONICS: &[&str] = &[
    "adc",
    "add",
    "and",
    "bit",
    "call",
    "ccf",
    "cp",
    "cpd",
    "cpdr",
    "cpi",
    "cpir",
    "cpl",
    "daa",
    "dec",
    "di",
    "djnz",
    "ei",
    "ex",
    "exx",
    "halt",
    "im",
    "in",
    "inc",
    "ind",
    "indr",
    "ini",
    "inir",
    "jp",
    "jr",
    "ld",
    "ldd",
    "lddr",
    "ldi",
    "ldir",
    "neg",
    "nop",
    "or",
    "otdr",
    "otir",
    "out",
    "outd",
    "outi",
    "pop",
    "push",
    "res",
    "ret",
    "reti",
    "retn",
    "rl",
    "rla",
    "rlc",
    "rlca",
    "rld",
    "rr",
    "rra",
    "rrc",
    "rrca",
    "rrd",
    "rst",
    "sbc",
    "scf",
    "set",
    "sla",
    "sll",
    "sra",
    "srl",
    "sub",
    "xor", // Z80N.
    "brlc",
    "bsla",
    "bsra",
    "bsrf",
    "bsrl",
    "ldirx",
    "ldix",
    "lddrx",
    "lddx",
    "ldpirx",
    "ldws",
    "mirror",
    "mul",
    "nextreg",
    "outinb",
    "pixelad",
    "pixeldn",
    "setae",
    "swapnib",
    "test",
    "ldirscale",
    "popx",
    // Reserved by PasmoNext's tokenizer, though its encoding is disabled, so
    // using it is an error.
    "fillde",
];

/// PasmoNext 0.1.3's register names. `af'` is one word to the lexer.
const PASMONEXT_REGISTERS: &[&str] = &[
    "a", "af", "af'", "b", "bc", "c", "d", "de", "e", "h", "hl", "l", "sp", "ix", "ixh", "ixl",
    "iy", "iyh", "iyl", "i", "r",
];

const fn directive(name: &'static str, operands: Operands) -> Directive {
    Directive {
        name,
        operands,
        role: Role::None,
    }
}

const fn block(name: &'static str, operands: Operands, role: Role) -> Directive {
    Directive {
        name,
        operands,
        role,
    }
}

/// The directives PasmoNext 0.1.3 recognises. `DM`, `IFDEF`, `DEFINE`,
/// `PHASE`, `DUP` and the dotted spellings of ordinary directives, such as
/// `.ORG`, are not among them. The list, with the mnemonics, registers,
/// conditions and word operators, is checked against the keyword table in
/// PasmoNext's tokenizer.
const PASMONEXT_DIRECTIVES: &[Directive] = &[
    directive("ORG", Operands::Expressions),
    directive("EQU", Operands::Expressions),
    directive("DEFL", Operands::Expressions),
    directive("DEFB", Operands::Expressions),
    directive("DB", Operands::Expressions),
    directive("DEFM", Operands::Expressions),
    directive("DEFW", Operands::Expressions),
    directive("DW", Operands::Expressions),
    directive("DEFS", Operands::Expressions),
    directive("DS", Operands::Expressions),
    directive("ALIGN", Operands::Expressions),
    block("INCLUDE", Operands::Include, Role::Include),
    directive("INCBIN", Operands::FileName),
    block("IF", Operands::Expressions, Role::If),
    block("ELSE", Operands::Expressions, Role::Else),
    block("ENDIF", Operands::Expressions, Role::Endif),
    block("MACRO", Operands::MacroHeader, Role::Macro),
    block("ENDM", Operands::Expressions, Role::Endm),
    block("EXITM", Operands::Expressions, Role::Exitm),
    block(".SHIFT", Operands::Expressions, Role::Shift),
    block("REPT", Operands::Expressions, Role::Rept),
    block("IRP", Operands::Expressions, Role::Irp),
    directive("LOCAL", Operands::Expressions),
    directive("PROC", Operands::Expressions),
    directive("ENDP", Operands::Expressions),
    directive("PUBLIC", Operands::Expressions),
    block("END", Operands::Expressions, Role::End),
    directive(".ERROR", Operands::Text),
    directive(".WARNING", Operands::Text),
    // Spectrum Next additions in PasmoNext.
    directive("RB", Operands::Expressions),
    directive("RW", Operands::Expressions),
    directive("RSSET", Operands::Expressions),
    directive("STACK", Operands::Expressions),
    directive("SETBANK", Operands::Expressions),
    directive("SAVEBIN", Operands::FileNameThenExpressions),
    directive("MESSAGE", Operands::Tokens),
    directive("HEX", Operands::Text),
    block("STRUCT", Operands::Expressions, Role::Struct),
    block("ENDS", Operands::Expressions, Role::Ends),
    // Reserved by PasmoNext's tokenizer but with no handler, so using it is
    // an error.
    directive("FMESSAGE", Operands::Expressions),
];

impl Grammar {
    /// Whether `word` is a spelling of `keyword` that counts: the same
    /// letters in any case, or, if the dialect says so, all in lower or all
    /// in upper case.
    pub(crate) fn spells(&self, keyword: &str, word: &str) -> bool {
        keyword.eq_ignore_ascii_case(word)
            && match self.keyword_case {
                KeywordCase::Any => true,
                KeywordCase::LowerOrUpper => {
                    !word.chars().any(|c| c.is_ascii_lowercase())
                        || !word.chars().any(|c| c.is_ascii_uppercase())
                }
            }
    }

    /// Whether `word` is `keyword`, a mnemonic or directive, in a mixed case
    /// that counts. SjASMPlus reads the words after a label, and those that
    /// end a block it is skipping or keeping, without its `getinstr`, so
    /// they count in one case or the other only.
    fn spells_mixed(&self, keyword: &str, word: &str) -> bool {
        const APART: [&str; 6] = ["EQU", "DEFL", "ELSE", "ELSEIF", "ENDIF", "ENDM"];
        self.mixed_statements && keyword.eq_ignore_ascii_case(word) && !APART.contains(&keyword)
    }

    /// The directive named `word`, in a spelling that counts. Where the
    /// dialect allows it, a leading dot is not part of the name.
    pub(crate) fn directive(&self, word: &str) -> Option<Directive> {
        let name = match word.strip_prefix('.') {
            Some(rest) if self.dotted_directives && !rest.is_empty() => rest,
            _ => word,
        };
        self.directives
            .iter()
            .find(|d| self.spells(d.name, name) || self.spells_mixed(d.name, name))
            .copied()
    }

    /// Whether `word` is an instruction mnemonic, in a spelling that counts,
    /// for the target.
    pub(crate) fn is_mnemonic(&self, word: &str) -> bool {
        let z80n: &[&str] = if self.z80n { self.z80n_mnemonics } else { &[] };
        self.mnemonics
            .iter()
            .chain(z80n)
            .any(|m| self.spells(m, word) || self.spells_mixed(m, word))
    }

    /// Whether `word` starts a statement: a mnemonic or a directive.
    pub(crate) fn is_keyword(&self, word: &str) -> bool {
        self.is_mnemonic(word) || self.directive(word).is_some()
    }

    /// The name `text` means: without the characters names ignore, and in
    /// upper case if names ignore case. Where a name is written, its text
    /// is kept as written; this is what it is matched and defined as.
    pub(crate) fn name(&self, text: &str) -> String {
        let kept = match self.name_ignores {
            Some(c) => strip(text, c),
            None => text.to_owned(),
        };
        if self.names_ignore_case {
            kept.to_ascii_uppercase()
        } else {
            kept
        }
    }

    /// Whether `word` is reserved without starting a statement: a register,
    /// a condition, a word operator or another word the dialect keeps.
    pub(crate) fn is_reserved(&self, word: &str) -> bool {
        let listed = |list: &[&str]| list.iter().any(|w| self.spells(w, word));
        let operators = self.levels.iter().any(|level| {
            let (Level::Binary(ops) | Level::Unary(ops)) = level;
            ops.iter()
                .any(|op| matches!(op, Operator::Word(w) if self.spells(w, word)))
        });
        listed(self.registers)
            || listed(self.conditions)
            || listed(self.current_address_words)
            || operators
            || [self.defined, self.nul, self.getbank]
                .into_iter()
                .flatten()
                .any(|w| self.spells(w, word))
    }

    /// The role of the directive named `word`, or [`Role::None`].
    pub(crate) fn role(&self, word: &str) -> Role {
        self.directive(word).map_or(Role::None, |d| d.role)
    }
}

impl Profile {
    /// PasmoNext 0.1.3, C Kirby's fork of Julian Albo's Pasmo with the ZX
    /// Spectrum Next's extra instructions. The 198x curriculum builds with it,
    /// and Asm198x's `pasmonext` verdicts were recorded with it. It is not
    /// Julian Albo's Pasmo, which Asm198x's `pasmo` names.
    ///
    /// Its lexical details were measured by running PasmoNext 0.1.3, not read
    /// from a manual:
    ///
    /// - `;` and `//` start comments; there are no block comments.
    /// - Hexadecimal is `$FF`, `#FF`, `&FF`, `&HFF`, `0xFF` or `0FFh`. Once
    ///   `&H` is written the token is a number, so `&Hx` is an invalid number
    ///   and `&Hello` is `&He` then `llo`.
    /// - Binary is `%101`, `&X101` or `101b`, octal is `&O17`, `17o` or
    ///   `17q`, and decimal may end in `d`.
    /// - A number written with a prefix above `$FFFF` is out of range, even
    ///   in a line that never runs. One that starts with a digit is not; its
    ///   value keeps its low 16 bits.
    /// - `$` may sit between the digits of any number and is ignored.
    /// - `$` alone is the current address. `%` and `&` alone are operators.
    /// - Only `af'` takes a prime, in any case.
    /// - Double-quoted strings take backslash escapes; single-quoted strings
    ///   double the quote instead.
    pub const PASMONEXT_0_1_3: Self = Self {
        id: "pasmonext-0.1.3",
        tool: "PasmoNext",
        version: "0.1.3",
        lexical: Lexical {
            comment_markers: &[";", "//"],
            block_comment: None,
            bare_cr_line_endings: false,
            line_continuation: false,
            unprotected_string_stops: &[],
            hex_prefixes: &["$", "#", "&"],
            separated_hex_prefixes: &["#"],
            committed_prefixes: &[
                ("&H", 16),
                ("&h", 16),
                ("&O", 8),
                ("&o", 8),
                ("&X", 2),
                ("&x", 2),
            ],
            binary_prefixes: &["%"],
            operand_binary_prefix: None,
            alnum_prefixes: &[],
            digit_led: &[
                DigitLed::Prefix("0x", 16),
                DigitLed::Suffix('h', 16),
                DigitLed::Suffix('b', 2),
                DigitLed::Suffix('o', 8),
                DigitLed::Suffix('q', 8),
                DigitLed::Suffix('d', 10),
            ],
            digit_separator: Some('$'),
            between_digit_separators: &[],
            current_address: Some('$'),
            name_start: &['_', '.', '@'],
            name_start_before_name: &['?'],
            name_continue: &['_', '.', '?', '@', '$'],
            operators: PASMONEXT_OPERATORS,
            primed_registers: &["af"],
            token_paste: Some("##"),
            double_quote_escapes: true,
            prefixed_max: Some(0xFFFF),
            digit_led_max: None,
            fraction_ignored: false,
        },
        grammar: Grammar {
            mnemonics: PASMONEXT_MNEMONICS,
            directives: PASMONEXT_DIRECTIVES,
            levels: PASMONEXT_LEVELS,
            conditional: true,
            defined: Some("DEFINED"),
            nul: Some("NUL"),
            index_registers: &["ix", "iy"],
            bracket_indirection: true,
            paren_indirection: true,
            registers: PASMONEXT_REGISTERS,
            conditions: &["nz", "z", "nc", "c", "po", "pe", "p", "m"],
            current_address_words: &["PC"],
            getbank: Some("??"),
            // The manual: "The '$' are ignored". PasmoNext 0.1.3's
            // `stripdollar` removes the wrong characters, so it reads
            // `ab$c` as `ac`; that is copied.
            name_ignores: Some('$'),
            names_ignore_case: false,
            keyword_case: KeywordCase::Any,
            mixed_statements: false,
            dotted_directives: false,
            // PasmoNext reserves the Z80N mnemonics whatever the target.
            z80n_mnemonics: &[],
            z80n: false,
            label_rule: LabelRule::ByWord,
            temporary_labels: false,
            statement_separator: false,
            // Measured on PasmoNext 0.1.3: `parseORG`, `parseSTACK`,
            // `parseRSSET`, `parseALIGN`, `parseSAVEBIN` and `parseSTRUCT`
            // never call `checkendline`.
            rest_ignored_after: &["ORG", "STACK", "RSSET", "ALIGN", "SAVEBIN", "STRUCT"],
            // `parseSTRUCT` counts `fa db 1,` as two bytes.
            empty_items: &["DB", "DEFB", "DEFM", "DW", "DEFW"],
            macros_before_instructions: false,
            assignment: false,
            temporary_label_jumps: &[],
            memory_reads: false,
            page_operators: false,
            question_names: false,
            word_operator_breaks: false,
            struct_directive: None,
        },
        warns_8080: false,
    };

    /// SjASMPlus 1.24.0, z00m128's Z80 and Z80N assembler. Asm198x's
    /// `sjasmplus` verdicts were recorded with it.
    ///
    /// Lex and parse with it as with any profile, and run a program with
    /// [`crate::expand::sjasmplus::Runner`]: SjASMPlus preprocesses as it
    /// reads, which the PasmoNext [`crate::expand::Expander`] does not, so
    /// the `Expander` refuses this profile. [`crate::format`] and
    /// [`crate::predefine`] refuse it too. The target is a plain Z80, as
    /// Asm198x's `sjasmplus` dialect is; [`Profile::with_zxnext`] makes it
    /// the Z80N.
    ///
    /// ```
    /// use lang198x_z80_asm::{Profile, parse};
    ///
    /// let profile = Profile::SJASMPLUS_1_24_0;
    /// assert_eq!(profile.tool(), "SjASMPlus");
    /// let parse = parse(" ld a,%101 // five\n", profile).expect("parses");
    /// assert!(parse.diagnostics().is_empty());
    /// ```
    ///
    /// The rules were measured by assembling short sources with SjASMPlus
    /// 1.24.0; the measurements are in
    /// `docs/plans/2026-11-30-sjasmplus-lexer.md`:
    ///
    /// - `;` and `//` start line comments. `/* */` comments nest, may span
    ///   lines, and run to the end of the text if left open.
    /// - A lone `\r` and `\n\r` end lines too, and a `\` right before a line
    ///   ending joins the line to the next.
    /// - A quote straight after a letter or digit opens a string that stops
    ///   before any `:`, `;`, `//` or `/*`, which SjASMPlus's reader does not
    ///   protect there.
    /// - Hexadecimal is `$FF`, `#FF`, `0xFF` or `0FFh`; binary is `0b101` or
    ///   `101b`; octal is `0q17`, `17o` or `17q`; decimal may end in `d`.
    ///   After `0x`, a trailing `h` outranks the `0b` and `0q` prefixes.
    /// - `$` and `#` followed by a letter or digit always start a number.
    ///   `$` alone is the current address. `%` is always an operator here:
    ///   whether `%101` is binary depends on what comes before it, which the
    ///   parser decides.
    /// - `'` and `_` separate digits, only between two digits of the base.
    /// - Every number is limited to 32 bits.
    /// - Names continue with `_ . ? ! @ #`, but not `$`.
    /// - Strings are read as PasmoNext's are.
    pub const SJASMPLUS_1_24_0: Self = Self {
        id: "sjasmplus-1.24.0",
        tool: "SjASMPlus",
        version: "1.24.0",
        lexical: Lexical {
            comment_markers: &[";", "//"],
            block_comment: Some(BlockComment {
                open: "/*",
                close: "*/",
                nests: true,
            }),
            bare_cr_line_endings: true,
            line_continuation: true,
            unprotected_string_stops: &[":", ";", "//", "/*"],
            hex_prefixes: &[],
            separated_hex_prefixes: &[],
            committed_prefixes: &[],
            binary_prefixes: &[],
            operand_binary_prefix: Some("%"),
            alnum_prefixes: &[("$", 16), ("#", 16)],
            digit_led: &[
                DigitLed::Prefix("0x", 16),
                DigitLed::Suffix('h', 16),
                DigitLed::Prefix("0b", 2),
                DigitLed::Prefix("0q", 8),
                DigitLed::Suffix('b', 2),
                DigitLed::Suffix('o', 8),
                DigitLed::Suffix('q', 8),
                DigitLed::Suffix('d', 10),
            ],
            digit_separator: None,
            between_digit_separators: &['\'', '_'],
            current_address: Some('$'),
            name_start: &['_', '.', '@'],
            name_start_before_name: &[],
            name_continue: &['_', '.', '?', '!', '@', '#'],
            operators: SJASMPLUS_OPERATORS,
            primed_registers: &["af"],
            token_paste: None,
            double_quote_escapes: true,
            prefixed_max: Some(0xFFFF_FFFF),
            digit_led_max: Some(0xFFFF_FFFF),
            fraction_ignored: true,
        },
        grammar: Grammar {
            mnemonics: SJASMPLUS_MNEMONICS,
            directives: SJASMPLUS_DIRECTIVES,
            levels: SJASMPLUS_LEVELS,
            conditional: false,
            defined: Some("EXIST"),
            nul: None,
            index_registers: &["ix", "iy"],
            bracket_indirection: true,
            paren_indirection: true,
            registers: SJASMPLUS_REGISTERS,
            // `s` is `m` and `ns` is `p`, as `getz80cond_Z80` reads them.
            conditions: &["nz", "z", "nc", "c", "po", "pe", "p", "m", "s", "ns"],
            current_address_words: &[],
            getbank: None,
            name_ignores: None,
            names_ignore_case: false,
            keyword_case: KeywordCase::LowerOrUpper,
            mixed_statements: false,
            dotted_directives: true,
            z80n_mnemonics: SJASMPLUS_Z80N_MNEMONICS,
            z80n: false,
            label_rule: LabelRule::Column0,
            temporary_labels: true,
            statement_separator: true,
            rest_ignored_after: &[],
            empty_items: &[],
            macros_before_instructions: true,
            assignment: true,
            // The instructions that read their operand with `GetAddress`.
            temporary_label_jumps: &["call", "djnz", "jp", "jr"],
            memory_reads: true,
            page_operators: true,
            question_names: true,
            word_operator_breaks: true,
            struct_directive: Some("STRUCT"),
        },
        warns_8080: false,
    };

    /// The same profile targeting the Spectrum Next's Z80N, as SjASMPlus's
    /// `--zxnext` does: the Z80N's instructions become instructions rather
    /// than names a macro may take. PasmoNext reserves them whatever the
    /// target, so this changes nothing there.
    ///
    /// ```
    /// use lang198x_z80_asm::{Profile, parse};
    ///
    /// let profile = Profile::SJASMPLUS_1_24_0.with_zxnext();
    /// assert!(profile.zxnext());
    /// let parse = parse(" swapnib\n", profile).expect("parses");
    /// assert!(parse.diagnostics().is_empty());
    /// ```
    #[must_use]
    pub const fn with_zxnext(mut self) -> Self {
        self.grammar.z80n = true;
        self
    }

    /// Returns whether the profile targets the Z80N, as
    /// [`Profile::with_zxnext`] makes it.
    #[must_use]
    pub const fn zxnext(self) -> bool {
        self.grammar.z80n
    }

    /// Whether this is SjASMPlus's profile, which the SjASMPlus runner runs
    /// rather than the PasmoNext expander.
    pub(crate) fn is_sjasmplus(self) -> bool {
        self.tool == "SjASMPlus"
    }

    /// Returns the profile's identifier, such as `pasmonext-0.1.3`.
    #[must_use]
    pub const fn id(self) -> &'static str {
        self.id
    }

    /// Returns the name of the reference tool, such as `PasmoNext`.
    #[must_use]
    pub const fn tool(self) -> &'static str {
        self.tool
    }

    /// Returns the version of the reference tool this profile describes.
    #[must_use]
    pub const fn version(self) -> &'static str {
        self.version
    }

    /// Returns every instruction the profile's target has, in lower case, for
    /// a tool that suggests them, such as an editor. The Z80N's are among
    /// SjASMPlus's only with [`Profile::with_zxnext`]. PasmoNext reserves them
    /// whatever the target, so its profile always lists them.
    ///
    /// ```
    /// use lang198x_z80_asm::Profile;
    ///
    /// let profile = Profile::SJASMPLUS_1_24_0;
    /// assert!(profile.mnemonics().any(|word| word == "ldir"));
    /// assert!(!profile.mnemonics().any(|word| word == "swapnib"));
    /// assert!(profile.with_zxnext().mnemonics().any(|word| word == "swapnib"));
    /// ```
    pub fn mnemonics(self) -> impl Iterator<Item = &'static str> {
        let z80n: &[&str] = if self.grammar.z80n {
            self.grammar.z80n_mnemonics
        } else {
            &[]
        };
        self.grammar.mnemonics.iter().chain(z80n).copied()
    }

    /// Returns the name of every directive, in upper case.
    ///
    /// ```
    /// use lang198x_z80_asm::Profile;
    ///
    /// assert!(Profile::PASMONEXT_0_1_3.directives().any(|word| word == "INCBIN"));
    /// assert!(!Profile::PASMONEXT_0_1_3.directives().any(|word| word == "SAVETAP"));
    /// assert!(Profile::SJASMPLUS_1_24_0.directives().any(|word| word == "SAVETAP"));
    /// ```
    pub fn directives(self) -> impl Iterator<Item = &'static str> {
        self.grammar.directives.iter().map(|found| found.name)
    }

    /// Returns the name of every register, in lower case.
    ///
    /// ```
    /// use lang198x_z80_asm::Profile;
    ///
    /// assert!(Profile::PASMONEXT_0_1_3.registers().contains(&"ixl"));
    /// ```
    #[must_use]
    pub const fn registers(self) -> &'static [&'static str] {
        self.grammar.registers
    }

    /// Returns the name of every condition, such as `nz`, in lower case. `c`
    /// is a register too.
    ///
    /// ```
    /// use lang198x_z80_asm::Profile;
    ///
    /// assert!(Profile::PASMONEXT_0_1_3.conditions().contains(&"nz"));
    /// ```
    #[must_use]
    pub const fn conditions(self) -> &'static [&'static str] {
        self.grammar.conditions
    }

    /// The same profile, with names that match whatever their case, as
    /// PasmoNext's `--nocase` option makes them. A name then means its
    /// upper-case spelling: `Start` and `START` are one label, and a symbol
    /// list shows `START`.
    ///
    /// ```
    /// use lang198x_z80_asm::Profile;
    ///
    /// let profile = Profile::PASMONEXT_0_1_3.with_names_in_any_case();
    /// assert!(profile.names_in_any_case());
    /// assert!(!Profile::PASMONEXT_0_1_3.names_in_any_case());
    /// ```
    #[must_use]
    pub const fn with_names_in_any_case(mut self) -> Self {
        self.grammar.names_ignore_case = true;
        self
    }

    /// Whether names match whatever their case.
    #[must_use]
    pub const fn names_in_any_case(self) -> bool {
        self.grammar.names_ignore_case
    }

    /// The same profile, where only brackets mark an indirection, as
    /// PasmoNext's `--bracket` option makes it. Parentheses then only group
    /// a value: `ld a,[1234h]` loads from memory and `ld a,(12h)` is
    /// `ld a,12h`, while `ld a,(hl)` is rejected.
    ///
    /// ```
    /// use lang198x_z80_asm::Profile;
    ///
    /// let profile = Profile::PASMONEXT_0_1_3.with_brackets_only();
    /// assert!(profile.brackets_only());
    /// assert!(!Profile::PASMONEXT_0_1_3.brackets_only());
    /// ```
    #[must_use]
    pub const fn with_brackets_only(mut self) -> Self {
        self.grammar.paren_indirection = false;
        self
    }

    /// Whether only brackets mark an indirection.
    #[must_use]
    pub const fn brackets_only(self) -> bool {
        !self.grammar.paren_indirection
    }

    /// The same profile, warning about each instruction the 8080 lacks, as
    /// PasmoNext's `--w8080` option does. These are the Z80's additions: the
    /// `CB`, `DD`, `ED` and `FD` groups, `EX AF,AF'`, `EXX`, `DJNZ` and `JR`,
    /// and the Next's instructions.
    ///
    /// ```
    /// use lang198x_z80_asm::Profile;
    ///
    /// let profile = Profile::PASMONEXT_0_1_3.with_8080_warnings();
    /// assert!(profile.warns_8080());
    /// assert!(!Profile::PASMONEXT_0_1_3.warns_8080());
    /// ```
    #[must_use]
    pub const fn with_8080_warnings(mut self) -> Self {
        self.warns_8080 = true;
        self
    }

    /// Whether each instruction the 8080 lacks gets a warning.
    #[must_use]
    pub const fn warns_8080(self) -> bool {
        self.warns_8080
    }

    /// The name `text` means when written as a name: with the characters
    /// names ignore stripped as the tool strips them, and in upper case if
    /// names match in any case. Lowering gives every name this way; an
    /// assembler that reads a name from the tree itself, such as a line's
    /// label, can use it to agree. PasmoNext 0.1.3 strips the characters
    /// before a `$` with it.
    ///
    /// ```
    /// use lang198x_z80_asm::Profile;
    ///
    /// let profile = Profile::PASMONEXT_0_1_3;
    /// assert_eq!(profile.name("a$b"), "ab");
    /// assert_eq!(profile.name("ab$c"), "ac");
    /// assert_eq!(profile.with_names_in_any_case().name("Start"), "START");
    /// ```
    #[must_use]
    pub fn name(self, text: &str) -> String {
        self.grammar.name(text)
    }
}

impl fmt::Debug for Profile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The identifier says which dialect this is; the lexical tables would
        // only bury it.
        f.debug_tuple("Profile").field(&self.id).finish()
    }
}

/// Whether PasmoNext's `parseADDADCSBCHL` reads `mnemonic` with `dest` first.
pub(crate) fn adds_to_pair(mnemonic: &str, dest: &str) -> bool {
    match mnemonic {
        "ADD" => matches!(dest, "HL" | "IX" | "IY"),
        "ADC" | "SBC" => dest == "HL",
        _ => false,
    }
}

/// `name` with each `ignored` character stripped as PasmoNext 0.1.3's
/// `stripdollar` strips it: `str.erase (1, n)` for the one at `n`, which
/// takes `n` characters from the second on, where the manual means that one
/// character. So `a$b` is `ab`, as meant, but `ab$c` is `ac` and `ab$` is
/// `a`. A name cannot start with the character, where PasmoNext would loop.
pub(crate) fn strip(name: &str, ignored: char) -> String {
    let mut chars: Vec<char> = name.chars().collect();
    while let Some(at) = chars.iter().position(|&c| c == ignored) {
        if at == 0 {
            chars.remove(0);
            continue;
        }
        let end = (1 + at).min(chars.len());
        chars.drain(1..end);
    }
    chars.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasmonext_names_its_tool_and_version() {
        let profile = Profile::PASMONEXT_0_1_3;
        assert_eq!(profile.id(), "pasmonext-0.1.3");
        assert_eq!(profile.tool(), "PasmoNext");
        assert_eq!(profile.version(), "0.1.3");
        assert_eq!(format!("{profile:?}"), "Profile(\"pasmonext-0.1.3\")");
    }

    /// The keyword table in PasmoNext 0.1.3's tokenizer (`token.cpp`, the
    /// `nt` array, entries that are not commented out), at the commit the
    /// Asm198x arbiter pins, 60957e6.
    const PASMONEXT_KEYWORDS: &[&str] = &[
        "MOD",
        "SHL",
        "<<",
        "SHR",
        ">>",
        "NOT",
        "EQ",
        "LT",
        "LE",
        "<=",
        "GT",
        "GE",
        ">=",
        "NE",
        "!=",
        "NUL",
        "DEFINED",
        "HIGH",
        "LOW",
        "&&",
        "||",
        "##",
        "??",
        "ADC",
        "ADD",
        "AND",
        "BIT",
        "CALL",
        "CCF",
        "CP",
        "CPD",
        "CPDR",
        "CPI",
        "CPIR",
        "CPL",
        "DAA",
        "DEC",
        "DI",
        "DJNZ",
        "EI",
        "EX",
        "EXX",
        "FILLDE",
        "HALT",
        "IM",
        "IN",
        "INC",
        "IND",
        "INDR",
        "INI",
        "INIR",
        "JP",
        "JR",
        "LD",
        "LDD",
        "LDDR",
        "LDI",
        "LDIR",
        "LDIX",
        "LDIRX",
        "LDDX",
        "LDDRX",
        "LDIRSCALE",
        "LDPIRX",
        "LDWS",
        "BSLA",
        "BSRA",
        "BSRL",
        "BSRF",
        "BRLC",
        "MIRROR",
        "MUL",
        "NEG",
        "NEXTREG",
        "NOP",
        "OR",
        "OTDR",
        "OTIR",
        "OUT",
        "OUTD",
        "OUTI",
        "OUTINB",
        "PIXELDN",
        "PIXELAD",
        "POP",
        "POPX",
        "PUSH",
        "RES",
        "RET",
        "RETI",
        "RETN",
        "RL",
        "RLA",
        "RLC",
        "RLCA",
        "RLD",
        "RR",
        "RRA",
        "RRC",
        "RRCA",
        "RRD",
        "RST",
        "SBC",
        "SCF",
        "SET",
        "SETAE",
        "SLA",
        "SLL",
        "SRA",
        "SRL",
        "SUB",
        "SWAPNIB",
        "TEST",
        "XOR",
        "A",
        "AF",
        "AF'",
        "B",
        "BC",
        "D",
        "E",
        "DE",
        "H",
        "L",
        "HL",
        "SP",
        "IX",
        "IXH",
        "IXL",
        "IY",
        "IYH",
        "IYL",
        "I",
        "R",
        "NZ",
        "Z",
        "NC",
        "C",
        "PO",
        "PE",
        "P",
        "M",
        "DEFB",
        "DB",
        "RB",
        "RW",
        "DEFM",
        "DEFW",
        "DW",
        "DEFS",
        "DS",
        "EQU",
        "DEFL",
        "ORG",
        "STACK",
        "INCLUDE",
        "INCBIN",
        "SAVEBIN",
        "FMESSAGE",
        "MESSAGE",
        "SETBANK",
        "PC",
        "ALIGN",
        "RSSET",
        "HEX",
        "IF",
        "ELSE",
        "ENDIF",
        "PUBLIC",
        "END",
        "LOCAL",
        "PROC",
        "ENDP",
        "MACRO",
        "ENDM",
        "EXITM",
        "REPT",
        "IRP",
        "STRUCT",
        "ENDS",
        ".ERROR",
        ".WARNING",
        ".SHIFT",
    ];

    #[test]
    fn the_reserved_words_are_exactly_pasmonexts_keywords() {
        use std::collections::BTreeSet;

        let grammar = Profile::PASMONEXT_0_1_3.grammar;
        let mut ours: BTreeSet<String> = BTreeSet::new();
        let mut add = |word: &str| {
            ours.insert(word.to_ascii_uppercase());
        };
        grammar.mnemonics.iter().for_each(|w| add(w));
        grammar.directives.iter().for_each(|d| add(d.name));
        grammar.registers.iter().for_each(|w| add(w));
        grammar.conditions.iter().for_each(|w| add(w));
        grammar.current_address_words.iter().for_each(|w| add(w));
        [grammar.defined, grammar.nul, grammar.getbank]
            .into_iter()
            .flatten()
            .for_each(&mut add);
        Profile::PASMONEXT_0_1_3
            .lexical
            .token_paste
            .into_iter()
            .for_each(&mut add);
        for level in grammar.levels {
            let (Level::Binary(ops) | Level::Unary(ops)) = level;
            for op in *ops {
                match op {
                    Operator::Word(w) => add(w),
                    Operator::Symbol(kind) => {
                        if let Some(text) = symbol_text(*kind) {
                            add(text);
                        }
                    }
                }
            }
        }
        let theirs: BTreeSet<String> = PASMONEXT_KEYWORDS.iter().map(|w| (*w).to_owned()).collect();
        // Single-character operators are tokens, not keywords, in PasmoNext.
        let ours: BTreeSet<String> = ours
            .into_iter()
            .filter(|w| w.chars().count() > 1 || w.chars().all(|c| c.is_ascii_alphabetic()))
            .collect();
        let missing: Vec<_> = theirs.difference(&ours).collect();
        let extra: Vec<_> = ours.difference(&theirs).collect();
        assert!(
            missing.is_empty() && extra.is_empty(),
            "missing {missing:?}, extra {extra:?}"
        );
    }

    /// The text of a symbol operator, for comparing with the keyword table.
    fn symbol_text(kind: lang198x_syntax::SyntaxKind) -> Option<&'static str> {
        Some(match kind {
            kinds::SHL => "<<",
            kinds::SHR => ">>",
            kinds::LE => "<=",
            kinds::GE => ">=",
            kinds::NE => "!=",
            kinds::AMP_AMP => "&&",
            kinds::PIPE_PIPE => "||",
            _ => return None,
        })
    }

    #[test]
    fn no_prefix_is_hidden_by_a_shorter_one_before_it() {
        for profile in [Profile::PASMONEXT_0_1_3, Profile::SJASMPLUS_1_24_0] {
            let lexical = profile.lexical;
            let first = |pairs: &[(&'static str, u32)]| -> Vec<&'static str> {
                pairs.iter().map(|&(p, _)| p).collect()
            };
            let committed = first(lexical.committed_prefixes);
            let alnum = first(lexical.alnum_prefixes);
            let operators: Vec<&'static str> =
                lexical.operators.iter().map(|&(op, _)| op).collect();
            for prefixes in [
                lexical.hex_prefixes,
                &committed,
                &alnum,
                lexical.comment_markers,
                &operators,
            ] {
                assert!(shadowed(prefixes).is_none(), "{:?}", shadowed(prefixes));
            }
        }
        // The check itself must be able to fail.
        assert_eq!(shadowed(&["&", "&H"]), Some(("&", "&H")));
    }

    /// The first prefix that an earlier, shorter one would hide.
    fn shadowed(prefixes: &[&'static str]) -> Option<(&'static str, &'static str)> {
        prefixes.iter().enumerate().find_map(|(i, &later)| {
            prefixes[..i]
                .iter()
                .find(|&&earlier| later.len() > earlier.len() && later.starts_with(earlier))
                .map(|&earlier| (earlier, later))
        })
    }

    #[test]
    fn a_dollar_in_a_name_is_stripped_as_pasmonext_strips_it() {
        // Measured on PasmoNext 0.1.3: `ab$c: nop` is found as `ac`, and
        // `ab$: nop` as `a`; `a$b` is `ab`, as the manual means.
        assert_eq!(strip("ab$c", '$'), "ac");
        assert_eq!(strip("ab$", '$'), "a");
        assert_eq!(strip("a$b", '$'), "ab");
        assert_eq!(strip("abc$$d", '$'), "ad");
        assert_eq!(strip("abc", '$'), "abc");
    }
}
