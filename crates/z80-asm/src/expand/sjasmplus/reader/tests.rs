use std::collections::HashMap;

use proptest::prelude::*;

use super::*;

/// A reader over `files`, where `main.asm` is the root, that records every
/// path the loader is asked for.
fn reader<'f>(
    files: &'f HashMap<&str, &str>,
    paths: &[&str],
    asked: &'f std::cell::RefCell<Vec<String>>,
) -> Reader<impl FnMut(&str) -> Option<String> + 'f> {
    let root = files.get("main.asm").copied().unwrap_or("");
    Reader::new(
        "main.asm",
        root,
        paths.iter().map(|&p| p.to_owned()).collect(),
        move |path| {
            asked.borrow_mut().push(path.to_owned());
            files.get(path).map(|&text| text.to_owned())
        },
    )
}

/// Each segment's text and what ended it, reading every file to its end and
/// running each `include` segment as SjASMPlus's `INCLUDE` would.
fn run(files: &[(&str, &str)], paths: &[&str]) -> (Vec<String>, Vec<String>, Vec<String>) {
    let files: HashMap<&str, &str> = files.iter().copied().collect();
    let asked = std::cell::RefCell::new(Vec::new());
    let mut reader = reader(&files, paths, &asked);
    let mut seen = Vec::new();
    loop {
        while let Some(segment) = reader.next() {
            let file = &reader.files()[segment.file.get() as usize];
            let text = segment
                .range
                .slice(&file.text)
                .expect("a segment lies in its file")
                .to_owned();
            seen.push(describe(&text, segment));
            let trimmed = text.trim_start();
            if let Some(rest) = trimmed.strip_prefix("include") {
                let at = Span::new(TextId::File(segment.file), segment.range);
                match file_name(rest) {
                    Ok((name, _)) => reader.include(&name, at),
                    Err(message) => seen.push(format!("error: {message}")),
                }
            }
        }
        if !reader.leave() {
            break;
        }
    }
    let problems = reader
        .diagnostics()
        .iter()
        .map(|(text, d)| match text {
            TextId::File(file) => format!("file {} {}", file.get(), d.message()),
            TextId::Expansion(_) => format!("expansion {}", d.message()),
        })
        .collect();
    drop(reader);
    (seen, problems, asked.into_inner())
}

fn describe(text: &str, segment: Segment) -> String {
    let mut out = String::new();
    if segment.after_colon {
        out.push_str(": ");
    }
    if segment.comment_depth > 0 {
        out.push_str(&format!("/*{} ", segment.comment_depth));
    }
    if segment.size_tag {
        out.push_str("tag ");
    }
    out.push_str(&format!("{text:?}"));
    out
}

/// The segments of one file, with nothing included.
fn segments(text: &str) -> Vec<String> {
    run(&[("main.asm", text)], &[]).0
}

#[test]
fn a_line_splits_at_colons_outside_strings_and_comments() {
    // Measured on SjASMPlus 1.24.0: each of these assembles as the segments
    // shown read, one statement each.
    let cases: &[(&str, &[&str])] = &[
        (" nop : ret", &[r#"" nop ""#, r#": " ret""#]),
        (" nop:ret", &[r#"" nop""#, r#": "ret""#]),
        (" nop : : ret", &[r#"" nop ""#, r#": " ""#, r#": " ret""#]),
        (" db \":\", 1", &[r#"" db \":\", 1""#]),
        (" db ':', 1", &[r#"" db ':', 1""#]),
        (
            " db \"\\\":\" : nop",
            &[r#"" db \"\\\":\" ""#, r#": " nop""#],
        ),
        (" db 1 /* : nop */", &[r#"" db 1 /* : nop */""#]),
        (" nop ; c : ret", &[r#"" nop ; c : ret""#]),
        (" nop // c : ret", &[r#"" nop // c : ret""#]),
        // A quote straight after a letter or digit opens no string.
        (" ex af,af':nop", &[r#"" ex af,af'""#, r#": "nop""#]),
        // An unclosed string stops at the line ending.
        (" db \"a:b\n nop", &[r#"" db \"a:b""#, r#"" nop""#]),
    ];
    for (text, expected) in cases {
        assert_eq!(segments(text), *expected, "{text:?}");
    }
}

#[test]
fn a_label_in_column_0_keeps_its_colon() {
    let cases: &[(&str, &[&str])] = &[
        ("lbl: nop : ret", &[r#""lbl: nop ""#, r#": " ret""#]),
        ("lbl:nop", &[r#""lbl:nop""#]),
        // `lbl+1:` is an offset label, but only one digit is part of it.
        (
            "lbl+1: ld b,5 : dw lbl",
            &[r#""lbl+1: ld b,5 ""#, r#": " dw lbl""#],
        ),
        ("lbl+*: ld b,5", &[r#""lbl+*: ld b,5""#]),
        ("lbl+12: ld b,5", &[r#""lbl+12""#, r#": " ld b,5""#]),
        ("1: nop", &[r#""1: nop""#]),
        (".loop: djnz .loop", &[r#"".loop: djnz .loop""#]),
        // Indented, it is not a label, so the colon splits.
        (" lbl: nop", &[r#"" lbl""#, r#": " nop""#]),
        // `>` after indentation marks a label, and the colon after `>` is
        // in column 0.
        ("   >lbl: nop", &[r#""   >lbl: nop""#]),
        ("  >: db 1", &[r#""  >: db 1""#]),
        // A colon in column 0 does not split.
        (":nop", &[r#"":nop""#]),
    ];
    for (text, expected) in cases {
        assert_eq!(segments(text), *expected, "{text:?}");
    }
}

#[test]
fn lines_end_at_lf_cr_and_their_pairs() {
    assert_eq!(
        segments(" db 1\n db 2\r db 3\r\n db 4\n\r db 5"),
        [
            r#"" db 1""#,
            r#"" db 2""#,
            r#"" db 3""#,
            r#"" db 4""#,
            r#"" db 5""#
        ]
    );
    assert_eq!(segments("\n\n"), [r#""""#, r#""""#]);
    assert!(segments("").is_empty());
    // A colon at the end of the file starts no further segment.
    assert_eq!(segments(" db 1 :"), [r#"" db 1 ""#]);
}

#[test]
fn a_backslash_before_a_line_ending_joins_the_lines() {
    let cases: &[(&str, &[&str])] = &[
        (" db 1,\\\n 2", &[r#"" db 1,\\\n 2""#]),
        (
            " db 1,\\\r\n 2 : nop",
            &[r#"" db 1,\\\r\n 2 ""#, r#": " nop""#],
        ),
        // Only right before the line ending.
        (" db 1 \\ 2", &[r#"" db 1 \\ 2""#]),
        // Not inside a line comment: measured, `db 1 ; c \` then `db 2`
        // gives 01 02.
        (" db 1 ; c \\\n db 2", &[r#"" db 1 ; c \\""#, r#"" db 2""#]),
        // Inside a block comment it does: `db 1 /* c \` then `db 2 */, 3`
        // gives 01 03.
        (
            " db 1 /* c \\\n db 2 */, 3",
            &[r#"" db 1 /* c \\\n db 2 */, 3""#],
        ),
        // A continued label is one label: `ab\` then `cd: db 1 : dw abcd`
        // gives 01 00 00.
        (
            "ab\\\ncd: db 1 : dw abcd",
            &[r#""ab\\\ncd: db 1 ""#, r#": " dw abcd""#],
        ),
    ];
    for (text, expected) in cases {
        assert_eq!(segments(text), *expected, "{text:?}");
    }
}

#[test]
fn block_comments_nest_and_span_lines() {
    assert_eq!(
        segments(" db 1 /* a : b\n c */ : db 2"),
        [r#"" db 1 /* a : b""#, r#"/*1 " c */ ""#, r#": " db 2""#]
    );
    assert_eq!(
        segments(" /* /* */ : */ : nop"),
        [r#"" /* /* */ : */ ""#, r#": " nop""#]
    );
    // A line that starts inside a block comment has no label: measured,
    // `lbl` after the comment closes is read as an instruction.
    assert_eq!(
        segments("/* a\n*/lbl: db 1"),
        [r#""/* a""#, r#"/*1 "*/lbl""#, r#": " db 1""#]
    );
    // A stray close is just text.
    assert_eq!(segments(" */ : nop"), [r#"" */ ""#, r#": " nop""#]);
}

#[test]
fn a_size_tag_is_a_segment_of_its_own() {
    // Measured: ` db 1 :: db 2` gives 01 02.
    assert_eq!(
        segments(" db 1 :: db 2"),
        [r#"" db 1 ""#, r#": tag ":""#, r#": " db 2""#]
    );
    assert_eq!(
        segments(" db 1 :.: db 2"),
        [r#"" db 1 ""#, r#": tag ".:""#, r#": " db 2""#]
    );
    assert_eq!(
        segments(" db 1 ::\n nop"),
        [r#"" db 1 ""#, r#": tag ":""#, r#"" nop""#]
    );
    // A dot after a colon that starts no tag stays in the segment.
    assert_eq!(segments(" nop :.x"), [r#"" nop ""#, r#": ".x""#]);
}

#[test]
fn a_byte_order_mark_is_skipped() {
    assert_eq!(segments("\u{feff} nop"), [r#"" nop""#]);
}

#[test]
fn every_segment_and_its_end_cover_the_file() {
    let text = "lbl: nop : ret ; c\r\n db 1,\\\n 2 /* x\n y */ :: \"a:b\" \n\r:x";
    let files: HashMap<&str, &str> = [("main.asm", text)].into_iter().collect();
    let asked = std::cell::RefCell::new(Vec::new());
    let mut reader = reader(&files, &[], &asked);
    assert_eq!(rebuild(&mut reader, text), text);
}

/// Joins every segment of the root and what ended it.
fn rebuild(reader: &mut Reader<impl FnMut(&str) -> Option<String>>, text: &str) -> String {
    let mut out = String::new();
    if text.starts_with(BOM) {
        out.push_str(BOM);
    }
    while let Some(segment) = reader.next() {
        out.push_str(segment.range.slice(text).expect("in the file"));
        match segment.end {
            End::LineEnding(range) | End::Colon(range) => {
                out.push_str(range.slice(text).expect("in the file"));
            }
            End::Tag | End::Eof => {}
        }
    }
    out
}

proptest! {
    #[test]
    fn segments_cover_any_text(text in "[ a-z0-9:;/*\"'\\\\>+.\r\n\t]{0,60}") {
        let files: HashMap<&str, &str> = [("main.asm", text.as_str())].into_iter().collect();
        let asked = std::cell::RefCell::new(Vec::new());
        let mut reader = reader(&files, &[], &asked);
        prop_assert_eq!(rebuild(&mut reader, &text), text.clone());
    }
}

#[test]
fn an_include_runs_where_it_is_and_the_line_carries_on() {
    // Measured: ` include "a.asm" : db 2 : db 3` gives 01 02 03.
    let (seen, problems, _) = run(
        &[
            ("main.asm", " include \"a.asm\" : db 2 : db 3\n db 4"),
            ("a.asm", " db 1\n"),
        ],
        &[],
    );
    assert_eq!(
        seen,
        [
            r#"" include \"a.asm\" ""#,
            r#"" db 1""#,
            r#": " db 2 ""#,
            r#": " db 3""#,
            r#"" db 4""#,
        ]
    );
    assert!(problems.is_empty());
}

#[test]
fn an_included_file_starts_fresh() {
    // Measured: a file ending `db 1 :` included before `: db 2`, then
    // `db 3`, gives 01 02 03. The included file's last colon starts nothing.
    let (seen, _, _) = run(
        &[
            ("main.asm", " include \"colon.asm\" : db 2\n db 3"),
            ("colon.asm", "lbl: db 1 :"),
        ],
        &[],
    );
    assert_eq!(
        seen,
        [
            r#"" include \"colon.asm\" ""#,
            r#""lbl: db 1 ""#,
            r#": " db 2""#,
            r#"" db 3""#,
        ]
    );
}

#[test]
fn a_block_comment_left_open_by_an_include_stays_open() {
    // Measured: an included ` db 1 /* open`, then ` db 2 */ db 3` and
    // ` db 4`, gives 01 03 04.
    let (seen, problems, _) = run(
        &[
            ("main.asm", " include \"open.asm\"\n db 2 */ db 3\n db 4"),
            ("open.asm", " db 1 /* open\n"),
        ],
        &[],
    );
    assert_eq!(
        seen,
        [
            r#"" include \"open.asm\"""#,
            r#"" db 1 /* open""#,
            r#"/*1 " db 2 */ db 3""#,
            r#"" db 4""#,
        ]
    );
    assert!(problems.is_empty());
}

#[test]
fn an_include_while_a_block_comment_is_open_is_refused() {
    // Measured: ` include "a.asm" /* open` is SjASMPlus's internal error
    // 'block comment'.
    let (seen, problems, asked) = run(
        &[
            ("main.asm", " include \"a.asm\" /* open\n db 2 */ db 3"),
            ("a.asm", " db 1"),
        ],
        &[],
    );
    assert_eq!(seen.len(), 2);
    assert_eq!(
        problems,
        ["file 0 an INCLUDE cannot run while a block comment is open"]
    );
    assert!(asked.is_empty());
}

#[test]
fn a_quoted_name_is_found_beside_the_includer_then_in_the_paths() {
    // Measured with `-Ip1 -Ip2`: `"a.asm"` finds the one beside main.asm,
    // `<a.asm>` the one in p2, and `"only.asm"`, in both paths, p2's.
    let files = [
        ("a.asm", " db 1"),
        ("p1/a.asm", " db 3"),
        ("p2/a.asm", " db 4"),
        ("p1/only.asm", " db 5"),
        ("p2/only.asm", " db 6"),
    ];
    let cases = [
        (" include \"a.asm\"", " db 1", vec!["a.asm"]),
        (" include <a.asm>", " db 4", vec!["p2/a.asm"]),
        (
            " include \"only.asm\"",
            " db 6",
            vec!["only.asm", "p2/only.asm"],
        ),
    ];
    for (main, body, expected_asked) in cases {
        let mut all = files.to_vec();
        all.push(("main.asm", main));
        let (seen, problems, asked) = run(&all, &["p1", "p2"]);
        assert_eq!(seen[1], format!("{body:?}"), "{main}");
        assert!(problems.is_empty(), "{main}");
        assert_eq!(asked, expected_asked, "{main}");
    }
}

#[test]
fn an_angled_name_falls_back_to_the_includers_directory() {
    // Measured with `--inc`, which empties the paths: `<a.asm>` still finds
    // the one beside main.asm.
    let (seen, problems, asked) = run(&[("main.asm", " include <a.asm>"), ("a.asm", " db 1")], &[]);
    assert_eq!(seen[1], r#"" db 1""#);
    assert!(problems.is_empty());
    assert_eq!(asked, ["a.asm"]);
}

#[test]
fn a_nested_include_looks_beside_its_own_file() {
    // Measured: `sub/inc.asm` holding `include "a.asm"` finds `sub/a.asm`.
    let (seen, _, asked) = run(
        &[
            ("main.asm", " include \"sub/inc.asm\""),
            ("sub/inc.asm", " include \"a.asm\""),
            ("a.asm", " db 1"),
            ("sub/a.asm", " db 2"),
        ],
        &["."],
    );
    assert_eq!(seen[2], r#"" db 2""#);
    assert_eq!(asked, ["sub/inc.asm", "sub/a.asm"]);
}

#[test]
fn names_resolve_dots_and_absolute_paths() {
    let (seen, _, asked) = run(
        &[
            (
                "main.asm",
                " include \"./sub/../a.asm\"\n include \"/abs/b.asm\"",
            ),
            ("a.asm", " db 1"),
            ("/abs/b.asm", " db 2"),
        ],
        &[],
    );
    assert_eq!(seen[1], r#"" db 1""#);
    assert_eq!(seen[3], r#"" db 2""#);
    assert_eq!(asked, ["a.asm", "/abs/b.asm"]);
    assert_eq!(join("..", "a.asm"), "../a.asm");
    assert_eq!(join("x/y", "../../../a"), "../a");
    assert_eq!(join("/", "a"), "/a");
    assert!(is_absolute("C:/x.asm"));
    assert!(!is_absolute("x.asm"));
}

#[test]
fn a_missing_or_empty_name_is_reported() {
    // Measured: "opening file: nope.asm", and "[INCLUDE] empty filename"
    // for `""`, `"sub/"` and nothing at all.
    let cases = [
        (" include \"nope.asm\"", "file 0 `nope.asm` was not found"),
        (" include \"\"", "file 0 the file name is empty"),
        (" include \"sub/\"", "file 0 the file name is empty"),
        (" include", "file 0 the file name is empty"),
        (
            " include \"/abs/nope.asm\"",
            "file 0 `/abs/nope.asm` was not found",
        ),
    ];
    for (main, expected) in cases {
        let (_, problems, _) = run(&[("main.asm", main)], &[]);
        assert_eq!(problems, [expected], "{main}");
    }
}

#[test]
fn includes_nest_20_deep() {
    // Measured: a chain of 20 includes below the root assembles; 21 gives
    // "Over 20 files nested".
    for (depth, expected) in [(20, 0), (21, 1)] {
        let names: Vec<String> = (0..=depth).map(|i| format!("f{i}.asm")).collect();
        let texts: Vec<String> = (0..depth)
            .map(|i| format!(" include \"f{}.asm\"", i + 1))
            .chain([" db 255".to_owned()])
            .collect();
        let mut files: Vec<(&str, &str)> = names
            .iter()
            .zip(&texts)
            .map(|(n, t)| (n.as_str(), t.as_str()))
            .collect();
        files.push(("main.asm", texts[0].as_str()));
        let (_, problems, _) = run(&files, &[]);
        assert_eq!(problems.len(), expected, "{depth}");
    }
    // A file that includes itself stops there too.
    let (_, problems, _) = run(&[("main.asm", " include \"main.asm\"")], &[]);
    assert_eq!(problems, ["file 20 includes nest more than 20 deep"]);
}

#[test]
fn inclusions_are_capped() {
    // Each file includes itself twice, which would open about a million.
    let (_, problems, _) = run(
        &[("main.asm", " include \"main.asm\"\n include \"main.asm\"")],
        &[],
    );
    assert!(
        problems
            .iter()
            .any(|p| p.ends_with("more than 4096 files are included"))
    );
}

#[test]
fn file_names_take_every_delimiter() {
    // Measured: bare, quoted, apostrophes and `..` joins all find a.asm;
    // `"a"".asm"` stops after `"a"`.
    let cases = [
        (" a.asm", "a.asm", Delimiter::None, 6),
        (" a.asm ; c", "a.asm", Delimiter::None, 6),
        ("\"a.asm\"", "a.asm", Delimiter::Quotes, 7),
        ("'a.asm'", "a.asm", Delimiter::Apostrophes, 7),
        ("<a.asm>", "a.asm", Delimiter::Angles, 7),
        ("\"a\"..\".asm\"", "a.asm", Delimiter::Quotes, 11),
        ("\"sub/\" .. <a.asm>", "sub/a.asm", Delimiter::Angles, 17),
        ("\"a\"\".asm\"", "a", Delimiter::Quotes, 3),
        ("\"sub\\a.asm\"", "sub/a.asm", Delimiter::Quotes, 11),
        ("", "", Delimiter::None, 0),
    ];
    for (text, name, delimiter, len) in cases {
        let (got, used) = file_name(text).expect("closed");
        assert_eq!(
            (got.name.as_str(), got.delimiter, used),
            (name, delimiter, len),
            "{text:?}"
        );
    }
    assert_eq!(
        file_name("\"a.asm"),
        Err("the file name has no closing \"".to_owned())
    );
    assert_eq!(
        file_name("<a.asm"),
        Err("the file name has no closing >".to_owned())
    );
}

#[test]
fn the_reader_reports_its_position() {
    let files: HashMap<&str, &str> = [("main.asm", " include \"a.asm\""), ("a.asm", " nop")]
        .into_iter()
        .collect();
    let asked = std::cell::RefCell::new(Vec::new());
    let mut reader = reader(&files, &[], &asked);
    assert_eq!(reader.depth(), 0);
    let first = reader.next().expect("one segment");
    reader.include(
        &FileName {
            name: "a.asm".to_owned(),
            written: "a.asm".to_owned(),
            delimiter: Delimiter::Quotes,
        },
        Span::new(TextId::File(FileId::new(0)), first.range),
    );
    assert_eq!(reader.depth(), 1);
    assert_eq!(reader.current(), Some(FileId::new(1)));
    let file = &reader.files()[1];
    assert_eq!(file.path, "a.asm");
    assert_eq!(
        file.included_at,
        Some(Span::new(TextId::File(FileId::new(0)), first.range))
    );
    assert!(reader.next().is_some());
    assert!(reader.next().is_none());
    assert!(reader.leave());
    assert!(reader.next().is_none());
    assert!(!reader.leave());
    assert_eq!(reader.current(), None);
    assert!(reader.next().is_none());
}
