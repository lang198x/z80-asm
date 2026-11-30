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
