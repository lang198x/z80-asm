//! Each test pins behaviour measured by assembling short sources with
//! SjASMPlus 1.24.0. The measurements are in
//! `docs/plans/2026-11-30-sjasmplus-lexer.md`.

use proptest::prelude::*;

use super::{problems_in, tokens_in};
use crate::Profile;
use crate::lexer::{lex, number_value};

const SJ: Profile = Profile::SJASMPLUS_1_24_0;

fn tokens(text: &str) -> Vec<String> {
    tokens_in(SJ, text)
}

fn problems(text: &str) -> Vec<String> {
    problems_in(SJ, text)
}

/// Whether `text` is one number token with no problem.
fn one_good_number(text: &str) -> bool {
    tokens(text) == [format!("NUMBER {text}")] && problems(text).is_empty()
}

/// Whether `text` is one number token reported as invalid.
fn one_bad_number(text: &str) -> bool {
    tokens(text) == [format!("NUMBER {text}")]
        && problems(text) == [format!("0..{} `{text}` is not a valid number", text.len())]
}

#[test]
fn line_comments_start_with_a_semicolon_or_two_slashes() {
    assert_eq!(tokens("db 1 ; c"), ["IDENT db", "NUMBER 1", "COMMENT ; c"]);
    assert_eq!(
        tokens("db 1 // c"),
        ["IDENT db", "NUMBER 1", "COMMENT // c"]
    );
    // `#` is not a comment: SjASMPlus refused `db 1 # c`.
    assert_eq!(problems("# c"), ["0..1 '#' is not allowed here"]);
}

#[test]
fn a_block_comment_is_trivia_between_tokens() {
    // `db 1 /* c */, 2` assembled `01 02`.
    assert_eq!(
        tokens("db 1 /* c */, 2"),
        [
            "IDENT db",
            "NUMBER 1",
            "COMMENT /* c */",
            "COMMA ,",
            "NUMBER 2"
        ]
    );
    // `db 1/**/2` was refused: the comment separates the numbers.
    assert_eq!(tokens("1/**/2"), ["NUMBER 1", "COMMENT /**/", "NUMBER 2"]);
}

#[test]
fn block_comments_nest() {
    // `db 1 /* a /* b */ , 2 */ , 3` assembled `01 03`, and three levels
    // did the same.
    assert_eq!(
        tokens("1 /* a /* b */ , 2 */ , 3"),
        [
            "NUMBER 1",
            "COMMENT /* a /* b */ , 2 */",
            "COMMA ,",
            "NUMBER 3"
        ]
    );
    assert_eq!(
        tokens("1 /* a /* b /* c */ , 2 */ , 4 */ , 3"),
        [
            "NUMBER 1",
            "COMMENT /* a /* b /* c */ , 2 */ , 4 */",
            "COMMA ,",
            "NUMBER 3"
        ]
    );
}

#[test]
fn a_closing_marker_cannot_reuse_the_opening_star() {
    // `db 1 /*/ , 2 */ , 3` assembled `01 03`.
    assert_eq!(
        tokens("1 /*/ , 2 */ , 3"),
        ["NUMBER 1", "COMMENT /*/ , 2 */", "COMMA ,", "NUMBER 3"]
    );
}

#[test]
fn other_comment_markers_mean_nothing_inside_a_block_comment() {
    // `db 1 /* ; */, 2` and `db 1 /* // */ , 2` assembled `01 02`.
    assert_eq!(tokens("/* ; */ 2"), ["COMMENT /* ; */", "NUMBER 2"]);
    assert_eq!(tokens("/* // */ 2"), ["COMMENT /* // */", "NUMBER 2"]);
}

#[test]
fn no_block_comment_opens_inside_a_string_or_a_line_comment() {
    // `db "/*", 1` assembled `2f 2a 01`.
    assert_eq!(
        tokens("\"/*\", 1"),
        ["STRING \"/*\"", "COMMA ,", "NUMBER 1"]
    );
    // `db 1 ; /* x` then `db 2` assembled `01 02`.
    assert_eq!(
        tokens("1 ; /* x\n2"),
        ["NUMBER 1", "COMMENT ; /* x", "NEWLINE \n", "NUMBER 2"]
    );
}

#[test]
fn a_block_comment_that_spans_lines_is_one_token_per_line() {
    // `db 1, /*` then `x */ 2` refused line 1 and read `2` as a new line:
    // the comment ends its line's statement.
    assert_eq!(
        tokens("1, /*\n x */ 2"),
        [
            "NUMBER 1",
            "COMMA ,",
            "COMMENT /*",
            "NEWLINE \n",
            "COMMENT  x */",
            "NUMBER 2"
        ]
    );
    // Nesting carries across lines.
    assert_eq!(
        tokens("/* a\n /* b\n */ x\n */ 3"),
        [
            "COMMENT /* a",
            "NEWLINE \n",
            "COMMENT  /* b",
            "NEWLINE \n",
            "COMMENT  */ x",
            "NEWLINE \n",
            "COMMENT  */",
            "NUMBER 3"
        ]
    );
    // A line inside the comment with nothing on it is only its line ending.
    assert_eq!(
        tokens("/*\n\n*/"),
        ["COMMENT /*", "NEWLINE \n", "NEWLINE \n", "COMMENT */"]
    );
    assert_eq!(
        tokens("/* a\r\n b */"),
        ["COMMENT /* a", "NEWLINE \r\n", "COMMENT  b */"]
    );
}

#[test]
fn an_unclosed_block_comment_runs_to_the_end_without_a_problem() {
    // `db 1 /* c` then `db 2` assembled `01`, with no error or warning.
    assert_eq!(
        tokens("1 /* c\n db 2"),
        ["NUMBER 1", "COMMENT /* c", "NEWLINE \n", "COMMENT  db 2"]
    );
    assert!(problems("1 /* c\n db 2").is_empty());
}

#[test]
fn a_closing_marker_alone_is_two_operators() {
    // `db 1 */ 2` was refused as a syntax error.
    assert_eq!(tokens("*/"), ["STAR *", "SLASH /"]);
}

#[test]
fn numbers_take_sjasmplus_spellings() {
    // Each assembled with `dd`.
    for (text, value) in [
        ("$2A", 0x2A),
        ("#2A", 0x2A),
        ("0x2A", 0x2A),
        ("0X2A", 0x2A),
        ("2Ah", 0x2A),
        ("2AH", 0x2A),
        ("0FFh", 0xFF),
        ("0b101", 5),
        ("0B101", 5),
        ("101b", 5),
        ("101B", 5),
        ("17o", 15),
        ("17q", 15),
        ("17Q", 15),
        ("0q17", 15),
        ("17d", 17),
        ("42", 42),
    ] {
        assert!(one_good_number(text), "{text}: {:?}", problems(text));
        assert_eq!(number_value(text, &SJ.lexical), Some(value), "{text}");
    }
    // `0o17` and `0d17` were refused (*Digit not in base*).
    assert!(one_bad_number("0o17"));
    assert!(one_bad_number("0d17"));
}

#[test]
fn a_hex_suffix_needs_a_leading_digit() {
    // `dd FFh` looked for a label.
    assert_eq!(tokens("FFh"), ["IDENT FFh"]);
}

#[test]
fn ampersand_is_not_a_number_prefix() {
    // `dd &2A` and `dd &H2A` were refused.
    assert_eq!(tokens("&2A")[0], "AMP &");
    assert_eq!(tokens("&H2A"), ["AMP &", "IDENT H2A"]);
}

#[test]
fn dollar_and_hash_start_a_number_when_a_letter_or_digit_follows() {
    // `dd $G` and `dd #G` were refused (*Digit not in base*).
    assert!(one_bad_number("$G"));
    assert!(one_bad_number("#G"));
    assert!(one_bad_number("#1G"));
    assert!(one_bad_number("$1G"));
    // `$` alone is the current address: `dd $+1` assembled, and `dd $_`
    // read `$` then refused `_`.
    assert_eq!(tokens("$+1"), ["DOLLAR $", "PLUS +", "NUMBER 1"]);
    assert_eq!(tokens("$_"), ["DOLLAR $", "IDENT _"]);
    // `#` alone is not allowed: `dd #` and `dd #_` were refused.
    assert_eq!(problems("#"), ["0..1 '#' is not allowed here"]);
    assert_eq!(tokens("#_"), ["ERROR #", "IDENT _"]);
}

#[test]
fn percent_is_always_an_operator_to_the_lexer() {
    // `%101` is binary where an operand belongs and modulo after one
    // (`dd 5%3` is 2, `dd 5 %10` is 5), which the parser decides.
    assert_eq!(tokens("%101"), ["PERCENT %", "NUMBER 101"]);
    assert_eq!(tokens("5%3"), ["NUMBER 5", "PERCENT %", "NUMBER 3"]);
    assert_eq!(tokens("%G"), ["PERCENT %", "IDENT G"]);
}

#[test]
fn apostrophe_and_underscore_separate_digits() {
    // Each assembled with `dd`.
    for (text, value) in [
        ("0x1'00", 0x100),
        ("1'000", 1000),
        ("$1'00", 0x100),
        ("0FF'FFh", 0xFFFF),
        ("0x1'0'0", 0x100),
        ("1'0b", 2),
        ("0x1_00", 0x100),
        ("1_000", 1000),
        ("0b1_0", 2),
        ("$1_0", 0x10),
        ("0x1_0_0", 0x100),
    ] {
        assert!(one_good_number(text), "{text}: {:?}", problems(text));
        assert_eq!(number_value(text, &SJ.lexical), Some(value), "{text}");
    }
}

#[test]
fn a_separator_must_sit_between_two_digits() {
    // `dd 1'`, `1_`, `1''0`, `1__0`, `1_'0` and `$FF'` each assembled the
    // number before the separator, then refused the rest.
    assert_eq!(tokens("1_")[..2], ["NUMBER 1", "IDENT _"]);
    assert_eq!(tokens("1__0")[..2], ["NUMBER 1", "IDENT __0"]);
    for text in ["1'", "1''0", "1_'0", "$FF'"] {
        let end = text.find(['\'', '_']).unwrap_or(text.len());
        assert_eq!(
            tokens(text)[0],
            format!("NUMBER {}", &text[..end]),
            "{text}"
        );
    }
    // `dd 0x'10`, `1'h` and `0FF'h` were refused (*Missing next digit*),
    // and `0'x10` (*Digit not in base*).
    for text in ["0x'10", "1'h", "0FF'h", "0'x10"] {
        assert!(one_bad_number(text), "{text}: {:?}", tokens(text));
    }
}

#[test]
fn every_number_is_limited_to_32_bits() {
    // `dd $FFFFFFFF` assembled; `$100000000`, `4294967296` and
    // `99999999999` overflowed.
    assert!(one_good_number("$FFFFFFFF"));
    assert!(one_good_number("0FFFFFFFFh"));
    assert!(one_good_number("4294967295"));
    for text in ["$100000000", "4294967296", "99999999999", "1'0000'0000h"] {
        assert_eq!(
            problems(text),
            [format!("0..{} `{text}` is out of range", text.len())],
            "{text}"
        );
    }
}

#[test]
fn a_run_starting_with_a_digit_is_one_number_even_when_invalid() {
    // Each was refused (*Digit not in base*).
    for text in ["12a", "1e2", "0x1G", "1Gh"] {
        assert!(one_bad_number(text), "{text}");
    }
}

#[test]
fn the_first_rule_that_fits_a_digit_led_number_decides_its_base() {
    // `0x`, then a trailing `h`, then `0b` and `0q`, then the other suffixes.
    for (text, value) in [
        ("0x1b", 0x1B),
        ("0b0h", 0xB0),
        ("0bh", 0x0B),
        ("0BH", 0x0B),
        ("0B1h", 0xB1),
        ("01b", 1),
        ("0d", 0),
        ("0h", 0),
        ("1q", 1),
        ("10d", 10),
    ] {
        assert!(one_good_number(text), "{text}: {:?}", problems(text));
        assert_eq!(number_value(text, &SJ.lexical), Some(value), "{text}");
    }
    for text in ["0x1h", "0b1b", "0b1d", "0bb", "0b12", "0q7b", "0q7h", "0q8"] {
        assert!(one_bad_number(text), "{text}");
    }
    // `dd 0x`, `0b` and `0q` were syntax errors; here each is a number
    // with no digits.
    for text in ["0x", "0b", "0q"] {
        assert!(one_bad_number(text), "{text}");
    }
}

#[test]
fn strings_are_read_as_pasmonext_reads_them() {
    // Double quotes take escapes and do not double; single quotes double
    // and take none. Each was assembled with `db`.
    assert_eq!(tokens("\"a\\\"b\""), ["STRING \"a\\\"b\""]);
    assert_eq!(tokens("'it''s'"), ["STRING 'it''s'"]);
    assert_eq!(tokens("'a\\nb'"), ["STRING 'a\\nb'"]);
    assert_eq!(tokens("\"a\"\"b\""), ["STRING \"a\"", "STRING \"b\""]);
    assert_eq!(problems("\"x"), ["0..2 this string has no closing \""]);
}

#[test]
fn names_take_the_characters_sjasmplus_allows() {
    // Each was a label SjASMPlus accepted.
    for name in [
        "a.b", "a?b", "a!b", "a@b", "a#b", "_a", "a_b", "a1", ".a", "@a",
    ] {
        assert_eq!(tokens(name), [format!("IDENT {name}")], "{name}");
    }
    // `$` is not a name character: `a$b:` was refused, and `$b` is a
    // number.
    assert_eq!(tokens("a$b"), ["IDENT a", "NUMBER $b"]);
    // `a%b`, `a&b`, `a~b` and `a^b` are a name, then an operator.
    assert_eq!(tokens("a^b"), ["IDENT a", "CARET ^", "IDENT b"]);
    // A name takes every name character it can: `a!=b` looked for `a!`.
    assert_eq!(tokens("a!=b"), ["IDENT a!", "EQ =", "IDENT b"]);
    // `?` does not start a name: `?a` is a deprecated operator.
    assert_eq!(tokens("?a"), ["QUESTION ?", "IDENT a"]);
}

#[test]
fn only_af_takes_a_prime() {
    // `ex af,af'` and `ex AF,AF'` assembled; `ld bc'` was refused.
    assert_eq!(tokens("af'"), ["IDENT af'"]);
    assert_eq!(tokens("AF'"), ["IDENT AF'"]);
    assert_eq!(tokens("bc'")[0], "IDENT bc");
}

#[test]
fn the_operator_set_is_sjasmpluss() {
    // Each was measured as an operator with `dd`, and braces read device
    // memory.
    for (text, kind) in [
        ("==", "EQ_EQ"),
        ("=", "EQ"),
        ("!=", "NE"),
        ("<=", "LE"),
        (">=", "GE"),
        (">>>", "SHR_SHR_SHR"),
        (">>", "SHR"),
        ("<<", "SHL"),
        ("<?", "LT_QUESTION"),
        (">?", "GT_QUESTION"),
        ("^", "CARET"),
        ("&&", "AMP_AMP"),
        ("||", "PIPE_PIPE"),
        ("!", "BANG"),
        ("~", "TILDE"),
        ("{", "L_BRACE"),
        ("}", "R_BRACE"),
    ] {
        assert_eq!(tokens(text), [format!("{kind} {text}")], "{text}");
    }
    // `3<>4` and `2**3` were refused: neither is one operator.
    assert_eq!(tokens("<>"), ["LT <", "GT >"]);
    assert_eq!(tokens("**"), ["STAR *", "STAR *"]);
}

#[test]
fn a_backslash_before_a_line_ending_joins_the_lines() {
    // `db 1,\` then `2` assembled `01 02`, with `\n` or `\r\n`.
    assert_eq!(tokens("1,\\\n 2"), ["NUMBER 1", "COMMA ,", "NUMBER 2"]);
    assert_eq!(tokens("1,\\\r\n 2"), ["NUMBER 1", "COMMA ,", "NUMBER 2"]);
    assert!(problems("1,\\\n 2").is_empty());
    // `db 1 \ 2` was refused: only right before the line ending.
    assert_eq!(tokens("1 \\ 2")[1], "ERROR \\");
}

#[test]
fn a_line_continuation_works_in_block_comments_but_not_line_comments() {
    // `db 1 /* a \` then `b */ , 2` assembled `01 02`.
    assert_eq!(
        tokens("1 /* a \\\n b */ , 2"),
        ["NUMBER 1", "COMMENT /* a \\\n b */", "COMMA ,", "NUMBER 2"]
    );
    // `db 1 ; c \` then `db 2` assembled both lines.
    assert_eq!(
        tokens("1 ; c \\\n2"),
        ["NUMBER 1", "COMMENT ; c \\", "NEWLINE \n", "NUMBER 2"]
    );
    // `db "a\` then `", 1` was refused: a string ends with its line.
    assert_eq!(
        problems("\"a\\\n\"")[0],
        "0..3 this string has no closing \""
    );
}

#[test]
fn a_line_continuation_inside_a_word_is_unsupported() {
    // ` d\` then `b 1` assembled `db 1`; the tree cannot join a word.
    let lexed = lex("d\\\nb 1", SJ);
    assert_eq!(
        lexed
            .diagnostics()
            .iter()
            .map(|d| (d.kind(), d.message().to_owned()))
            .collect::<Vec<_>>(),
        [(
            lang198x_syntax::DiagnosticKind::Unsupported,
            "a line continuation inside a word is not supported yet".to_owned()
        )]
    );
}

#[test]
fn a_lone_carriage_return_ends_a_line() {
    // `db 1` `\r` `db 2`, and `\n\r`, each assembled `01 02`.
    assert_eq!(tokens("1\r2"), ["NUMBER 1", "NEWLINE \r", "NUMBER 2"]);
    assert_eq!(tokens("1\n\r2"), ["NUMBER 1", "NEWLINE \n\r", "NUMBER 2"]);
    // `\r\n\r` is two line endings.
    assert_eq!(
        tokens("1\r\n\r2"),
        ["NUMBER 1", "NEWLINE \r\n", "NEWLINE \r", "NUMBER 2"]
    );
}

#[test]
fn a_quote_after_a_letter_or_digit_opens_an_unprotected_string() {
    // `db"x"` and `db'x'` assembled `78`.
    assert_eq!(tokens("db\"x\""), ["IDENT db", "STRING \"x\""]);
    assert!(problems("db'x'").is_empty());
    // `db"a:b"` split at the colon, `db"a;b"` and `db"a//b"` lost their
    // tails to a comment, and `db"a/*b"` opened a block comment.
    assert_eq!(
        tokens("db\"a:b\""),
        ["IDENT db", "STRING \"a", "COLON :", "IDENT b", "STRING \""]
    );
    assert_eq!(
        tokens("db\"a;b\""),
        ["IDENT db", "STRING \"a", "COMMENT ;b\""]
    );
    assert_eq!(
        tokens("db\"a//b\""),
        ["IDENT db", "STRING \"a", "COMMENT //b\""]
    );
    assert_eq!(tokens("db\"a/*b\"")[2], "COMMENT /*b\"");
    // After a space, the string is protected: `db "a:b"` assembled `61 3a 62`.
    assert_eq!(tokens("db \"a:b\""), ["IDENT db", "STRING \"a:b\""]);
    // `db x'y` was refused.
    assert_eq!(tokens("x'y"), ["IDENT x", "STRING 'y"]);
    // A `\` escapes nothing there: `db"a\:b"` and `db"a\;b"` were refused
    // at `"a\`, while `db "a\:b"` assembled `61 5c 3a 62`.
    assert_eq!(
        tokens("db\"a\\:b\""),
        [
            "IDENT db",
            "STRING \"a\\",
            "COLON :",
            "IDENT b",
            "STRING \""
        ]
    );
    assert_eq!(
        tokens("db\"a\\;b\""),
        ["IDENT db", "STRING \"a\\", "COMMENT ;b\""]
    );
    assert_eq!(tokens("db \"a\\:b\""), ["IDENT db", "STRING \"a\\:b\""]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    /// Any text lexes into non-empty tokens that cover it exactly, in order,
    /// on character boundaries, with every diagnostic inside the text.
    #[test]
    fn any_text_lexes_into_tokens_that_cover_it(
        text in "\\PC{0,40}|[ -~\\t\\r\\n]{0,60}|(/\\*|\\*/|[\\n'_$#%0-9a-fA-FxXbhq ])*"
    ) {
        let lexed = lex(&text, SJ);
        let mut pos = 0;
        for token in lexed.tokens() {
            let len = token.len().to_usize();
            prop_assert!(len > 0, "an empty token at {}", pos);
            prop_assert!(text.get(pos..pos + len).is_some(), "token at {} splits a character", pos);
            pos += len;
        }
        prop_assert_eq!(pos, text.len());
        for diagnostic in lexed.diagnostics() {
            prop_assert!(diagnostic.range().slice(&text).is_some());
        }
    }
}
