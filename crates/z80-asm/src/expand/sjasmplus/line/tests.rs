//! Each case follows `ReadBufLine` in SjASMPlus 1.24.0's `sjio.cpp`, and
//! the measured cases are cited.

use std::rc::Rc;

use lang198x_syntax::{FileId, Origin, Span, TextId, TextRange, TextSize};

use super::super::reader::{End, File, Reader};
use super::*;

/// The lines SjASMPlus builds from `text`, one per segment, with any
/// problems.
fn lines(text: &str) -> Vec<(String, Option<String>)> {
    let mut reader = Reader::new("main.asm", text, Vec::new(), |_: &str| None);
    let mut out = Vec::new();
    while let Some(segment) = reader.next() {
        let file = &reader.files()[0];
        let (line, problem) = line(file, FileId::new(0), &segment);
        out.push((line.text().to_owned(), problem));
    }
    out
}

fn texts(text: &str) -> Vec<String> {
    lines(text).into_iter().map(|(line, _)| line).collect()
}

#[test]
fn a_segment_after_a_colon_starts_with_a_space() {
    assert_eq!(
        texts("lbl: nop:ret : halt"),
        ["lbl: nop", " ret ", "  halt"]
    );
}

#[test]
fn continuations_are_dropped() {
    // `ab\` then `cd: db 1 : dw abcd` gave 01 00 00: one label, `abcd`.
    assert_eq!(texts("ab\\\ncd: db 1"), ["abcd: db 1"]);
    assert_eq!(texts(" db 1,\\\r\n2,\\\n\r3"), [" db 1,2,3"]);
    assert_eq!(texts(" db 1 \\ 2"), [" db 1 \\ 2"]);
}

#[test]
fn indentation_before_a_marked_label_is_dropped() {
    // `   >lbl: nop` defined `lbl`.
    assert_eq!(texts("   >lbl: nop"), ["lbl: nop"]);
    assert_eq!(texts(">lbl nop"), ["lbl nop"]);
    assert_eq!(texts("   nop"), ["   nop"]);
    // Inside a block comment there is no label to mark.
    assert_eq!(texts("/*\n >x */"), ["/*", " >x */"]);
}

#[test]
fn a_size_tag_keeps_its_colons() {
    // ` db 1 :: db 2` gave 01 02.
    assert_eq!(texts(" db 1 :: db 2"), [" db 1 ", "::", "  db 2"]);
    assert_eq!(texts(" db 1 :.: db 2"), [" db 1 ", ":.:", "  db 2"]);
}

#[test]
fn a_line_may_hold_2045_characters() {
    // ` nop ;` padded to 2045 characters assembled; to 2046, "Line too
    // long".
    for (len, long) in [(2045, false), (2046, true)] {
        let text = format!(" nop ;{}", "x".repeat(len - 6));
        let (_, problem) = &lines(&text)[0];
        assert_eq!(problem.is_some(), long, "{len}");
    }
}

#[test]
fn each_byte_keeps_where_it_was_written() {
    let text = " db 1 : x\\\ny";
    let mut reader = Reader::new("main.asm", text, Vec::new(), |_: &str| None);
    let first = reader.next().expect("a segment");
    let second = reader.next().expect("a second");
    assert!(matches!(first.end, End::Colon(_)));
    let file = &reader.files()[0];
    let span = |start: u32, end: u32| {
        Span::new(
            TextId::File(FileId::new(0)),
            TextRange::new(TextSize::new(start), TextSize::new(end)).expect("ordered"),
        )
    };
    let (line, _) = line(file, FileId::new(0), &second);
    assert_eq!(line.text(), "  xy");
    assert_eq!(
        line.pieces(),
        [
            (
                0..1,
                Origin::Synthesised {
                    inputs: span(6, 7),
                    call_site: span(6, 7)
                }
            ),
            (1..3, Origin::Source { from: span(7, 9) }),
            (3..4, Origin::Source { from: span(11, 12) }),
        ]
    );
}

#[test]
fn an_included_files_bytes_say_where_it_was_included() {
    let site = Span::new(
        TextId::File(FileId::new(0)),
        TextRange::new(TextSize::new(1), TextSize::new(5)).expect("ordered"),
    );
    let file = File {
        path: "a.asm".to_owned(),
        text: Rc::from("nop"),
        included_at: Some(site),
    };
    let segment = Segment {
        file: FileId::new(1),
        range: TextRange::new(TextSize::ZERO, TextSize::new(3)).expect("ordered"),
        after_colon: false,
        comment_depth: 0,
        size_tag: false,
        end: End::Eof,
    };
    let (line, _) = line(&file, FileId::new(1), &segment);
    let from = Span::new(TextId::File(FileId::new(1)), segment.range);
    assert_eq!(line.pieces(), [(0..3, Origin::Included { from, site })]);
}

#[test]
fn a_nul_ends_the_line() {
    // Measured: `db 'A\0B'` and `db "A\0B"` are unterminated strings
    // (writing 41), ` nop\0 garbage` is `nop`, and ` db 1,\0 2` lacks an
    // expression.
    assert_eq!(texts(" db 'A\0B'"), [" db 'A"]);
    assert_eq!(texts(" db \"A\0B\""), [" db \"A"]);
    assert_eq!(texts(" nop\0 garbage"), [" nop"]);
    assert_eq!(texts("\0 db 5\n db 6"), ["", " db 6"]);
    // The colon after the NUL still splits: ` nop\0 : db 5` wrote 00 05.
    assert_eq!(texts(" nop\0 : db 5"), [" nop", "  db 5"]);
    // A continuation joins first: ` db 1,\` then `\0 2` lacks an
    // expression on line 2.
    assert_eq!(texts(" db 1,\\\n\0 2"), [" db 1,"]);
}

#[test]
fn a_nul_ends_a_quoted_string_where_it_stands() {
    // `ReadBufLine` stops a string at the NUL without reading it, so the
    // colon after it splits the segment.
    assert_eq!(texts(" db 'A\0: nop'"), [" db 'A", "  nop'"]);
}
