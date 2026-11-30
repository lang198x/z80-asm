//! Each case was measured on SjASMPlus 1.24.0 through a macro `m` whose
//! body assembles its argument.

use lang198x_syntax::{FileId, Origin, Span, TextId, TextRange, TextSize};

use super::*;

fn traced(text: &str) -> Traced {
    let mut traced = Traced::default();
    let range = TextRange::at(TextSize::ZERO, TextSize::of(text).expect("short")).expect("fits");
    traced.push_copied(
        text,
        Span::new(TextId::File(FileId::new(0)), range),
        |from| Origin::Source { from },
    );
    traced
}

/// Every argument of `text`, split as a call reads them, or `None` where
/// one fails.
fn arguments(text: &str) -> Vec<Option<String>> {
    let text = traced(text);
    let mut out = Vec::new();
    let mut at = 0;
    loop {
        let Some((value, end)) = argument(&text, at) else {
            out.push(None);
            return out;
        };
        out.push(Some(value.text().to_owned()));
        match any_comma(text.bytes(), end) {
            Some(next) => at = next,
            None => return out,
        }
    }
}

fn some(values: &[&str]) -> Vec<Option<String>> {
    values.iter().map(|v| Some((*v).to_owned())).collect()
}

#[test]
fn an_argument_runs_to_the_next_comma_trimmed() {
    // `m 1,2` gave 01 02, and `m 2   ` with `1+a+1` 04.
    assert_eq!(arguments("1,2"), some(&["1", "2"]));
    assert_eq!(arguments("  2   "), some(&["2"]));
    assert_eq!(arguments(" a b , c"), some(&["a b", "c"]));
    // An empty argument: `m ,2` warned "empty value".
    assert_eq!(arguments(",2"), some(&["", "2"]));
    assert_eq!(arguments(""), some(&[""]));
}

#[test]
fn angle_brackets_hold_commas_only_at_the_start() {
    // `m <1,2>` gave 01 02, and `m <1!>2,3>` the text `1>2,3`.
    assert_eq!(arguments("<1,2>"), some(&["1,2"]));
    assert_eq!(arguments("<1!>2,3>"), some(&["1>2,3"]));
    assert_eq!(arguments("<a!!b>"), some(&["a!b"]));
    assert_eq!(arguments("<a!b>"), some(&["a!b"]));
    // Blanks inside the brackets are kept, as `dstStopTrim` keeps them.
    assert_eq!(arguments("<x > "), some(&["x "]));
    // Text after the closing bracket joins the argument.
    assert_eq!(arguments("<1> +2"), some(&["1 +2"]));
    // Elsewhere `<` is text: `m 1<2,3` gave ff 03.
    assert_eq!(arguments("1<2,3"), some(&["1<2", "3"]));
    // `>` ends the argument even inside quotes: `m <"x>y">` failed.
    assert_eq!(arguments("<\"x>y\">"), [None]);
    assert_eq!(arguments("<1"), [None]);
}

#[test]
fn strings_keep_their_quotes_and_escapes() {
    // `m "x,y"` gave 78 2c 79, `m "a\"b"` 61 22 62, and `m 'a''b'` 61 27
    // 62.
    assert_eq!(arguments("\"x,y\""), some(&["\"x,y\""]));
    assert_eq!(arguments("\"a\\\"b\""), some(&["\"a\\\"b\""]));
    assert_eq!(arguments("'a''b'"), some(&["'a''b'"]));
    // So a comma after `''` stays inside: `m 'a'',b'` gave 61 27 2c 62.
    assert_eq!(arguments("'a'',b'"), some(&["'a'',b'"]));
    // Blanks inside a string are kept even at its end.
    assert_eq!(arguments("\"a \" "), some(&["\"a \""]));
    // A string left open fails: `DEFARRAY arr "x` was a syntax error.
    assert_eq!(arguments("\"x"), [None]);
    assert_eq!(arguments("'x"), [None]);
}

#[test]
fn an_apostrophe_between_digits_groups_them() {
    // `m 1'000, 2` gave e8 03 02.
    assert_eq!(arguments("1'000, 2"), some(&["1'000", "2"]));
    assert_eq!(arguments("$FF'FF"), some(&["$FF'FF"]));
    // Otherwise it starts a string.
    assert_eq!(arguments("x'a,b'"), some(&["x'a,b'"]));
    assert_eq!(arguments("1'z'"), some(&["1'z'"]));
}

#[test]
fn a_double_comma_ends_a_call_but_not_a_list() {
    // `m 1,,3` had "Not enough arguments", while `m 1, ,3` passed an
    // empty one and `DEFARRAY arr 1,,3` had three items.
    assert_eq!(comma(b",,3", 0), None);
    assert_eq!(comma(b" , ,3", 0), Some(2));
    assert_eq!(any_comma(b",,3", 0), Some(1));
    assert_eq!(any_comma(b" x", 0), None);
    assert_eq!(comma(b"", 0), None);
}
