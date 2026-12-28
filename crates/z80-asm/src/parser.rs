//! Building a syntax tree from tokens.
//!
//! The parser reads the lexer's tokens line by line. Each line becomes a
//! `LINE` node holding an optional `LABEL`, then one statement: an
//! `INSTRUCTION`, a `DIRECTIVE` or a `MACRO_CALL`, with its operands. Every
//! token, including whitespace and comments, lands in the tree, so the tree
//! gives back the source exactly.
//!
//! Where a line does not fit the dialect, the parser records a diagnostic,
//! wraps what it could not read in an `ERROR` node, and carries on with the
//! next line.
//!
//! The rules come from the profile and were measured by running the
//! reference tool. For PasmoNext 0.1.3:
//!
//! - A line's first word is a label unless it is a mnemonic, a directive or a
//!   macro. The column does not matter, and the colon is optional.
//! - An instruction operand that starts with `(` is an indirection, such as a
//!   memory address, and must end at its `)`: `ld a,(2)*3` is rejected. In a
//!   directive, parentheses only group, so `db (2)*3` is 6.
//! - In `(ix+d)` the sign applies to the whole displacement: `(ix-1+3)` is
//!   `(ix-4)`.
//! - The message after `.ERROR` or `.WARNING` is raw text to the end of the
//!   line, comments included. An unquoted file name runs to the next space.
//!   The lexer's complaints inside either do not count.
//! - Macro arguments are text, split at every comma outside a string.
//!
//! A file parsed on its own cannot know the macros its includes define. A
//! line such as `border white` might be the label `border` then a call to
//! `white`, or a call to an included macro `border`. Before any `INCLUDE`,
//! PasmoNext's single pass makes it a label. After one, the parser still reads
//! it as a label, but reports an *unknown* diagnostic, because the file alone
//! cannot decide. [`parse_with_macros`] takes the names a caller already
//! knows, so a reading of the whole program has no such lines.
//!
//! The parser checks every line. PasmoNext does not check the syntax of lines
//! after `END`, inside a false `IF` or inside a macro body, though it still
//! lexes them; deciding which lines count is the job of preprocessing.

use std::collections::HashSet;
use std::fmt;

use lang198x_syntax::{
    BuildError, Diagnostic, DiagnosticKind, DiagnosticOutsideText, Parse, SyntaxKind, SyntaxTree,
    TextRange, TextSize, TreeBuilder,
};

use crate::profile::{Directive, LabelRule, Level, Operands, Operator, adds_to_pair};
use crate::{Profile, kinds, lex};

/// How deeply expressions may nest before the rest of the line is skipped.
/// The limit keeps the parser's recursion well inside a thread's stack.
const MAX_DEPTH: usize = 128;

/// Why [`parse`] could not produce a tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ParseError {
    /// The tree could not be built. The text is longer than 4 GiB, or the
    /// tree would need more than about four billion nodes and tokens.
    Build(BuildError),
    /// A diagnostic did not fit the text. This is a bug in this crate.
    Diagnostic(DiagnosticOutsideText),
    /// What was asked does not support the profile yet, or the profile's
    /// programs run another way: SjASMPlus's with
    /// [`crate::expand::sjasmplus::Runner`], and PasmoNext's with
    /// [`crate::expand::Expander`].
    Unsupported {
        /// The profile's tool, as [`Profile::tool`] gives it.
        tool: &'static str,
        /// The tool's version, as [`Profile::version`] gives it.
        version: &'static str,
    },
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Build(error) => write!(f, "the syntax tree could not be built: {error}"),
            Self::Diagnostic(error) => write!(f, "a diagnostic did not fit the text: {error:?}"),
            Self::Unsupported { tool, version } => {
                write!(f, "{tool} {version} is not supported here")
            }
        }
    }
}

impl std::error::Error for ParseError {}

impl ParseError {
    /// The error for something that does not support `profile`.
    pub(crate) fn unsupported(profile: Profile) -> Self {
        Self::Unsupported {
            tool: profile.tool(),
            version: profile.version(),
        }
    }
}

/// Parses `text` as source for `profile`'s dialect.
///
/// ```
/// use lang198x_z80_asm::{Profile, kinds, parse};
///
/// let parse = parse("start: ld a,1+2*3 ; seven\n", Profile::PASMONEXT_0_1_3)?;
/// assert!(parse.diagnostics().is_empty());
/// let line = parse.tree().root().children().next().and_then(|c| c.into_node());
/// assert_eq!(line.map(|l| l.kind()), Some(kinds::LINE));
/// # Ok::<(), lang198x_z80_asm::ParseError>(())
/// ```
///
/// Broken source still parses: the problems are in the diagnostics. A macro
/// is known by name once this file has defined it. A call to a macro defined
/// elsewhere is read as a call when what follows its name could not start a
/// statement, and otherwise as a label.
///
/// # Errors
///
/// Fails only when no tree can be built at all, which needs text longer than
/// 4 GiB.
pub fn parse(text: &str, profile: Profile) -> Result<Parse, ParseError> {
    parse_with_macros(text, profile, std::iter::empty::<String>())
}

/// Parses `text` like [`parse`], knowing that `macros` are already defined.
///
/// Use this for text that follows macro definitions elsewhere: a file read in
/// by `INCLUDE`, or a macro body being expanded. Names are case-sensitive, as
/// in PasmoNext.
///
/// ```
/// use lang198x_z80_asm::ast::{SourceFile, Statement, View};
/// use lang198x_z80_asm::{Profile, parse_with_macros};
///
/// let parse = parse_with_macros("border white\n", Profile::PASMONEXT_0_1_3, ["border"])?;
/// let file = SourceFile::cast(parse.tree().root()).expect("a source file");
/// let line = file.lines().next().expect("one line");
/// assert!(line.label().is_none());
/// assert!(matches!(line.statement(), Some(Statement::MacroCall(_))));
/// # Ok::<(), lang198x_z80_asm::ParseError>(())
/// ```
///
/// # Errors
///
/// As for [`parse`].
pub fn parse_with_macros<I, S>(text: &str, profile: Profile, macros: I) -> Result<Parse, ParseError>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let SplitParse {
        tree,
        lexical,
        syntax,
    } = parse_split(text, profile, macros).map_err(ParseError::Build)?;
    let mut diagnostics = lexical;
    diagnostics.extend(syntax);
    diagnostics.sort_by_key(|d| (d.range().start(), d.range().end()));
    Parse::new(tree, diagnostics).map_err(ParseError::Diagnostic)
}

/// A tree with the lexer's diagnostics kept apart from the parser's, each
/// list in source order.
pub(crate) struct SplitParse {
    pub(crate) tree: SyntaxTree,
    /// The lexer's problems, leaving out those inside raw text.
    pub(crate) lexical: Vec<Diagnostic>,
    /// The parser's problems.
    pub(crate) syntax: Vec<Diagnostic>,
}

/// Parses `text` like [`parse_with_macros`], but keeps the lexer's
/// diagnostics apart from the parser's. The expander needs to tell them apart,
/// and lexing the text a second time to find out costs as much as the parse.
pub(crate) fn parse_split<I, S>(
    text: &str,
    profile: Profile,
    macros: I,
) -> Result<SplitParse, BuildError>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let mut known = Known {
        macros: macros.into_iter().map(Into::into).collect(),
        structs: HashSet::new(),
    };
    parse_known(text, profile, &mut known)
}

/// The macro and structure names a text may use without defining them. A
/// SjASMPlus run parses one segment at a time, so it carries these from
/// segment to segment.
#[derive(Debug, Clone, Default)]
pub(crate) struct Known {
    pub(crate) macros: HashSet<String>,
    pub(crate) structs: HashSet<String>,
}

/// Parses `text` knowing the names in `known`, and adds to `known` the
/// macros and structures `text` defines.
pub(crate) fn parse_known(
    text: &str,
    profile: Profile,
    known: &mut Known,
) -> Result<SplitParse, BuildError> {
    let lexed = lex(text, profile);
    let mut starts = Vec::with_capacity(lexed.tokens().len() + 1);
    let mut offset = 0;
    for token in lexed.tokens() {
        starts.push(offset);
        offset += token.len().to_usize();
    }
    starts.push(offset);
    let mut parser = Parser {
        text,
        kinds: lexed.tokens().iter().map(|t| t.kind()).collect(),
        starts,
        pos: 0,
        depth: 0,
        builder: TreeBuilder::new(text),
        diagnostics: Vec::new(),
        raw: Vec::new(),
        profile,
        macros: std::mem::take(&mut known.macros),
        after_include: false,
        jump: false,
        structs: std::mem::take(&mut known.structs),
        keyword: None,
    };
    parser.source_file();
    let Parser {
        builder,
        diagnostics: mut syntax,
        raw,
        macros,
        structs,
        ..
    } = parser;
    known.macros = macros;
    known.structs = structs;
    let tree = builder.finish()?;
    // Raw text is read as characters, not tokens, so the lexer's complaints
    // about it do not count.
    let mut lexical: Vec<Diagnostic> = lexed
        .diagnostics()
        .iter()
        .filter(|d| !raw.iter().any(|r| r.contains_range(d.range())))
        .cloned()
        .collect();
    lexical.sort_by_key(|d| (d.range().start(), d.range().end()));
    syntax.sort_by_key(|d| (d.range().start(), d.range().end()));
    Ok(SplitParse {
        tree,
        lexical,
        syntax,
    })
}

struct Parser<'t> {
    text: &'t str,
    kinds: Vec<SyntaxKind>,
    /// The byte offset of each token, then the end of the text.
    starts: Vec<usize>,
    /// The next token to add to the tree.
    pos: usize,
    /// How deeply the current expression nests.
    depth: usize,
    builder: TreeBuilder<'t>,
    diagnostics: Vec<Diagnostic>,
    /// Where raw text and unquoted file names are.
    raw: Vec<TextRange>,
    profile: Profile,
    /// Macro names known so far: given by the caller, or defined above in
    /// this file. Names are case-sensitive.
    macros: HashSet<String>,
    /// Whether an `INCLUDE` has been read, so a macro might be defined that
    /// this text cannot see.
    after_include: bool,
    /// Whether the instruction being read takes a temporary label without an
    /// underscore as its whole operand, as `jr 1B` does.
    jump: bool,
    /// Structure names defined above in this text. Names are case-sensitive.
    structs: HashSet<String>,
    /// The word that starts the statement being read, in capitals.
    keyword: Option<String>,
}

impl Parser<'_> {
    fn source_file(&mut self) {
        self.builder.start_node(kinds::SOURCE_FILE);
        while self.pos < self.kinds.len() {
            self.line();
        }
        self.builder.finish_node();
    }

    fn line(&mut self) {
        self.builder.start_node(kinds::LINE);
        let label = if self.profile.grammar.label_rule == LabelRule::Column0 {
            self.column_0_label()
        } else {
            self.trivia();
            self.label()
        };
        if self.profile.grammar.statement_separator {
            self.statements(label.as_deref());
        } else {
            self.keyword = None;
            if !self.at_line_end() {
                self.statement(label.as_deref());
            }
            let ignored = self
                .keyword
                .as_deref()
                .is_some_and(|keyword| self.profile.grammar.rest_ignored_after.contains(&keyword));
            if !self.at_line_end() {
                if ignored {
                    self.ignored_to_line_end();
                } else {
                    self.error_to_line_end("expected `,` or the end of the line");
                }
            }
        }
        self.trivia();
        if self.current() == Some(SyntaxKind::COMMENT) {
            self.bump();
        }
        if self.current() == Some(SyntaxKind::NEWLINE) {
            self.bump();
        }
        self.builder.finish_node();
    }

    /// A label in column 0, or after a `>` that follows the indentation, and
    /// its name. Any word or, where temporary labels are allowed, number
    /// there is a label, keyword or not. It may start with `!`, and end with
    /// an offset, `+0` to `+9` or `+*`, before its colon. A colon counts as
    /// the label's only straight after it; one after a space separates
    /// statements.
    fn column_0_label(&mut self) -> Option<String> {
        // SjASMPlus joins continued lines before it looks for a label, so
        // continuations may come anywhere before the name. Only spaces and
        // tabs may come before a `>`.
        let lead = self.after_continuations(self.pos);
        let gt = (lead == self.pos)
            .then(|| match self.current() {
                Some(kinds::GT) => Some(self.pos),
                Some(SyntaxKind::WHITESPACE) => {
                    (self.kinds.get(self.pos + 1) == Some(&kinds::GT)).then_some(self.pos + 1)
                }
                _ => None,
            })
            .flatten();
        let start = gt.map_or(lead, |gt| self.after_continuations(gt + 1));
        let bang = self.kinds.get(start) == Some(&kinds::BANG);
        let name = if bang {
            self.after_continuations(start + 1)
        } else {
            start
        };
        let named = match self.kinds.get(name) {
            Some(&kinds::IDENT) => true,
            Some(&kinds::NUMBER) => self.profile.grammar.temporary_labels && !bang,
            _ => false,
        };
        if !named {
            return None;
        }
        self.trivia();
        self.builder.start_node(kinds::LABEL);
        if gt.is_some() {
            self.bump();
            self.trivia();
        }
        if bang {
            self.bump();
            self.trivia();
        }
        let word = self.text_at(self.pos).to_owned();
        if self.current() == Some(kinds::NUMBER) && !word.chars().all(|c| c.is_ascii_digit()) {
            let start = self.offset(self.pos);
            self.report(
                start,
                start + word.len(),
                format!("`{word}` is not a temporary label: those are only digits"),
            );
        }
        self.bump();
        let offset = self.current() == Some(kinds::PLUS)
            && match self.kinds.get(self.pos + 1) {
                Some(&kinds::STAR) => true,
                Some(&kinds::NUMBER) => self.text_at(self.pos + 1).len() == 1,
                _ => false,
            };
        if offset {
            self.bump();
            self.bump();
        }
        if self.current() == Some(kinds::COLON) {
            self.bump();
        }
        self.builder.finish_node();
        Some(word)
    }

    /// The statements of a line, separated by colons. Any of them may be
    /// empty. Only the first takes the line's label, as the name of a macro
    /// it defines.
    fn statements(&mut self, label: Option<&str>) {
        let mut first = true;
        loop {
            if self.next_kind() == Some(kinds::COLON) {
                self.bump_next();
                continue;
            }
            if self.at_line_end() {
                break;
            }
            self.statement(label.filter(|_| first));
            first = false;
            if !self.at_line_end() {
                self.error_to_line_end("expected `,`, `:` or the end of the line");
            }
        }
    }

    /// A label, if the line starts with one, and its name.
    fn label(&mut self) -> Option<String> {
        if self.current() != Some(kinds::IDENT) {
            return None;
        }
        let word = self.text_at(self.pos).to_owned();
        let colon = self.peek_nth(1) == Some(kinds::COLON);
        // A reserved word, instruction or directive is never a label, even
        // with a colon: PasmoNext reads it as the statement, so it rejects
        // `pc:` and `a: nop`, and `halt:` and `org:` at the colon. A macro's
        // name with a colon is a label.
        if self.is_reserved(&word)
            || self.is_keyword(&word)
            || (!colon && self.starts_macro_call(&word))
        {
            return None;
        }
        if !colon && self.after_include && self.could_be_hidden_call() {
            let start = self.offset(self.pos);
            let message = format!(
                "`{word}` is read as a label, but if an included file defines it as a macro, \
                 this line calls it"
            );
            let range = self.range(start, start + word.len());
            self.diagnostics
                .push(Diagnostic::new(DiagnosticKind::Unknown, range, message));
        }
        self.builder.start_node(kinds::LABEL);
        self.bump();
        if colon {
            self.bump_next();
        }
        self.builder.finish_node();
        Some(word)
    }

    /// Whether the line, whose first word is an unknown name without a colon,
    /// would read differently if that name were a macro: it is alone, or
    /// followed by another name that is not an instruction, directive or
    /// known macro.
    fn could_be_hidden_call(&self) -> bool {
        match self.peek_nth(1) {
            None | Some(SyntaxKind::COMMENT | SyntaxKind::NEWLINE) => true,
            Some(kinds::IDENT) => {
                let next = self.nth_index(1).map_or("", |i| self.text_at(i));
                !self.is_keyword(next) && !self.macros.contains(next)
            }
            Some(_) => false,
        }
    }

    /// Whether `word`, the first on its line, calls a macro. It does if this
    /// file defined the macro, or if what follows could not start a
    /// statement, such as a number: as a label, the line would be rejected.
    fn starts_macro_call(&self, word: &str) -> bool {
        self.macros.contains(word)
            || !matches!(
                self.peek_nth(1),
                None | Some(SyntaxKind::COMMENT | SyntaxKind::NEWLINE | kinds::IDENT)
            )
    }

    /// An instruction or directive followed by a colon. PasmoNext reads the
    /// word as the statement, never as a label, and rejects the colon, so
    /// `halt:` and `org:` are errors. It takes `ret:` as `ret`, because its
    /// `ret` ignores any one word after it; that bug is copied, the colon
    /// kept as text it never reads.
    fn keyword_with_colon(&mut self, word: String) {
        let kind = if self.is_mnemonic(&word) {
            kinds::INSTRUCTION
        } else {
            kinds::DIRECTIVE
        };
        self.builder.start_node(kind);
        self.bump();
        self.builder.finish_node();
        let ret_alone = kind == kinds::INSTRUCTION
            && word.eq_ignore_ascii_case("ret")
            && self.peek_nth(0) == Some(kinds::COLON)
            && matches!(
                self.peek_nth(1),
                None | Some(SyntaxKind::COMMENT | SyntaxKind::NEWLINE)
            );
        if ret_alone {
            self.ignored_to_line_end();
            return;
        }
        let what = if kind == kinds::INSTRUCTION {
            "an instruction"
        } else {
            "a directive"
        };
        self.error_to_line_end(&format!(
            "`{word}` is {what}, so `{word}:` cannot define a label"
        ));
    }

    fn statement(&mut self, label: Option<&str>) {
        self.trivia();
        if self.profile.grammar.assignment && self.current() == Some(kinds::EQ) {
            // `label = value`.
            self.builder.start_node(kinds::DIRECTIVE);
            self.bump();
            self.operands(false);
            self.builder.finish_node();
            return;
        }
        if self.current() != Some(kinds::IDENT) {
            self.error_to_line_end("expected an instruction, a directive or a macro name");
            return;
        }
        self.keyword = Some(self.text_at(self.pos).to_ascii_uppercase());
        let written = self.text_at(self.pos);
        // `@` before a word skips macros, so `@nop` is the instruction.
        let (escaped, word) = match written.strip_prefix('@') {
            Some(rest) if self.profile.grammar.macros_before_instructions && !rest.is_empty() => {
                (true, rest)
            }
            _ => (false, written),
        };
        if self.profile.grammar.macros_before_instructions && !escaped && self.macros.contains(word)
        {
            self.builder.start_node(kinds::MACRO_CALL);
            self.bump();
            self.macro_args();
            self.builder.finish_node();
            return;
        }
        // A structure's name comes after a macro's and before any keyword,
        // so a structure may be named `H`.
        if self.profile.grammar.struct_directive.is_some() && self.structs.contains(word) {
            self.struct_instance();
            return;
        }
        if !self.is_keyword(word) && self.is_reserved(word) {
            let message = format!("`{word}` is a reserved word, so it cannot start a statement");
            self.error_to_line_end(&message);
            return;
        }
        if !self.profile.grammar.statement_separator
            && self.peek_nth(1) == Some(kinds::COLON)
            && self.is_keyword(word)
        {
            self.keyword_with_colon(word.to_owned());
            return;
        }
        if self.is_mnemonic(word) {
            self.jump = self
                .profile
                .grammar
                .temporary_label_jumps
                .iter()
                .any(|jump| self.profile.grammar.spells(jump, word));
            self.builder.start_node(kinds::INSTRUCTION);
            self.bump();
            if !self.pasmonext_add_accumulator() {
                self.operands(true);
            }
            self.jump = false;
        } else if let Some(directive) = self.directive(word) {
            if self
                .profile
                .grammar
                .struct_directive
                .is_some_and(|name| name == directive.name)
            {
                let name = self.nth_index(1).filter(|&i| self.kinds[i] == kinds::IDENT);
                let name = name.map(|i| self.text_at(i).to_owned());
                self.structs.extend(name);
            }
            self.builder.start_node(kinds::DIRECTIVE);
            self.bump();
            match directive.operands {
                Operands::Expressions => self.operands(false),
                Operands::FileName => {
                    self.file_name();
                    if !self.at_line_end() {
                        let message = format!(
                            "`{}` takes only a file name",
                            directive.name.to_ascii_lowercase()
                        );
                        self.error_to_line_end(&message);
                    }
                }
                Operands::FileNameThenExpressions => {
                    self.file_name();
                    if self.next_kind() == Some(kinds::COMMA) {
                        self.bump_next();
                        self.operands(false);
                    } else {
                        self.missing("expected `,` after the file name");
                    }
                }
                Operands::Tokens => self.tokens(),
                Operands::Include => {
                    self.file_name();
                    self.after_include = true;
                }
                Operands::Text => self.text(),
                Operands::MacroHeader => {
                    // `name MACRO params` names the macro with its label, and
                    // `MACRO name, params` with its first operand.
                    let name = label.or_else(|| self.next_ident()).map(str::to_owned);
                    self.macros.extend(name);
                    self.operands(false);
                }
                Operands::MacroNameThenParameters => self.macro_name_then_parameters(label),
                Operands::Raw => self.raw(),
            }
        } else {
            self.builder.start_node(kinds::MACRO_CALL);
            self.bump();
            self.macro_args();
        }
        self.builder.finish_node();
    }

    /// PasmoNext's `parseADDADCSBCHL` returns as soon as it sees `A` here.
    fn pasmonext_add_accumulator(&mut self) -> bool {
        let Some(mnemonic @ ("ADD" | "ADC" | "SBC")) = self.keyword.as_deref() else {
            return false;
        };
        if self.profile.is_sjasmplus()
            || !self
                .next_ident()
                .is_some_and(|dest| adds_to_pair(mnemonic, &dest.to_ascii_uppercase()))
            || self.peek_nth(1) != Some(kinds::COMMA)
            || !self.nth_index(2).is_some_and(|index| {
                self.kinds[index] == kinds::IDENT && self.text_at(index).eq_ignore_ascii_case("A")
            })
        {
            return false;
        }
        for operand in 0..2 {
            if operand != 0 {
                self.bump_next();
            }
            self.trivia();
            self.builder.start_node(kinds::OPERAND);
            self.primary();
            self.builder.finish_node();
        }
        if !self.at_line_end() {
            self.ignored_to_line_end();
        }
        true
    }

    /// Operands separated by commas. An instruction operand that starts with
    /// `(` or `[`, each if the profile allows it, is an indirection, unless more of
    /// the operand follows the closing `)`: then the parentheses group an
    /// expression, as in `ld b,(1)+1`. PasmoNext reads such an operand again
    /// as an expression wherever the instruction has no memory form for it;
    /// lowering rejects it where it has.
    fn operands(&mut self, instruction: bool) {
        if self.at_line_end() {
            return;
        }
        // The numeric PUSH form reads one expression and leaves the rest of
        // the line alone. Register pairs still require the line to end.
        let numeric_push = instruction
            && !self.profile.is_sjasmplus()
            && self.keyword.as_deref() == Some("PUSH")
            && self.next_kind() == Some(kinds::NUMBER);
        loop {
            self.trivia();
            self.builder.start_node(kinds::OPERAND);
            // An empty item, which lowering judges.
            let empty_allowed = self
                .keyword
                .as_deref()
                .is_some_and(|keyword| self.profile.grammar.empty_items.contains(&keyword));
            if empty_allowed && (self.at_line_end() || self.current() == Some(kinds::COMMA)) {
                self.builder.finish_node();
                if self.current() != Some(kinds::COMMA) {
                    break;
                }
                self.bump_next();
                continue;
            }
            let opens = match self.current() {
                Some(kinds::L_PAREN) => {
                    self.profile.grammar.paren_indirection && !self.group_continues()
                }
                Some(kinds::L_BRACK) => self.profile.grammar.bracket_indirection,
                _ => false,
            };
            if instruction && opens {
                self.indirect();
            } else if self.jump && self.operand_starts_with_temporary_label() {
                self.temporary_label_ref();
            } else {
                self.expression();
            }
            self.builder.finish_node();
            if numeric_push {
                if !self.at_line_end() {
                    self.ignored_to_line_end();
                }
                break;
            }
            if self.next_kind() != Some(kinds::COMMA) {
                break;
            }
            self.bump_next();
        }
    }

    /// Whether the operand here starts with a temporary label reference, as
    /// in `jr 1B` or `jp nz,2F`. A jump reads the reference first and cannot
    /// take it into a longer expression, so in `jr 1B+1` the `+1` is left
    /// over.
    fn operand_starts_with_temporary_label(&self) -> bool {
        self.current() == Some(kinds::NUMBER) && temporary_label(self.text_at(self.pos), false)
    }

    /// A temporary label reference. The lexer's complaint about it as a
    /// number, such as `1F`, does not count.
    fn temporary_label_ref(&mut self) {
        let start = self.offset(self.pos);
        self.builder.start_node(kinds::TEMP_LABEL_REF);
        self.bump();
        self.builder.finish_node();
        self.mark_raw(start);
    }

    /// `{address}` or `{b address}`.
    fn memory_read(&mut self) {
        self.builder.start_node(kinds::MEM_READ);
        self.bump();
        // The `b` counts only straight after the brace and before a blank:
        // `{ba}`, `{b(1)}` and `{ b }` name labels.
        if self.next_index() == Some(self.pos) && self.at_word(Some("b")) && self.word_breaks(false)
        {
            self.bump();
        }
        self.expression();
        self.expect(kinds::R_BRACE, "expected `}`");
        self.builder.finish_node();
    }

    /// Whether this is `SIZEOF` and a name, which may be in parentheses.
    /// Before anything else the word is a label's name.
    fn at_size(&self) -> bool {
        self.profile.is_sjasmplus()
            && self.at_word(Some("SIZEOF"))
            && match self.peek_nth(1) {
                Some(kinds::IDENT) => true,
                Some(kinds::L_PAREN) => {
                    self.peek_nth(2) == Some(kinds::IDENT)
                        && self.peek_nth(3) == Some(kinds::R_PAREN)
                }
                _ => false,
            }
    }

    /// `SIZEOF name` or `SIZEOF(name)`.
    fn size_expr(&mut self) {
        self.builder.start_node(kinds::SIZE_EXPR);
        self.bump();
        let parens = self.next_kind() == Some(kinds::L_PAREN);
        if parens {
            self.bump_next();
        }
        self.trivia();
        self.builder.start_node(kinds::NAME_REF);
        self.bump();
        self.builder.finish_node();
        if parens {
            self.expect(kinds::R_PAREN, "expected `)`");
        }
        self.builder.finish_node();
    }

    /// `$$`, `$$$` or `$$$$`, then a label straight after if there is one.
    fn page_expr(&mut self) {
        self.builder.start_node(kinds::PAGE_EXPR);
        let mut dollars = 0;
        while dollars < 4 && self.current() == Some(kinds::DOLLAR) {
            self.bump();
            dollars += 1;
        }
        if self.current() == Some(kinds::IDENT) {
            self.builder.start_node(kinds::NAME_REF);
            self.bump();
            self.builder.finish_node();
        }
        self.builder.finish_node();
    }

    /// A binary number written with the operand prefix, such as `%101`: the
    /// prefix, then the number or name straight after it.
    fn operand_binary(&mut self) {
        let start = self.offset(self.pos);
        self.builder.start_node(kinds::LITERAL);
        self.bump();
        self.bump();
        self.builder.finish_node();
        let end = self.offset(self.pos);
        let text = &self.text[start..end];
        if let Some(problem) = crate::lexer::operand_binary_problem(text, &self.profile.lexical) {
            self.report(start, end, problem);
        }
    }

    /// Whether the token after this one touches it and starts with a letter
    /// or digit.
    fn touching_alphanumeric(&self) -> bool {
        matches!(
            self.kinds.get(self.pos + 1),
            Some(&(kinds::NUMBER | kinds::IDENT))
        ) && self
            .text_at(self.pos + 1)
            .starts_with(|c: char| c.is_ascii_alphanumeric())
    }

    /// `?? name`.
    fn getbank(&mut self) {
        self.builder.start_node(kinds::GETBANK_EXPR);
        self.bump();
        if self.next_kind() == Some(kinds::IDENT) {
            self.trivia();
            self.builder.start_node(kinds::NAME_REF);
            self.bump();
            self.builder.finish_node();
        } else {
            self.missing("expected a name after `??`");
        }
        self.builder.finish_node();
    }

    /// Whether the parenthesised group starting here is followed by more of
    /// the same operand, rather than a comma or the end of the line.
    fn group_continues(&self) -> bool {
        let mut depth = 0usize;
        let mut index = self.pos;
        while let Some(&kind) = self.kinds.get(index) {
            match kind {
                kinds::L_PAREN => depth += 1,
                kinds::R_PAREN => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        break;
                    }
                }
                SyntaxKind::COMMENT | SyntaxKind::NEWLINE => return false,
                _ => {}
            }
            index += 1;
        }
        let after =
            (index + 1..self.kinds.len()).find(|&i| self.kinds[i] != SyntaxKind::WHITESPACE);
        !matches!(
            after.map(|i| self.kinds[i]),
            None | Some(kinds::COMMA | SyntaxKind::COMMENT | SyntaxKind::NEWLINE)
        )
    }

    /// `(address)`, `(register)` or `(ix+d)`, or the same in brackets. It
    /// closes with the partner of what opened it.
    fn indirect(&mut self) {
        self.builder.start_node(kinds::INDIRECT);
        let (close, expected) = if self.current() == Some(kinds::L_BRACK) {
            (kinds::R_BRACK, "expected `]`")
        } else {
            (kinds::R_PAREN, "expected `)`")
        };
        self.bump();
        self.trivia();
        let indexed = self.current() == Some(kinds::IDENT)
            && self.is_index_register(self.text_at(self.pos))
            && matches!(self.peek_nth(1), Some(kinds::PLUS | kinds::MINUS));
        if indexed {
            self.builder.start_node(kinds::INDEX);
            self.builder.start_node(kinds::NAME_REF);
            self.bump();
            self.builder.finish_node();
            self.bump_next();
            self.expression();
            self.builder.finish_node();
        } else {
            self.expression();
        }
        self.expect(close, expected);
        self.builder.finish_node();
    }

    /// A file name: a string, or the tokens up to the next space.
    fn file_name(&mut self) {
        self.trivia();
        if self.at_line_end() {
            self.missing("expected a file name");
            return;
        }
        let start = self.offset(self.pos);
        self.builder.start_node(kinds::FILE_NAME);
        if self.current() == Some(kinds::STRING) {
            self.bump();
        } else {
            let separator = self.profile.grammar.statement_separator;
            while !matches!(
                self.current(),
                None | Some(SyntaxKind::WHITESPACE | SyntaxKind::COMMENT | SyntaxKind::NEWLINE)
            ) && !(separator && self.current() == Some(kinds::COLON))
            {
                self.bump();
            }
            self.mark_raw(start);
        }
        self.builder.finish_node();
    }

    /// Raw text to the end of the line, comments included.
    fn text(&mut self) {
        self.trivia();
        if matches!(self.current(), None | Some(SyntaxKind::NEWLINE)) {
            return;
        }
        let start = self.offset(self.pos);
        self.builder.start_node(kinds::TEXT);
        while !matches!(self.current(), None | Some(SyntaxKind::NEWLINE)) {
            self.bump();
        }
        self.builder.finish_node();
        self.mark_raw(start);
    }

    /// Characters to the end of the statement, up to any comment, kept as
    /// written. The lexer's complaints inside them do not count.
    fn raw(&mut self) {
        if self.at_line_end() {
            return;
        }
        self.trivia();
        let start = self.offset(self.pos);
        self.builder.start_node(kinds::TEXT);
        while !self.at_line_end() {
            self.bump_next();
        }
        self.builder.finish_node();
        self.mark_raw(start);
    }

    /// `MACRO name a, b`, or `name MACRO a, b` with the label naming it. A
    /// space, not a comma, follows the name.
    fn macro_name_then_parameters(&mut self, label: Option<&str>) {
        let name = match label {
            Some(label) => Some(label.to_owned()),
            None => {
                let name = self.next_ident().map(str::to_owned);
                if self.at_line_end() {
                    self.missing("expected the macro's name");
                } else {
                    self.builder.start_node(kinds::OPERAND);
                    self.expression();
                    self.builder.finish_node();
                    if self.next_kind() == Some(kinds::COMMA) {
                        self.missing("a space, not a comma, follows a macro's name");
                        self.bump_next();
                    }
                }
                name
            }
        };
        self.macros.extend(name);
        if !self.at_line_end() {
            self.operands(false);
        }
    }

    /// An instance of a structure: its name, then values for its members.
    /// Commas between values are optional. Braces group the values of an
    /// embedded structure, and inside them the values may run over several
    /// lines, with blank and comment lines between.
    fn struct_instance(&mut self) {
        self.builder.start_node(kinds::STRUCT_INSTANCE);
        self.bump();
        // `name = address` gives the instance's labels an address and
        // writes no bytes.
        if self.next_kind() == Some(kinds::EQ) {
            self.bump_next();
        }
        let mut depth = 0usize;
        loop {
            if depth > 0 {
                while matches!(
                    self.current(),
                    Some(SyntaxKind::WHITESPACE | SyntaxKind::COMMENT | SyntaxKind::NEWLINE)
                ) {
                    self.bump();
                }
            } else if self.at_line_end() {
                break;
            }
            match self.next_kind() {
                None => {
                    self.missing("expected `}`");
                    break;
                }
                Some(kinds::L_BRACE) => {
                    self.bump_next();
                    depth += 1;
                }
                Some(kinds::R_BRACE) if depth > 0 => {
                    self.bump_next();
                    depth -= 1;
                }
                Some(kinds::COMMA) => self.bump_next(),
                Some(_) => {
                    let before = self.pos;
                    self.builder.start_node(kinds::OPERAND);
                    self.expression();
                    self.builder.finish_node();
                    if self.pos == before {
                        // Nothing a value can start with, which `expression`
                        // has reported: keep it, and go on.
                        self.builder.start_node(SyntaxKind::ERROR);
                        self.bump_next();
                        self.builder.finish_node();
                    }
                }
            }
        }
        self.builder.finish_node();
    }

    /// Tokens to the end of the line, up to any comment, kept as written.
    fn tokens(&mut self) {
        if self.at_line_end() {
            return;
        }
        self.trivia();
        self.builder.start_node(kinds::TEXT);
        while !self.at_line_end() {
            self.bump_next();
        }
        self.builder.finish_node();
    }

    fn mark_raw(&mut self, start: usize) {
        let range = self.range(start, self.offset(self.pos));
        self.raw.push(range);
    }

    /// Macro arguments: text split at each comma outside a string. An
    /// argument can be empty, and parentheses do not protect a comma.
    fn macro_args(&mut self) {
        if self.at_line_end() {
            return;
        }
        loop {
            self.trivia();
            self.builder.start_node(kinds::MACRO_ARG);
            while !self.at_line_end() && self.next_kind() != Some(kinds::COMMA) {
                self.bump_next();
            }
            self.builder.finish_node();
            if self.next_kind() != Some(kinds::COMMA) {
                break;
            }
            self.bump_next();
        }
    }

    // Expressions.

    fn expression(&mut self) {
        self.trivia();
        if self.depth >= MAX_DEPTH {
            self.error_to_line_end("this expression is nested too deeply");
            return;
        }
        // `?? name` is a whole expression on its own: PasmoNext rejects
        // `?? lbl + 1`.
        if self.at_word(self.profile.grammar.getbank) {
            self.getbank();
            return;
        }
        self.depth += 1;
        let checkpoint = self.builder.checkpoint();
        self.level(0);
        if self.profile.grammar.conditional && self.next_kind() == Some(kinds::QUESTION) {
            self.builder.start_node_at(checkpoint, kinds::COND_EXPR);
            self.bump_next();
            self.expression();
            if self.next_kind() == Some(kinds::COLON) {
                self.bump_next();
                self.expression();
            } else {
                self.missing("expected `:` in this conditional expression");
            }
            self.builder.finish_node();
        }
        self.depth -= 1;
    }

    fn level(&mut self, index: usize) {
        self.trivia();
        match self.profile.grammar.levels.get(index) {
            None => self.primary(),
            Some(Level::Unary(operators)) => {
                if !self.at_operator(operators, true) || self.at_norel_without_primary() {
                    self.level(index + 1);
                } else if self.depth >= MAX_DEPTH {
                    self.error_to_line_end("this expression is nested too deeply");
                } else {
                    self.depth += 1;
                    self.builder.start_node(kinds::UNARY_EXPR);
                    if self.at_breaking_word("NOREL") {
                        self.bump();
                        self.primary();
                    } else if self.at_breaking_word("PAIR") {
                        self.pair();
                    } else {
                        self.bump();
                        self.level(index);
                    }
                    self.builder.finish_node();
                    self.depth -= 1;
                }
            }
            Some(Level::Binary(operators)) => {
                let checkpoint = self.builder.checkpoint();
                self.level(index + 1);
                while self.at_operator(operators, false) {
                    self.builder.start_node_at(checkpoint, kinds::BIN_EXPR);
                    self.bump_next();
                    self.level(index + 1);
                    self.builder.finish_node();
                }
            }
        }
    }

    fn primary(&mut self) {
        self.trivia();
        let grammar = self.profile.grammar;
        match self.current() {
            Some(kinds::NUMBER)
                if grammar.temporary_labels && temporary_label(self.text_at(self.pos), true) =>
            {
                self.temporary_label_ref();
            }
            Some(kinds::DOLLAR)
                if grammar.page_operators
                    && self.kinds.get(self.pos + 1) == Some(&kinds::DOLLAR) =>
            {
                self.page_expr();
            }
            Some(kinds::L_BRACE) if grammar.memory_reads => self.memory_read(),
            Some(kinds::PERCENT)
                if self.profile.lexical.operand_binary_prefix.is_some()
                    && self.touching_alphanumeric() =>
            {
                self.operand_binary();
            }
            Some(kinds::QUESTION)
                if grammar.question_names
                    && self.kinds.get(self.pos + 1) == Some(&kinds::IDENT) =>
            {
                self.builder.start_node(kinds::NAME_REF);
                self.bump();
                self.bump();
                self.builder.finish_node();
            }
            Some(kinds::NUMBER | kinds::STRING | kinds::DOLLAR) => {
                self.builder.start_node(kinds::LITERAL);
                self.bump();
                self.builder.finish_node();
            }
            Some(kinds::L_PAREN) => {
                self.builder.start_node(kinds::PAREN_EXPR);
                self.bump();
                self.expression();
                self.expect(kinds::R_PAREN, "expected `)`");
                self.builder.finish_node();
            }
            Some(kinds::IDENT)
                if self
                    .profile
                    .grammar
                    .current_address_words
                    .iter()
                    .any(|w| self.at_word(Some(w))) =>
            {
                self.builder.start_node(kinds::LITERAL);
                self.bump();
                self.builder.finish_node();
            }
            Some(kinds::IDENT) if self.at_word(self.profile.grammar.nul) => {
                // `NUL` reads the rest of the line, as PasmoNext does: in
                // `db nul ,1` the comma and the 1 belong to it.
                self.builder.start_node(kinds::NUL_EXPR);
                self.bump();
                while !self.at_line_end() {
                    self.bump_next();
                }
                self.builder.finish_node();
            }
            Some(kinds::IDENT) if self.at_size() => self.size_expr(),
            Some(kinds::IDENT) if self.at_defined() => {
                self.builder.start_node(kinds::DEFINED_EXPR);
                self.bump();
                if grammar.word_operator_breaks && self.next_kind() == Some(kinds::L_PAREN) {
                    self.bump_next();
                    if self.next_kind() == Some(kinds::IDENT) {
                        self.trivia();
                        self.builder.start_node(kinds::NAME_REF);
                        self.bump();
                        self.builder.finish_node();
                    } else {
                        let word = grammar.defined.unwrap_or("DEFINED");
                        self.missing(&format!("expected a name after `{word}(`"));
                    }
                    self.expect(kinds::R_PAREN, "expected `)`");
                } else if self.next_kind() == Some(kinds::IDENT) {
                    self.trivia();
                    self.builder.start_node(kinds::NAME_REF);
                    self.bump();
                    self.builder.finish_node();
                } else {
                    let word = grammar.defined.unwrap_or("DEFINED");
                    self.missing(&format!("expected a name after `{word}`"));
                }
                self.builder.finish_node();
            }
            _ => {
                if let Some(index) = self.prefix_level() {
                    // A prefix operator after a tighter operator, as in
                    // `2 * -3`. The dialect rejects it; the tree still shows
                    // what was written.
                    let start = self.offset(self.pos);
                    let end = self.offset(self.pos + 1);
                    let operator = self.text_at(self.pos);
                    let message = format!(
                        "`{operator}` cannot follow this operator; put the operand in parentheses"
                    );
                    self.report(start, end, message);
                    self.level(index);
                } else if self.current() == Some(kinds::IDENT) {
                    self.builder.start_node(kinds::NAME_REF);
                    self.bump();
                    self.builder.finish_node();
                } else if self.current() == Some(SyntaxKind::ERROR) {
                    // The lexer has reported this character already.
                    self.bump();
                } else {
                    self.missing("expected a value");
                }
            }
        }
    }

    /// The level of the prefix operator at the next token, if it is one.
    fn prefix_level(&self) -> Option<usize> {
        if self.at_norel_without_primary() {
            return None;
        }
        self.profile
            .grammar
            .levels
            .iter()
            .position(|level| matches!(level, Level::Unary(ops) if self.at_operator(ops, true)))
    }

    /// Whether the next token, after any whitespace, is one of `operators`,
    /// which are `prefix` operators or binary ones.
    fn at_operator(&self, operators: &[Operator], prefix: bool) -> bool {
        operators.iter().any(|operator| match *operator {
            Operator::Symbol(kind) => self.next_kind() == Some(kind),
            Operator::Word(word) => self.at_word(Some(word)) && self.word_breaks(prefix),
        })
    }

    /// Whether the word at the next token ends as the profile needs an
    /// operator word to: anywhere, or where the grammar asks for a break,
    /// at a blank, a comment or the line's end, or at `(` after a `prefix`
    /// word.
    fn word_breaks(&self, prefix: bool) -> bool {
        if !self.profile.grammar.word_operator_breaks {
            return true;
        }
        let Some(index) = self.next_index() else {
            return false;
        };
        match self.kinds.get(index + 1) {
            None => true,
            Some(&kind) => {
                matches!(
                    kind,
                    SyntaxKind::WHITESPACE | SyntaxKind::COMMENT | SyntaxKind::NEWLINE
                ) || (prefix && kind == kinds::L_PAREN)
            }
        }
    }

    /// Whether the next token is the prefix word `word`, ending where an
    /// operator word may.
    fn at_breaking_word(&self, word: &str) -> bool {
        self.at_word(Some(word)) && self.word_breaks(true)
    }

    /// Whether the next token is `NOREL` with no primary after it, as in
    /// `norel -5`, which SjASMPlus reads as the label `norel` minus 5:
    /// `NOREL` takes a primary only.
    fn at_norel_without_primary(&self) -> bool {
        self.profile.grammar.word_operator_breaks
            && self.at_breaking_word("NOREL")
            && !matches!(
                self.peek_nth(1),
                Some(
                    kinds::L_PAREN
                        | kinds::L_BRACE
                        | kinds::NUMBER
                        | kinds::STRING
                        | kinds::DOLLAR
                        | kinds::PERCENT
                        | kinds::IDENT
                        | kinds::QUESTION
                )
            )
    }

    /// Whether the next token starts the dialect's `DEFINED` test: its word,
    /// and where operator words need a break, one, then a name or `(`.
    fn at_defined(&self) -> bool {
        let grammar = self.profile.grammar;
        self.at_word(grammar.defined)
            && (!grammar.word_operator_breaks
                || (self.word_breaks(true)
                    && matches!(self.peek_nth(1), Some(kinds::IDENT | kinds::L_PAREN))))
    }

    /// `PAIR(hi,lo)`: the word, then two values in parentheses.
    fn pair(&mut self) {
        self.bump();
        self.expect(kinds::L_PAREN, "expected `(` after `pair`");
        self.expression();
        self.expect(kinds::COMMA, "expected `,` between `pair`'s values");
        self.expression();
        self.expect(kinds::R_PAREN, "expected `)`");
    }

    /// Whether the next token, after any whitespace, is the word `word`.
    fn at_word(&self, word: Option<&str>) -> bool {
        self.next_index().is_some_and(|i| {
            self.kinds[i] == kinds::IDENT
                && word.is_some_and(|w| self.profile.grammar.spells(w, self.text_at(i)))
        })
    }

    // Tokens.

    fn current(&self) -> Option<SyntaxKind> {
        self.kinds.get(self.pos).copied()
    }

    /// The index of the `n`th token from here that is not trivia.
    fn nth_index(&self, n: usize) -> Option<usize> {
        (self.pos..self.kinds.len())
            .filter(|&i| !self.is_trivia(i))
            .nth(n)
    }

    fn next_index(&self) -> Option<usize> {
        self.nth_index(0)
    }

    fn next_kind(&self) -> Option<SyntaxKind> {
        self.peek_nth(0)
    }

    fn peek_nth(&self, n: usize) -> Option<SyntaxKind> {
        self.nth_index(n).map(|i| self.kinds[i])
    }

    /// The next token's text, if it is a name.
    fn next_ident(&self) -> Option<&str> {
        let index = self.next_index()?;
        (self.kinds[index] == kinds::IDENT).then(|| self.text_at(index))
    }

    fn text_at(&self, index: usize) -> &str {
        let start = self.offset(index);
        let end = self.offset(index + 1);
        self.text.get(start..end).unwrap_or("")
    }

    fn offset(&self, index: usize) -> usize {
        self.starts
            .get(index)
            .or(self.starts.last())
            .copied()
            .unwrap_or(0)
    }

    /// Adds the current token to the tree.
    fn bump(&mut self) {
        if let Some(kind) = self.current() {
            let len = self.offset(self.pos + 1) - self.offset(self.pos);
            // The lexer measured every token in 32 bits.
            let len = TextSize::try_from(len).unwrap_or(TextSize::ZERO);
            self.builder.token(kind, len);
            self.pos += 1;
        }
    }

    /// Adds any whitespace, then the next token, to the tree.
    fn bump_next(&mut self) {
        self.trivia();
        self.bump();
    }

    /// The first token from `index` on that is not a line continuation.
    fn after_continuations(&self, mut index: usize) -> usize {
        while self.kinds.get(index) == Some(&SyntaxKind::WHITESPACE)
            && self.text_at(index).starts_with('\\')
        {
            index += 1;
        }
        index
    }

    fn trivia(&mut self) {
        while self.pos < self.kinds.len() && self.is_trivia(self.pos) {
            self.bump();
        }
    }

    /// Whether the token at `index` is trivia: whitespace, or a block comment
    /// with more of the line after it. A comment that reaches the line
    /// ending, as a line comment always does, ends the line instead.
    fn is_trivia(&self, index: usize) -> bool {
        match self.kinds[index] {
            SyntaxKind::WHITESPACE => true,
            SyntaxKind::COMMENT => (index + 1..self.kinds.len())
                .find(|&i| self.kinds[i] != SyntaxKind::WHITESPACE)
                .is_some_and(|i| self.kinds[i] != SyntaxKind::NEWLINE),
            _ => false,
        }
    }

    /// Whether the line, or with a statement separator the statement, ends
    /// here.
    fn at_line_end(&self) -> bool {
        match self.next_kind() {
            None | Some(SyntaxKind::COMMENT | SyntaxKind::NEWLINE) => true,
            Some(kinds::COLON) => self.profile.grammar.statement_separator,
            Some(_) => false,
        }
    }

    fn expect(&mut self, kind: SyntaxKind, message: &str) {
        if self.next_kind() == Some(kind) {
            self.bump_next();
        } else {
            self.missing(message);
        }
    }

    /// Reports that something is missing before the next token.
    fn missing(&mut self, message: &str) {
        let at = self
            .next_index()
            .map_or(self.offset(self.pos), |i| self.offset(i));
        self.report(at, at, message.to_owned());
    }

    /// The rest of the line, which the tool never reads, as an `IGNORED`
    /// node with no error.
    fn ignored_to_line_end(&mut self) {
        self.trivia();
        self.builder.start_node(kinds::IGNORED);
        while !self.at_line_end() {
            self.bump_next();
        }
        self.builder.finish_node();
    }

    /// Wraps the rest of the line, up to any comment, in an `ERROR` node and
    /// reports it.
    fn error_to_line_end(&mut self, message: &str) {
        self.trivia();
        let start = self.offset(self.pos);
        self.builder.start_node(SyntaxKind::ERROR);
        while !self.at_line_end() {
            self.bump_next();
        }
        self.builder.finish_node();
        self.report(start, self.offset(self.pos), message.to_owned());
    }

    fn report(&mut self, start: usize, end: usize, message: String) {
        let range = self.range(start, end);
        self.diagnostics
            .push(Diagnostic::new(DiagnosticKind::Invalid, range, message));
    }

    fn range(&self, start: usize, end: usize) -> TextRange {
        // Offsets come from the lexer's tokens, which all fit in 32 bits.
        let start = TextSize::try_from(start).unwrap_or(TextSize::ZERO);
        let end = TextSize::try_from(end).unwrap_or(start);
        TextRange::new(start, end).unwrap_or(TextRange::empty(start))
    }

    // The profile's vocabulary.

    fn is_mnemonic(&self, word: &str) -> bool {
        self.profile.grammar.is_mnemonic(word)
    }

    fn directive(&self, word: &str) -> Option<Directive> {
        self.profile.grammar.directive(word)
    }

    fn is_keyword(&self, word: &str) -> bool {
        self.profile.grammar.is_keyword(word)
    }

    fn is_reserved(&self, word: &str) -> bool {
        self.profile.grammar.is_reserved(word)
    }

    fn is_index_register(&self, word: &str) -> bool {
        let registers = self.profile.grammar.index_registers;
        registers
            .iter()
            .any(|r| self.profile.grammar.spells(r, word))
    }
}

/// Whether `text` is a temporary label reference: digits, then `B` for back
/// or `F` for forward, with an `_` between them. Without `underscore`, the
/// `_` is optional, as in a jump's whole operand.
fn temporary_label(text: &str, underscore: bool) -> bool {
    let digits = text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let rest = &text[digits..];
    let rest = match rest.strip_prefix('_') {
        Some(after) => after,
        None if underscore => return false,
        None => rest,
    };
    digits > 0 && matches!(rest, "b" | "B" | "f" | "F")
}

#[cfg(test)]
mod tests;
