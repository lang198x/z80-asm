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
fn a_label_may_follow_line_continuations() {
    // `\` on a line of its own, then `lbl: nop : dw lbl`, assembled
    // `00 00 00`: the lines join before the label is read. So did lines
    // joined after `>` or `!`.
    for text in ["\\\nlbl: nop", ">\\\nlbl: nop", "!\\\nlbl: nop"] {
        assert!(line(text).contains("(LABEL "), "{text:?}: {}", line(text));
        assert!(problems(text).is_empty(), "{text:?}");
    }
    // With a space before the continuation, `lbl` was refused as an
    // instruction, and with `>` after it, as a label name.
    for text in [" \\\nlbl: nop", "\\\n>lbl: nop"] {
        assert!(!line(text).contains("(LABEL "), "{text:?}: {}", line(text));
    }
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

#[test]
fn operators_bind_as_measured() {
    // Each was measured with `dd`: `2+3*4` is 14, `1<<1+1` is 4, `1<<2<?3`
    // is 3, `1|1^1` is 1 and `not 1 + 1` is 1.
    assert_eq!(
        line(" dd 2+3*4"),
        "(LINE (DIRECTIVE dd (OPERAND (BIN_EXPR (LITERAL 2) + (BIN_EXPR (LITERAL 3) * (LITERAL 4))))))"
    );
    assert_eq!(
        line(" dd 1<<1+1"),
        "(LINE (DIRECTIVE dd (OPERAND (BIN_EXPR (LITERAL 1) << (BIN_EXPR (LITERAL 1) + (LITERAL 1))))))"
    );
    assert_eq!(
        line(" dd 1<<2<?3"),
        "(LINE (DIRECTIVE dd (OPERAND (BIN_EXPR (BIN_EXPR (LITERAL 1) << (LITERAL 2)) <? (LITERAL 3)))))"
    );
    assert_eq!(
        line(" dd 1|1^1"),
        "(LINE (DIRECTIVE dd (OPERAND (BIN_EXPR (LITERAL 1) | (BIN_EXPR (LITERAL 1) ^ (LITERAL 1))))))"
    );
    assert_eq!(
        line(" dd not 1 + 1"),
        "(LINE (DIRECTIVE dd (OPERAND (BIN_EXPR (UNARY_EXPR not (LITERAL 1)) + (LITERAL 1)))))"
    );
}

#[test]
fn every_level_is_where_it_was_measured() {
    // Each pair below gave the value of the left reading: the second
    // operator binds tighter than the first.
    for (text, tighter) in [
        ("1||1&&0", "&&"),
        ("0&&0|1", "|"),
        ("1|1^1", "^"),
        ("6^3&1", "&"),
        ("3==3&1", "=="),
        ("0<1==-1", "<"),
        ("1<?5<4", "<?"),
        ("1+2<?2", "+"),
        ("1<<1+1", "+"),
        ("2+3*4", "*"),
        ("5 xor 3 and 1", "and"),
        ("5 or 3 xor 1", "xor"),
        ("1 shl 2 + 1", "+"),
    ] {
        let tree = line(&format!(" dd {text}"));
        let inner = tree.rfind("(BIN_EXPR").expect("a binary expression");
        assert!(
            tree[inner..].contains(&format!(" {tighter} ")),
            "{text}: {tree}"
        );
    }
}

#[test]
fn a_prefix_may_follow_any_operator() {
    // `2*-3` was -6 and `2*~0` was -2; PasmoNext refuses both.
    assert_eq!(
        line(" dd 2*-3"),
        "(LINE (DIRECTIVE dd (OPERAND (BIN_EXPR (LITERAL 2) * (UNARY_EXPR - (LITERAL 3))))))"
    );
    assert!(problems(" dd 2*~0").is_empty());
    assert_eq!(
        line(" dd abs -5"),
        "(LINE (DIRECTIVE dd (OPERAND (UNARY_EXPR abs (UNARY_EXPR - (LITERAL 5))))))"
    );
}

#[test]
fn word_operators_are_all_lower_or_all_upper_case() {
    // `NOT 0` and `5 mod 3` were operators; `Not 0` looked for a label.
    assert!(problems(" dd NOT 0").is_empty());
    assert!(problems(" dd 5 MOD 3").is_empty());
    assert_eq!(
        line(" dd Not 0"),
        "(LINE (DIRECTIVE dd (OPERAND (NAME_REF Not))) (ERROR 0))"
    );
}

#[test]
fn exist_asks_whether_a_name_is_defined() {
    // `exist x` was 0 for an undefined `x`; `dd exist` alone looked for a
    // label named `exist`.
    assert_eq!(
        line(" dd exist x"),
        "(LINE (DIRECTIVE dd (OPERAND (DEFINED_EXPR exist (NAME_REF x)))))"
    );
    assert!(problems(" dd exist").is_empty());
}

#[test]
fn there_is_no_conditional_operator() {
    // `dd 5?1:2` was refused at `?1`, and `:2` was a new statement.
    assert_eq!(
        line(" dd 5?1:2"),
        "(LINE (DIRECTIVE dd (OPERAND (LITERAL 5))) (ERROR ? 1) : (ERROR 2))"
    );
}

#[test]
fn percent_is_binary_where_an_operand_belongs() {
    // `db %101`, `db -%101` and `db ( %11 )` were binary; `dd 5%3` and
    // `dd 5 %10` were modulo.
    assert_eq!(
        line(" db %101"),
        "(LINE (DIRECTIVE db (OPERAND (LITERAL % 101))))"
    );
    assert_eq!(
        line(" db -%101"),
        "(LINE (DIRECTIVE db (OPERAND (UNARY_EXPR - (LITERAL % 101)))))"
    );
    assert_eq!(
        line(" dd 5 %10"),
        "(LINE (DIRECTIVE dd (OPERAND (BIN_EXPR (LITERAL 5) % (LITERAL 10)))))"
    );
    assert_eq!(
        line(" dd %1'0"),
        "(LINE (DIRECTIVE dd (OPERAND (LITERAL % 1'0))))"
    );
    assert!(problems(" dd %1'0").is_empty());
    // `%G` and `%2` were refused (*Digit not in base*).
    assert_eq!(problems(" db %2"), ["4..6 `%2` is not a valid number"]);
    assert_eq!(problems(" db %G"), ["4..6 `%G` is not a valid number"]);
    assert_eq!(
        crate::lexer::number_value("%101", &SJ.lexical),
        Some(5),
        "lowering reads the joined text"
    );
}

#[test]
fn braces_read_device_memory() {
    // `{x}` and `{b x}` read a word and a byte with a `DEVICE`.
    assert_eq!(
        line(" db {x}"),
        "(LINE (DIRECTIVE db (OPERAND (MEM_READ { (NAME_REF x) }))))"
    );
    assert_eq!(
        line(" db {b x}"),
        "(LINE (DIRECTIVE db (OPERAND (MEM_READ { b (NAME_REF x) }))))"
    );
    assert_eq!(problems(" db {x"), ["6..6 expected `}`"]);
}

#[test]
fn jumps_take_temporary_labels() {
    // `jr 1B`, `jr 1F`, `jr nz,1B`, `jp 1B`, `call 1B` and `djnz 1B` each
    // reached the temporary label.
    for text in [" jr 1B", " jr 1F", " jp 1B", " call 1F", " djnz 1B"] {
        assert!(line(text).contains("(TEMP_LABEL_REF 1"), "{text}");
        // The lexer's complaint about `1F` as a number does not count.
        assert!(problems(text).is_empty(), "{text}");
    }
    assert_eq!(
        line(" jr nz,1B"),
        "(LINE (INSTRUCTION jr (OPERAND (NAME_REF nz)) , (OPERAND (TEMP_LABEL_REF 1B))))"
    );
    // `jr 1B+1` was refused at `+1`: the jump reads the label first.
    assert_eq!(
        line(" jr 1B+1"),
        "(LINE (INSTRUCTION jr (OPERAND (TEMP_LABEL_REF 1B))) (ERROR + 1))"
    );
    // Elsewhere `1B` is binary: `ld hl,1B` loaded 1.
    assert_eq!(
        line(" ld hl,1B"),
        "(LINE (INSTRUCTION ld (OPERAND (NAME_REF hl)) , (OPERAND (LITERAL 1B))))"
    );
}

#[test]
fn an_underscore_makes_a_temporary_label_anywhere() {
    // `dw 1_B+1` was the label's address plus 1.
    assert_eq!(
        line(" dw 1_B+1"),
        "(LINE (DIRECTIVE dw (OPERAND (BIN_EXPR (TEMP_LABEL_REF 1_B) + (LITERAL 1)))))"
    );
    assert!(problems(" dw 1_B+1").is_empty());
}

#[test]
fn dollars_ask_for_pages() {
    // `$$lbl` and `$$` assembled with a `DEVICE`.
    assert_eq!(
        line(" db $$lbl"),
        "(LINE (DIRECTIVE db (OPERAND (PAGE_EXPR $ $ (NAME_REF lbl)))))"
    );
    assert!(problems(" db $$lbl").is_empty());
    assert_eq!(
        line(" db $$"),
        "(LINE (DIRECTIVE db (OPERAND (PAGE_EXPR $ $))))"
    );
    assert_eq!(line(" db $"), "(LINE (DIRECTIVE db (OPERAND (LITERAL $))))");
}

#[test]
fn a_question_mark_before_a_name_reads_the_name() {
    // `db ?not` read the label `not`, with a deprecation warning.
    assert_eq!(
        line(" db ?not"),
        "(LINE (DIRECTIVE db (OPERAND (NAME_REF ? not))))"
    );
}

#[test]
fn brackets_are_memory_operands_never_groups() {
    // `ld a,[1+2]*3` read `[1+2]` as memory and refused `*3`; `db [1+2]*3`
    // was refused; `ld a,(1+2)*3` was 9.
    assert_eq!(
        line(" ld a,[1+2]*3"),
        "(LINE (INSTRUCTION ld (OPERAND (NAME_REF a)) , (OPERAND (INDIRECT [ (BIN_EXPR (LITERAL 1) + (LITERAL 2)) ]))) (ERROR * 3))"
    );
    assert!(!problems(" db [1+2]*3").is_empty());
    assert!(problems(" ld a,(1+2)*3").is_empty());
}

#[test]
fn a_macros_name_is_followed_by_a_space() {
    // `MACRO m1 v` and `MACRO ldav val` each defined a macro with one
    // parameter; `MACRO m1,v` was refused (*Illegal macroname*).
    assert_eq!(
        line(" MACRO m1 v"),
        "(LINE (DIRECTIVE MACRO (OPERAND (NAME_REF m1)) (OPERAND (NAME_REF v))))"
    );
    assert_eq!(
        line(" MACRO m a, b"),
        "(LINE (DIRECTIVE MACRO (OPERAND (NAME_REF m)) (OPERAND (NAME_REF a)) , (OPERAND (NAME_REF b))))"
    );
    assert_eq!(
        line("nm MACRO a, b"),
        "(LINE (LABEL nm) (DIRECTIVE MACRO (OPERAND (NAME_REF a)) , (OPERAND (NAME_REF b))))"
    );
    assert_eq!(
        problems(" MACRO m1,v"),
        ["9..9 a space, not a comma, follows a macro's name"]
    );
    assert_eq!(problems(" MACRO"), ["6..6 expected the macro's name"]);
    // The name counts as a macro's from here on, even an instruction's.
    assert_eq!(
        lines(" MACRO nop v\n ENDM\n nop 1\n")[2],
        "(LINE (MACRO_CALL nop (MACRO_ARG 1)) NL)"
    );
}

#[test]
fn abyte_takes_an_offset_then_its_bytes() {
    // `abyte 4 1,2`, `abytec 0 "ab"` and `abytez 4 1,2` each assembled.
    assert_eq!(
        line(" abyte 4 1,2"),
        "(LINE (DIRECTIVE abyte (TEXT 4 1 , 2)))"
    );
    assert!(problems(" abytec 0 \"ab\"").is_empty());
}

#[test]
fn bit_graphics_are_raw_characters() {
    // `dg #-#-#-#-` and `defg ..##..##` each assembled one byte.
    assert_eq!(
        line(" dg #-#-#-#-"),
        "(LINE (DIRECTIVE dg (TEXT # - # - # - # -)))"
    );
    assert!(problems(" dg #-#-#-#-").is_empty());
    assert!(problems(" defg ..##..##").is_empty());
}

#[test]
fn a_structures_name_starts_an_instance() {
    // `hb H` inside a structure embedded `H`, though `h` is a register: a
    // structure's name is tried before any keyword.
    assert_eq!(
        lines(" STRUCT H\nx0 BYTE 0\n ENDS\nhb H\n")[3],
        "(LINE (LABEL hb) (STRUCT_INSTANCE H) NL)"
    );
    assert!(problems(" STRUCT H\nx0 BYTE 0\n ENDS\nhb H\n").is_empty());
    // `g Out $11, {$22, $33}, $44` set an embedded member with braces.
    assert_eq!(
        lines(" STRUCT Out\n ENDS\ng Out $11, {$22, $33}, $44\n")[2],
        "(LINE (LABEL g) (STRUCT_INSTANCE Out (OPERAND (LITERAL $11)) , { (OPERAND (LITERAL $22)) , (OPERAND (LITERAL $33)) } , (OPERAND (LITERAL $44))) NL)"
    );
    // `x S = $1234` labelled `x` at $1234 and wrote nothing.
    assert_eq!(
        lines(" STRUCT S\n ENDS\nx S = $1234\n")[2],
        "(LINE (LABEL x) (STRUCT_INSTANCE S = (OPERAND (LITERAL $1234))) NL)"
    );
    assert!(problems(" STRUCT S\n ENDS\nx S = $1234\n").is_empty());
}

#[test]
fn an_instances_braces_may_span_lines() {
    // `a Hitbox { $11, $22, ; x0, x1` then `$33, $44 } ; y0, y1` assembled
    // four bytes: inside braces, values run on over lines, comments and
    // blank lines, and commas between them are optional.
    let text = " STRUCT Hitbox\n ENDS\na Hitbox { $11, $22, ; x0\n $33, $44 } ; y\n nop\n";
    assert_eq!(
        lines(text)[2..],
        [
            "(LINE (LABEL a) (STRUCT_INSTANCE Hitbox { (OPERAND (LITERAL $11)) , (OPERAND (LITERAL $22)) , ; x0 NL (OPERAND (LITERAL $33)) , (OPERAND (LITERAL $44)) }) ; y NL)",
            "(LINE (INSTRUCTION nop) NL)"
        ]
    );
    assert_eq!(
        lines(" STRUCT Out\n ENDS\nh Out {\n\n ; c\n $11 $22\n}\n")[2],
        "(LINE (LABEL h) (STRUCT_INSTANCE Out { NL NL ; c NL (OPERAND (LITERAL $11)) (OPERAND (LITERAL $22)) NL }) NL)"
    );
    for text in [text, " STRUCT Out\n ENDS\nh Out {\n\n ; c\n $11 $22\n}\n"] {
        assert!(problems(text).is_empty(), "{text}");
    }
    // An instance left open is reported at the end, and a stray token is
    // kept and reported once.
    assert_eq!(
        problems(" STRUCT P\n ENDS\nb P {\n"),
        ["22..22 expected `}`"]
    );
    assert_eq!(
        problems(" STRUCT P\n ENDS\nb P { ) }\n"),
        ["22..22 expected a value"]
    );
}

#[test]
fn a_word_operator_needs_a_break_after_it() {
    // `db low-5`, `db abs-5` and `db not-1` read labels named so; `low $1234`,
    // `low(5)`, `low/*c*/5` and `abs(-5)` took the operator.
    assert_eq!(
        line(" db low-5"),
        "(LINE (DIRECTIVE db (OPERAND (BIN_EXPR (NAME_REF low) - (LITERAL 5)))))"
    );
    assert_eq!(
        line(" db abs(-5)"),
        "(LINE (DIRECTIVE db (OPERAND (UNARY_EXPR abs (PAREN_EXPR ( (UNARY_EXPR - (LITERAL 5)) ))))))"
    );
    assert!(problems(" db low $1234").is_empty());
    assert!(problems(" db 8 mod 3").is_empty());
    // A binary word takes no `(` straight after it.
    assert!(!problems(" db 8 mod(3)").is_empty());
    // PasmoNext reads its words anywhere.
    assert_eq!(
        line_in(Profile::PASMONEXT_0_1_3, " db low-5"),
        "(LINE (DIRECTIVE db (OPERAND (UNARY_EXPR low (UNARY_EXPR - (LITERAL 5))))))"
    );
}

#[test]
fn norel_pair_and_exist_take_their_own_operands() {
    // `norel -5` read the label `norel`; `pair(1,2)` was $0102; `exist(x)`
    // and `exist x` asked after `x`.
    assert_eq!(
        line(" db norel -5"),
        "(LINE (DIRECTIVE db (OPERAND (BIN_EXPR (NAME_REF norel) - (LITERAL 5)))))"
    );
    assert_eq!(
        line(" db norel 5"),
        "(LINE (DIRECTIVE db (OPERAND (UNARY_EXPR norel (LITERAL 5)))))"
    );
    assert_eq!(
        line(" dw pair(1,2)"),
        "(LINE (DIRECTIVE dw (OPERAND (UNARY_EXPR pair ( (LITERAL 1) , (LITERAL 2) )))))"
    );
    assert!(!problems(" dw pair 1,2").is_empty());
    assert_eq!(
        line(" db exist(x)"),
        "(LINE (DIRECTIVE db (OPERAND (DEFINED_EXPR exist ( (NAME_REF x) )))))"
    );
    assert_eq!(
        line(" db exist"),
        "(LINE (DIRECTIVE db (OPERAND (NAME_REF exist))))"
    );
    assert!(!problems(" db exist(3)").is_empty());
}

#[test]
fn a_number_may_have_a_decimal_part() {
    // `db 1.5` and `db $1.8` were 1, warned of; `db 12h.5` was refused at
    // `.5`, as the suffix had set the base.
    assert_eq!(
        line(" db 1.5"),
        "(LINE (DIRECTIVE db (OPERAND (LITERAL 1.5))))"
    );
    assert_eq!(
        line(" db $1.8"),
        "(LINE (DIRECTIVE db (OPERAND (LITERAL $1.8))))"
    );
    assert!(!problems(" db 12h.5").is_empty());
    assert!(!problems(" db 1.5h").is_empty());
    assert!(problems(" db 1.5'0").is_empty());
}
