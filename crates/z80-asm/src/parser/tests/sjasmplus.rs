//! Each test pins behaviour measured by assembling short sources with
//! SjASMPlus 1.24.0, or read from its source at tag `v1.24.0` and then
//! measured. The measurements are in `docs/plans/2026-11-30-sjasmplus-parser.md`.

use super::line_in;
use crate::Profile;

const SJ: Profile = Profile::SJASMPLUS_1_24_0;

fn line(text: &str) -> String {
    line_in(SJ, text)
}

#[test]
fn keywords_are_all_lower_or_all_upper_case() {
    // `LD A,1`, `ld A,b`, `DB 1`, `jp NZ,0`, `NOT 0` and `1 AND 3`
    // assembled; `Ld a,1`, `Db 1`, `ld Hl,1`, `jp Nz,0`, `Not 0` and
    // `ld a,Ixh` read the mixed word as a name.
    let grammar = SJ.grammar;
    for word in ["ld", "LD", "nop", "NOP"] {
        assert!(grammar.is_mnemonic(word), "{word}");
    }
    for word in ["Ld", "lD", "Nop"] {
        assert!(!grammar.is_mnemonic(word), "{word}");
    }
    assert!(grammar.directive("DB").is_some() && grammar.directive("db").is_some());
    assert!(grammar.directive("Db").is_none());
    for word in ["hl", "HL", "A", "a", "IXH", "nz", "NZ", "af'", "AF'"] {
        assert!(grammar.is_reserved(word), "{word}");
    }
    for word in ["Hl", "Ixh", "Nz", "Af'"] {
        assert!(!grammar.is_reserved(word), "{word}");
    }
    // PasmoNext takes any case.
    assert!(Profile::PASMONEXT_0_1_3.grammar.is_mnemonic("Ld"));
}

#[test]
fn every_directive_may_take_a_leading_dot() {
    // `.db 1` assembled `01`.
    assert_eq!(
        line(" .db 1"),
        "(LINE (DIRECTIVE .db (OPERAND (LITERAL 1))))"
    );
    assert!(SJ.grammar.directive(".ORG").is_some());
    // The dot is not doubled, and a lone dot is no directive.
    assert!(SJ.grammar.directive("..db").is_none());
    assert!(SJ.grammar.directive(".").is_none());
    // PasmoNext has no dotted forms.
    assert!(Profile::PASMONEXT_0_1_3.grammar.directive(".db").is_none());
}

#[test]
fn the_instructions_are_the_z80s_and_sjasmpluss_own() {
    // `mulub a,b`, `exa`, `exd`, `sli b` and `inf` assembled in the default
    // mode, as did every Z80 instruction.
    for word in [
        "mulub", "muluw", "exa", "exd", "sli", "sll", "inf", "djnz", "ldir",
    ] {
        assert!(SJ.grammar.is_mnemonic(word), "{word}");
    }
    assert_eq!(line(" exa"), "(LINE (INSTRUCTION exa))");
}

#[test]
fn z80n_instructions_need_the_z80n_target() {
    // `nextreg 1,2`, `test 5`, `mul d,e` and `break` were refused in the
    // default mode, and a macro named `nextreg` ran.
    for word in [
        "nextreg", "test", "mul", "break", "exit", "swapnib", "clrbrk",
    ] {
        assert!(!SJ.grammar.is_mnemonic(word), "{word}");
        assert!(SJ.with_zxnext().grammar.is_mnemonic(word), "{word}");
    }
    // `ldirscale` is commented out of SjASMPlus's table, even for the Z80N.
    assert!(!SJ.with_zxnext().grammar.is_mnemonic("ldirscale"));
    // Game Boy instructions were refused too, and are not here at all.
    for word in ["swap", "ldh", "stop"] {
        assert!(!SJ.with_zxnext().grammar.is_mnemonic(word), "{word}");
    }
    assert_eq!(
        line_in(SJ.with_zxnext(), " nextreg 1,2"),
        "(LINE (INSTRUCTION nextreg (OPERAND (LITERAL 1)) , (OPERAND (LITERAL 2))))"
    );
}

#[test]
fn register_names_have_sjasmpluss_spellings() {
    // `ld a,xh`, `ld a,hx` and `ld a,IXH` assembled the same instruction.
    for word in [
        "ixh", "xh", "hx", "ixl", "xl", "lx", "iyh", "yh", "hy", "iyl", "yl", "ly",
    ] {
        assert!(SJ.grammar.is_reserved(word), "{word}");
    }
    // `s` and `ns` are conditions, as `getz80cond_Z80` reads them.
    assert!(SJ.grammar.is_reserved("s") && SJ.grammar.is_reserved("ns"));
}

#[test]
fn directives_with_their_own_syntax_keep_their_tokens() {
    // `DISPLAY "x=",/D,5`, `MMU 0 3, 5` and `OPT push reset --syntax=abf`
    // each assembled; what they mean is settled when they are implemented.
    assert_eq!(
        line(" DISPLAY \"x=\",/D,5"),
        "(LINE (DIRECTIVE DISPLAY (TEXT \"x=\" , / D , 5)))"
    );
    assert_eq!(line(" MMU 0 3, 5"), "(LINE (DIRECTIVE MMU (TEXT 0 3 , 5)))");
    assert_eq!(line(" DEFINE X 1"), "(LINE (DIRECTIVE DEFINE (TEXT X 1)))");
}

#[test]
fn include_takes_a_quoted_bracketed_or_bare_file_name() {
    // `INCLUDE <i.asm>` and `INCLUDE i.asm` were both read as file names.
    assert_eq!(
        line(" INCLUDE \"i.asm\""),
        "(LINE (DIRECTIVE INCLUDE (FILE_NAME \"i.asm\")))"
    );
    assert_eq!(
        line(" INCLUDE <i.asm>"),
        "(LINE (DIRECTIVE INCLUDE (FILE_NAME < i.asm >)))"
    );
    assert_eq!(
        line(" include i.asm"),
        "(LINE (DIRECTIVE include (FILE_NAME i.asm)))"
    );
}

#[test]
fn ordinary_directives_take_expressions() {
    assert_eq!(
        line(" ASSERT 1, \"msg\""),
        "(LINE (DIRECTIVE ASSERT (OPERAND (LITERAL 1)) , (OPERAND (LITERAL \"msg\"))))"
    );
    assert_eq!(
        line(" DUP 2, i"),
        "(LINE (DIRECTIVE DUP (OPERAND (LITERAL 2)) , (OPERAND (NAME_REF i))))"
    );
}

/// Every line of `text`, rendered.
fn lines(text: &str) -> Vec<String> {
    crate::parse(text, SJ)
        .expect("short text always parses")
        .tree()
        .root()
        .children()
        .filter_map(|child| child.into_node())
        .map(|line| super::render(&line))
        .collect()
}

fn problems(text: &str) -> Vec<String> {
    super::problems_in(SJ, text)
}

#[test]
fn colons_separate_statements() {
    // `nop : ret`, `nop:ret` and `ld a,1:ld b,2` each assembled every
    // statement.
    assert_eq!(
        line(" nop : ret"),
        "(LINE (INSTRUCTION nop) : (INSTRUCTION ret))"
    );
    assert_eq!(
        line(" nop:ret"),
        "(LINE (INSTRUCTION nop) : (INSTRUCTION ret))"
    );
    assert_eq!(
        line(" ld a,1:ld b,2"),
        "(LINE (INSTRUCTION ld (OPERAND (NAME_REF a)) , (OPERAND (LITERAL 1))) : (INSTRUCTION ld (OPERAND (NAME_REF b)) , (OPERAND (LITERAL 2))))"
    );
    // `nop : : ret`, ` : nop` and `nop :` assembled: a statement may be
    // empty.
    assert_eq!(
        line(" nop : : ret"),
        "(LINE (INSTRUCTION nop) : : (INSTRUCTION ret))"
    );
    assert_eq!(line(" : nop"), "(LINE : (INSTRUCTION nop))");
    assert_eq!(line(" nop :"), "(LINE (INSTRUCTION nop) :)");
    for text in [" nop : ret", " nop : : ret", " : nop", " nop :"] {
        assert!(problems(text).is_empty(), "{text}");
    }
}

#[test]
fn a_colon_splits_before_any_directive_reads_its_operands() {
    // `DEFINE X 1:2` refused `2` as an instruction.
    assert_eq!(
        line(" DEFINE X 1:2"),
        "(LINE (DIRECTIVE DEFINE (TEXT X 1)) : (ERROR 2))"
    );
    assert_eq!(
        line(" include i.asm:nop"),
        "(LINE (DIRECTIVE include (FILE_NAME i.asm)) : (INSTRUCTION nop))"
    );
}

#[test]
fn a_label_is_the_word_in_column_0() {
    // `lbl: nop : ret` and `lbl nop : ret` defined `lbl`; the colon is
    // optional.
    assert_eq!(
        line("lbl: nop : ret"),
        "(LINE (LABEL lbl :) (INSTRUCTION nop) : (INSTRUCTION ret))"
    );
    assert_eq!(line("lbl nop"), "(LINE (LABEL lbl) (INSTRUCTION nop))");
    // A colon after a space separates statements.
    assert_eq!(line("lbl : nop"), "(LINE (LABEL lbl) : (INSTRUCTION nop))");
    // `nop` and `ld a,1` in column 0 are the labels `nop` and `ld`, and
    // `a,1` was then refused.
    assert_eq!(line("nop"), "(LINE (LABEL nop))");
    assert_eq!(line("ld a,1"), "(LINE (LABEL ld) (ERROR a , 1))");
    assert_eq!(problems("ld a,1").len(), 1);
}

#[test]
fn an_indented_word_is_never_a_label() {
    // ` lbl: nop` refused `lbl` as an instruction, and ` halt: nop`
    // assembled `halt` then `nop`: each colon splits.
    assert_eq!(
        line(" lbl: nop"),
        "(LINE (MACRO_CALL lbl) : (INSTRUCTION nop))"
    );
    assert_eq!(
        line(" halt: nop"),
        "(LINE (INSTRUCTION halt) : (INSTRUCTION nop))"
    );
    // ` x equ 5` was refused: indented, `x` is an instruction.
    assert_eq!(line(" x equ 5"), "(LINE (MACRO_CALL x (MACRO_ARG equ 5)))");
}

#[test]
fn a_greater_than_after_the_indentation_marks_a_label() {
    // `   >lbl: nop` defined `lbl`.
    assert_eq!(
        line("   >lbl: nop"),
        "(LINE (LABEL > lbl :) (INSTRUCTION nop))"
    );
    assert_eq!(line(">lbl nop"), "(LINE (LABEL > lbl) (INSTRUCTION nop))");
}

#[test]
fn numbers_in_column_0_are_temporary_labels() {
    // `1 nop`, `1: nop` and `123 nop` defined temporary labels.
    assert_eq!(line("1 nop"), "(LINE (LABEL 1) (INSTRUCTION nop))");
    assert_eq!(line("1: nop"), "(LINE (LABEL 1 :) (INSTRUCTION nop))");
    assert_eq!(line("123 nop"), "(LINE (LABEL 123) (INSTRUCTION nop))");
    assert!(problems("123 nop").is_empty());
    // `1a:` was refused: *Invalid temporary label (not a number)*. `1b` is
    // a valid number but no temporary label either.
    assert_eq!(
        problems("1b nop"),
        ["0..2 `1b` is not a temporary label: those are only digits"]
    );
}

#[test]
fn labels_take_local_global_and_bang_forms() {
    // `.loop:`, `@g:` and `!a:` were all accepted.
    assert_eq!(
        line(".loop: djnz .loop"),
        "(LINE (LABEL .loop :) (INSTRUCTION djnz (OPERAND (NAME_REF .loop))))"
    );
    assert_eq!(line("@g: nop"), "(LINE (LABEL @g :) (INSTRUCTION nop))");
    assert_eq!(line("!a: nop"), "(LINE (LABEL ! a :) (INSTRUCTION nop))");
}

#[test]
fn a_label_may_end_with_an_offset() {
    // `lbl+1: ld b,5` made `lbl` the instruction's address plus 1, `+0` was
    // accepted, and `+*` targets the instruction's operand. `lbl+12:` was
    // refused.
    assert_eq!(
        line("lbl+1: ld b,5"),
        "(LINE (LABEL lbl + 1 :) (INSTRUCTION ld (OPERAND (NAME_REF b)) , (OPERAND (LITERAL 5))))"
    );
    assert_eq!(
        line("lbl+0: nop"),
        "(LINE (LABEL lbl + 0 :) (INSTRUCTION nop))"
    );
    assert_eq!(
        line("lbl+*: nop"),
        "(LINE (LABEL lbl + * :) (INSTRUCTION nop))"
    );
    assert!(!problems("lbl+12: nop").is_empty());
}

#[test]
fn labels_take_values_with_equ_defl_or_equals() {
    // `x equ 5`, `x = 5` and `x: equ 5` each defined `x` as 5.
    assert_eq!(
        line("x equ 5"),
        "(LINE (LABEL x) (DIRECTIVE equ (OPERAND (LITERAL 5))))"
    );
    assert_eq!(
        line("x = 5"),
        "(LINE (LABEL x) (DIRECTIVE = (OPERAND (LITERAL 5))))"
    );
    assert_eq!(
        line("x: defl 5"),
        "(LINE (LABEL x :) (DIRECTIVE defl (OPERAND (LITERAL 5))))"
    );
}

#[test]
fn a_macro_is_tried_before_an_instruction() {
    // A macro named `nop` ran in place of the instruction, and `@nop`
    // assembled `00`.
    assert_eq!(
        lines(" MACRO nop\n db 9\n ENDM\n nop\n @nop\n")[3..],
        ["(LINE (MACRO_CALL nop) NL)", "(LINE (INSTRUCTION @nop) NL)"]
    );
    // `m MACRO` named the macro by its label, so a macro named `nop` that
    // way runs too.
    assert_eq!(
        lines("nop MACRO\n ENDM\n nop\n")[2],
        "(LINE (MACRO_CALL nop) NL)"
    );
}

#[test]
fn block_comments_are_trivia_inside_a_line() {
    // `db 1 /* c */, 2` assembled `01 02`.
    assert_eq!(
        line(" db 1 /* c */, 2"),
        "(LINE (DIRECTIVE db (OPERAND (LITERAL 1)) /* c */ , (OPERAND (LITERAL 2))))"
    );
    // `/* x */ nop` assembled `nop`: after the comment, it is not in
    // column 0.
    assert_eq!(line("/* x */ nop"), "(LINE /* x */ (INSTRUCTION nop))");
    // `db 1, /*` then `x */ 2` refused line 1 (*Expression expected*) and
    // read `2` as an instruction.
    assert_eq!(
        lines(" db 1, /*\n x */ 2"),
        [
            "(LINE (DIRECTIVE db (OPERAND (LITERAL 1)) , (OPERAND )) /* NL)",
            "(LINE  x */ (ERROR 2))"
        ]
    );
}

#[test]
fn a_line_lists_its_statements() {
    use crate::ast::{SourceFile, Statement, View};
    let parse = crate::parse("lbl: nop : ld a,1 : mac 3", SJ).expect("short text always parses");
    let file = SourceFile::cast(parse.tree().root()).expect("a source file");
    let line = file.lines().next().expect("one line");
    let statements: Vec<_> = line.statements().collect();
    assert_eq!(statements.len(), 3);
    assert!(matches!(statements[0], Statement::Instruction(_)));
    assert!(matches!(statements[2], Statement::MacroCall(_)));
    assert!(matches!(line.statement(), Some(Statement::Instruction(_))));
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(1024))]

    /// Any text parses into a tree that gives the text back, with every
    /// diagnostic inside the text.
    #[test]
    fn any_text_parses_into_a_tree_of_itself(
        text in "\\PC{0,40}|[ -~\\t\\r\\n]{0,80}|([ (),+\\-*:!>@.?a-z0-9'\"]|ld|db|nop|macro|equ|/\\*|\\*/|\\n){0,40}"
    ) {
        let parse = crate::parse(&text, SJ).expect("short text always parses");
        proptest::prop_assert_eq!(parse.tree().text(), text.as_str());
        for diagnostic in parse.diagnostics() {
            proptest::prop_assert!(diagnostic.range().slice(&text).is_some());
        }
    }
}
