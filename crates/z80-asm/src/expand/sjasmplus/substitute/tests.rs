//! Each case was measured on SjASMPlus 1.24.0; the bytes it assembled are
//! in the comments.

use lang198x_syntax::{FileId, Origin, Provenance, Span, TextId, TextRange, TextSize};

use super::*;

/// `text` as written at the start of file `file`.
fn traced_in(file: u32, text: &str) -> Traced {
    let mut traced = Traced::default();
    let range = TextRange::at(TextSize::ZERO, TextSize::of(text).expect("short")).expect("fits");
    traced.push_copied(
        text,
        Span::new(TextId::File(FileId::new(file)), range),
        |from| Origin::Source { from },
    );
    traced
}

fn defines(pairs: &[(&str, &str)]) -> Defines {
    let mut defines = Defines::default();
    for (name, value) in pairs {
        defines.set(name, Value::Text(traced_in(1, value)));
    }
    defines
}

/// Substitutes `line` with `defines`, outside any macro, with array indexes
/// that are plain numbers.
fn run(defines: &mut Defines, line: &str) -> (String, Vec<String>) {
    let mut comments = 0;
    run_with(defines, None, &mut comments, line)
}

fn run_with(
    defines: &mut Defines,
    args: Option<&[(String, Traced)]>,
    comments: &mut u32,
    line: &str,
) -> (String, Vec<String>) {
    let mut provenance = Provenance::new();
    let mut substituter = Substituter {
        provenance: &mut provenance,
        defines,
        args,
        line: 7,
        whole_names: false,
        comments,
        evaluate: |text: &str| {
            let digits = text.trim_start();
            let skipped = text.len() - digits.len();
            let len = digits.bytes().take_while(u8::is_ascii_digit).count();
            digits[..len]
                .parse()
                .ok()
                .map(|value| (value, skipped + len))
        },
    };
    let Substituted {
        text: out,
        problems,
        ..
    } = substituter.substitute(&traced_in(0, line));
    (
        out.text().to_owned(),
        problems.into_iter().map(|p| p.message).collect(),
    )
}

#[test]
fn whole_names_are_not_split_at_underscores() {
    // Measured with `OPT --syntax=s`.
    let mut defines = defines(&[("ab", "1"), ("_x", "2")]);
    let mut comments = 0;
    let mut provenance = Provenance::new();
    let mut substituter = Substituter {
        provenance: &mut provenance,
        defines: &mut defines,
        args: None,
        line: 1,
        whole_names: true,
        comments: &mut comments,
        evaluate: |_: &str| None,
    };
    let line = traced_in(0, "l_ab db ab,ab_c,_x,(ab)");
    let out = substituter.substitute(&line).text;
    assert_eq!(out.text(), "l_ab db 1,ab_c,2,(1)");
}

fn text(defines: &[(&str, &str)], line: &str) -> String {
    let (out, problems) = run(&mut self::defines(defines), line);
    assert!(problems.is_empty(), "{line:?}: {problems:?}");
    out
}

#[test]
fn a_define_replaces_a_whole_name() {
    // `db X` with X defined as 5 gave 05; `db x` was refused: names are
    // case-sensitive.
    assert_eq!(text(&[("X", "5")], " db X"), " db 5");
    assert_eq!(text(&[("X", "5")], " db x"), " db x");
    // A define may stand for an instruction: `OP` gave 00.
    assert_eq!(text(&[("OP", "nop")], " OP"), " nop");
}

#[test]
fn a_name_splits_into_parts_at_underscores() {
    // `X_lbl:` was refused as `5_lbl`, and `db X_1` gave 0x33, `5_1`.
    assert_eq!(text(&[("X", "5")], "X_lbl: db 1"), "5_lbl: db 1");
    assert_eq!(text(&[("X", "5")], " db X_1"), " db 5_1");
    // A part that starts with `_` is tried only at the start of the name:
    // with `_X` defined, `a_X` stayed, and `_X` gave 07.
    assert_eq!(text(&[("_X", "7")], " db a_X"), " db a_X");
    assert_eq!(text(&[("_X", "7")], " db _X"), " db 7");
    // Parts are tried from the first, so the shortest run wins: with `A`
    // and `A_B` both defined, `db A_B` was refused at `1_B`.
    assert_eq!(text(&[("A", "1"), ("A_B", "2")], " db A_B"), " db 1_B");
    // Other label characters do not split a name: `db X.y` read the label
    // `X.y`.
    assert_eq!(text(&[("X", "5")], " db X.y"), " db X.y");
}

#[test]
fn a_name_after_a_digit_is_still_a_name() {
    // `db 1X` gave 0x0f, `15`.
    assert_eq!(text(&[("X", "5")], " db 1X"), " db 15");
}

#[test]
fn strings_are_kept_and_comments_dropped() {
    // `db "X", X` gave 58 05, and `db 1 ; X` gave 01.
    assert_eq!(text(&[("X", "5")], " db \"X\", X"), " db \"X\", 5");
    assert_eq!(text(&[("X", "5")], " db 'X'"), " db 'X'");
    assert_eq!(text(&[("X", "5")], " db \"a\\\"X\""), " db \"a\\\"X\"");
    assert_eq!(text(&[("X", "5")], " db 1 ; X"), " db 1 ");
    assert_eq!(text(&[("X", "5")], " db 1 // X"), " db 1 ");
    // A quote after a letter or digit opens no string.
    assert_eq!(text(&[("X", "5")], " db af'X"), " db af'5");
}

#[test]
fn a_closed_block_comment_leaves_a_space() {
    // `db X/*c*/X` was refused at `5`: it read as `db 5 5`.
    assert_eq!(text(&[("X", "5")], " db X/*c*/X"), " db 5 5");
    assert_eq!(text(&[], " db 1/* /* */ */2"), " db 1 2");
}

#[test]
fn an_open_block_comment_swallows_the_rest_even_on_the_next_pass() {
    // `db X /* open`, then `*/ db 6`, gave only 06: the first pass opened
    // the comment, and the second pass, run because X was replaced, read
    // the whole line inside it.
    let mut defines = defines(&[("X", "5")]);
    let mut comments = 0;
    let (out, _) = run_with(&mut defines, None, &mut comments, " db X /* open");
    assert_eq!(out, "");
    assert_eq!(comments, 1);
    // Without a substitution there is no second pass: `db 5 /* open` gave
    // 05, and `*/ db 6` after it 06.
    let mut comments = 0;
    let (out, _) = run_with(&mut defines, None, &mut comments, " db 5 /* open");
    assert_eq!(out, " db 5 ");
    assert_eq!(comments, 1);
    let (out, _) = run_with(&mut defines, None, &mut comments, " */ db 6");
    assert_eq!(out, "  db 6");
    assert_eq!(comments, 0);
}

#[test]
fn passes_repeat_until_nothing_changes() {
    // `A` defined as `B` and `B` as 3 gave 03.
    assert_eq!(text(&[("A", "B"), ("B", "3")], " db A"), " db 3");
    // Defined as each other, they were refused: "Unable to finish
    // substitutions".
    let (_, problems) = run(&mut defines(&[("A", "B"), ("B", "A")]), " db A");
    assert_eq!(problems, ["substitution did not finish after 31 passes"]);
}

#[test]
fn define_directives_stop_defines_for_the_rest_of_the_line() {
    // `DEFINE Y X` then `db Y` gave 05, so `X` stayed in Y's value, and so
    // it did after `.define`. `Define` in mixed case is no directive:
    // `Define Z X` was refused as `Define Z 5`.
    let d = [("X", "5")];
    assert_eq!(text(&d, " DEFINE Y X"), " DEFINE Y X");
    assert_eq!(text(&d, " define Y X"), " define Y X");
    assert_eq!(text(&d, " Define Z X"), " Define Z 5");
    assert_eq!(text(&d, " .define Y X"), " .define Y X");
    for directive in [
        "DEFINE+",
        "UNDEFINE",
        "DEFARRAY",
        "DEFARRAY+",
        "IFDEF",
        "IFNDEF",
        "MACRO",
    ] {
        let line = format!(" {directive} X");
        assert_eq!(text(&d, &line), line, "{directive}");
    }
    // Only as a whole word: with `DEFINEX` defined as `nop`, `DEFINEX`
    // gave 00.
    assert_eq!(text(&[("DEFINEX", "1"), ("X", "5")], " DEFINEX X"), " 1 5");
    // A comment may follow the word straight away: `IFDEF;X` read as a
    // bare `IFDEF`.
    assert_eq!(text(&d, " IFDEF;X"), " IFDEF");
    assert_eq!(text(&d, " IFDEF/*c*/X"), " IFDEF X");
}

#[test]
fn macro_arguments_come_first_and_survive_define_directives() {
    let mut defines = defines(&[("A", "1")]);
    let args = [("A".to_owned(), traced_in(2, "9"))];
    let mut comments = 0;
    let (out, _) = run_with(&mut defines, Some(&args), &mut comments, " db A");
    assert_eq!(out, " db 9");
    let (out, _) = run_with(&mut defines, Some(&args), &mut comments, " DEFINE B A");
    assert_eq!(out, " DEFINE B 9");
}

#[test]
fn the_counter_and_line_are_made_when_read() {
    // `db __COUNTER__, __COUNTER__, __COUNTER__` gave 00 01 02, and the
    // count carried to the next line.
    let mut defines = Defines::default();
    let (out, _) = run(&mut defines, " db __COUNTER__, __COUNTER__, __COUNTER__");
    assert_eq!(out, " db 0, 1, 2");
    let (out, _) = run(&mut defines, " db __COUNTER__");
    assert_eq!(out, " db 3");
    assert_eq!(text(&[], " db __LINE__"), " db 7");
    // Inside a define directive they are not read: `DEFINE X __COUNTER__`
    // then `db X, X` gave 00 01.
    assert_eq!(text(&[], " DEFINE X __COUNTER__"), " DEFINE X __COUNTER__");
}

#[test]
fn arrays_take_an_index_or_their_size() {
    // `DEFARRAY arr 10, 20, 30`, then `db arr[1], arr[#], arr[ 2 ]`, gave
    // 14 03 1e.
    let mut defines = Defines::default();
    let items = ["10", "20", "30"].map(|item| traced_in(1, item)).to_vec();
    defines.set("arr", Value::Array(items));
    let (out, problems) = run(&mut defines, " db arr[1], arr[#], arr[ 2 ], arr [0]");
    assert_eq!(out, " db 20, 3, 30, 10");
    assert!(problems.is_empty());
    // An index outside the array gives nothing: "index not in 0..<Size-1>
    // range".
    let (out, problems) = run(&mut defines, " db arr[3]");
    assert_eq!(out, " db ");
    assert_eq!(
        problems,
        ["the index 3 is outside `arr`, which has 3 items"]
    );
    // With no `[`, the name stays: "[ARRAY] Expression error".
    let (out, problems) = run(&mut defines, " db arr");
    assert_eq!(out, " db arr");
    assert_eq!(problems, ["`arr` is an array and needs an index in [ ]"]);
    // An index that cannot be worked out yet leaves the text alone, as with
    // `arr[later]` before `later` has a value, which gave 02 once it had.
    let (out, problems) = run(&mut defines, " db arr[later]");
    assert_eq!(out, " db arr[later]");
    assert!(problems.is_empty());
    let (out, _) = run(&mut defines, " db arr[1");
    assert_eq!(out, " db arr[1");
}

#[test]
fn an_underscore_between_blanks_glues_a_substitution_on() {
    // `db X _ Y` gave 0x38, `56`; `db X _ Y _ Z` gave 0x7b, `123`; `db _ X`
    // was refused as `db5`.
    let d = [("X", "5"), ("Y", "6"), ("Z", "3")];
    assert_eq!(text(&d, " db X _ Y"), " db 56");
    assert_eq!(
        text(&[("X", "1"), ("Y", "2"), ("Z", "3")], " db X _ Y _ Z"),
        " db 123"
    );
    assert_eq!(text(&d, " db _ X"), " db5");
    // Without blanks on both sides, or with nothing substituted, it stays:
    // `db X _Y` was refused at `_6`, `db X_ Y` at `_ 6`, and `db 1 _ 2` at
    // `_ 2`.
    assert_eq!(text(&d, " db X _Y"), " db 5 _6");
    assert_eq!(text(&d, " db X_ Y"), " db 5_ 6");
    assert_eq!(text(&d, " db 1 _ 2"), " db 1 _ 2");
    // With nothing to glue on one side, it is an underscore again: `_ X`
    // was refused at the instruction `5`, and `db X _ ` at `_`.
    assert_eq!(text(&d, "_ X"), "_ 5");
    assert_eq!(text(&d, " db X _ "), " db 5 _ ");
    // An array item glues too: `db a[1] _ Y` gave 0x17, `23`.
    let mut defines = defines(&[("Y", "3")]);
    let items = ["1", "2"].map(|item| traced_in(1, item)).to_vec();
    defines.set("a", Value::Array(items));
    assert_eq!(run(&mut defines, " db a[1] _ Y").0, " db 23");
}

#[test]
fn a_dropped_line_comment_is_reported() {
    let mut defines = Defines::default();
    let mut comments = 0;
    let mut provenance = Provenance::new();
    let mut substituter = Substituter {
        provenance: &mut provenance,
        defines: &mut defines,
        args: None,
        line: 1,
        whole_names: false,
        comments: &mut comments,
        evaluate: |_: &str| None,
    };
    for (line, comment) in [
        (" nop ; c", Some("; c")),
        (" nop // c", Some("// c")),
        (" nop", None),
        (" db \";\"", None),
    ] {
        assert_eq!(
            substituter
                .substitute(&traced_in(0, line))
                .line_comment
                .as_deref(),
            comment,
            "{line:?}"
        );
    }
}

#[test]
fn a_blank_line_becomes_empty() {
    assert_eq!(text(&[], "   "), "");
    assert_eq!(text(&[], " ; only a comment"), "");
}

#[test]
fn a_line_stops_growing_at_2048_bytes() {
    // Ten defines that each doubled the line were refused: "line too long
    // after macro expansion".
    let mut pairs = vec![("K", "1".to_owned())];
    let names = ["A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K"];
    for pair in names.windows(2) {
        pairs.push((pair[0], format!("{} {}", pair[1], pair[1])));
    }
    let pairs: Vec<(&str, &str)> = pairs.iter().map(|(n, v)| (*n, v.as_str())).collect();
    let (out, problems) = run(&mut defines(&pairs), " db A");
    assert!(out.len() <= LINE_MAX, "{}", out.len());
    assert!(
        problems.iter().any(|p| p.contains("longer than 2048")),
        "{problems:?}"
    );
}

fn span(text: TextId, start: u32, end: u32) -> Span {
    Span::new(
        text,
        TextRange::new(TextSize::new(start), TextSize::new(end)).expect("ordered"),
    )
}

fn file(id: u32) -> TextId {
    TextId::File(FileId::new(id))
}

#[test]
fn each_pass_that_changes_the_line_is_an_expansion() {
    let mut provenance = Provenance::new();
    let mut defines = defines(&[("X", "55")]);
    let mut comments = 0;
    let mut substituter = Substituter {
        provenance: &mut provenance,
        defines: &mut defines,
        args: None,
        line: 1,
        whole_names: false,
        comments: &mut comments,
        evaluate: |_: &str| None,
    };
    let out = substituter.substitute(&traced_in(0, " db X,1")).text;
    assert_eq!(out.text(), " db 55,1");
    // The first pass changed the line, so it is an expansion; the second
    // changed nothing and copies it.
    let first = TextId::Expansion(lang198x_syntax::ExpansionId::new(0));
    assert_eq!(
        out.pieces(),
        [(
            0..8,
            Origin::Source {
                from: span(first, 0, 8)
            }
        )]
    );
    let expansion = provenance
        .get(lang198x_syntax::ExpansionId::new(0))
        .expect("added");
    let whole = TextRange::new(TextSize::ZERO, TextSize::new(8)).expect("ordered");
    let pieces: Vec<_> = expansion.pieces(whole).collect();
    assert_eq!(
        pieces,
        [
            (
                TextRange::new(TextSize::new(0), TextSize::new(4)).expect("ordered"),
                Origin::Source {
                    from: span(file(0), 0, 4)
                }
            ),
            (
                TextRange::new(TextSize::new(4), TextSize::new(6)).expect("ordered"),
                Origin::Expanded {
                    from: span(file(1), 0, 2),
                    call_site: span(file(0), 4, 5)
                }
            ),
            (
                TextRange::new(TextSize::new(6), TextSize::new(8)).expect("ordered"),
                Origin::Source {
                    from: span(file(0), 5, 7)
                }
            ),
        ]
    );
    // A line that needs no substitution adds nothing.
    let mut substituter = Substituter {
        provenance: &mut provenance,
        defines: &mut defines,
        args: None,
        line: 1,
        whole_names: false,
        comments: &mut comments,
        evaluate: |_: &str| None,
    };
    let out = substituter.substitute(&traced_in(0, " nop")).text;
    assert_eq!(
        out.pieces(),
        [(
            0..4,
            Origin::Source {
                from: span(file(0), 0, 4)
            }
        )]
    );
    assert!(
        provenance
            .get(lang198x_syntax::ExpansionId::new(1))
            .is_none()
    );
}

#[test]
fn a_value_inside_a_value_keeps_every_step() {
    // `A` is `B`, written in file 1, and `B` is `3`, written in file 2.
    let mut provenance = Provenance::new();
    let mut defines = Defines::default();
    defines.set("A", Value::Text(traced_in(1, "B")));
    defines.set("B", Value::Text(traced_in(2, "3")));
    let mut comments = 0;
    let mut substituter = Substituter {
        provenance: &mut provenance,
        defines: &mut defines,
        args: None,
        line: 1,
        whole_names: false,
        comments: &mut comments,
        evaluate: |_: &str| None,
    };
    let out = substituter.substitute(&traced_in(0, " db A")).text;
    assert_eq!(out.text(), " db 3");
    let three = out.anchor(4, 5).expect("written somewhere");
    // The `3` was written as `B`'s value, and brought in where `B` stood,
    // which was brought in where `A` was written.
    assert_eq!(provenance.trace(three), Some(span(file(2), 0, 1)));
    let first = TextId::Expansion(lang198x_syntax::ExpansionId::new(0));
    assert_eq!(
        provenance.sites(three),
        [span(first, 4, 5), span(file(0), 4, 5)]
    );
}

#[test]
fn a_glueing_underscore_shows_as_itself_in_each_pass() {
    // `db X _ Y`: the first pass marks the `_`, the second glues.
    let mut provenance = Provenance::new();
    let mut defines = defines(&[("X", "5"), ("Y", "6")]);
    let mut comments = 0;
    let mut substituter = Substituter {
        provenance: &mut provenance,
        defines: &mut defines,
        args: None,
        line: 1,
        whole_names: false,
        comments: &mut comments,
        evaluate: |_: &str| None,
    };
    let out = substituter.substitute(&traced_in(0, " db X _ Y")).text;
    assert_eq!(out.text(), " db 56");
    let first = provenance
        .get(lang198x_syntax::ExpansionId::new(0))
        .expect("added");
    assert_eq!(first.text(), " db 5 _ 6");
}

#[test]
fn defines_can_be_removed() {
    let mut defines = defines(&[("X", "5")]);
    assert!(defines.remove("X"));
    assert!(!defines.remove("X"));
    assert!(defines.get("X").is_none());
}

proptest::proptest! {
    /// Any text substitutes without panicking into valid text no longer than
    /// the limit, whose pieces cover it, each copied piece as long as its
    /// span.
    #[test]
    fn any_text_substitutes(text in "([AXY_ab1/*;\"'\\[\\]#.]| |__COUNTER__|DEFINE|é){0,40}") {
        let mut defines = defines(&[("X", "5"), ("Y", "X _ X"), ("A", "B_B")]);
        defines.set("a", Value::Array(vec![traced_in(1, "7")]));
        let mut comments = 0;
        let (out, _) = run_with(&mut defines, None, &mut comments, &text);
        let mut provenance = Provenance::new();
        let mut substituter = Substituter {
            provenance: &mut provenance,
            defines: &mut defines,
            args: None,
            line: 1,
            whole_names: false,
            comments: &mut comments,
            evaluate: |_: &str| Some((0, 0)),
        };
        let traced = substituter.substitute(&traced_in(0, &text)).text;
        proptest::prop_assert!(out.len() <= LINE_MAX + 8);
        let mut covered = 0;
        for (range, origin) in traced.pieces() {
            proptest::prop_assert_eq!(range.start, covered);
            covered = range.end;
            if let Some(from) = origin.copied_from() {
                proptest::prop_assert_eq!(from.range().len().to_usize(), range.len());
            }
        }
        proptest::prop_assert_eq!(covered, traced.text().len());
        // Every piece traces through the passes to a file, or was made.
        for (range, origin) in traced.pieces() {
            if let Some(from) = origin.copied_from() {
                let traced_to = provenance.trace(from);
                proptest::prop_assert!(
                    traced_to.is_some() || matches!(from.text(), TextId::Expansion(_)),
                    "{:?} at {:?}", origin, range
                );
            }
        }
    }
}

#[test]
fn a_define_that_grows_itself_stops_at_the_limit() {
    // Each pass doubles the name, until the line reaches 2048 bytes and the
    // 31 passes run out.
    let (out, problems) = run(&mut defines(&[("A", "A_A")]), " db A");
    assert!(out.len() <= LINE_MAX);
    assert!(
        problems.iter().any(|p| p.contains("did not finish")),
        "{problems:?}"
    );
}
