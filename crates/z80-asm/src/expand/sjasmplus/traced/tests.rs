use lang198x_syntax::{FileId, Origin, Span, TextId, TextRange, TextSize};

use super::*;

fn span(file: u32, start: u32, end: u32) -> Span {
    Span::new(
        TextId::File(FileId::new(file)),
        TextRange::new(TextSize::new(start), TextSize::new(end)).expect("ordered"),
    )
}

fn source(text: &str, file: u32, start: u32) -> Traced {
    let mut traced = Traced::default();
    let end = start + u32::try_from(text.len()).expect("short");
    traced.push_copied(text, span(file, start, end), |from| Origin::Source { from });
    traced
}

#[test]
fn copied_bytes_join_into_pieces_while_they_follow_on() {
    let mut text = source("ab", 0, 0);
    text.push_range(&source("cd", 0, 2), 0, 2);
    text.push_range(&source("ef", 0, 9), 0, 2);
    text.push_range(&source("g", 1, 4), 0, 1);
    assert_eq!(text.text(), "abcdefg");
    assert_eq!(
        text.pieces(),
        [
            (
                0..4,
                Origin::Source {
                    from: span(0, 0, 4)
                }
            ),
            (
                4..6,
                Origin::Source {
                    from: span(0, 9, 11)
                }
            ),
            (
                6..7,
                Origin::Source {
                    from: span(1, 4, 5)
                }
            ),
        ]
    );
}

#[test]
fn a_value_becomes_an_expansion_at_its_call_site() {
    let site = span(0, 3, 4);
    let mut made = Traced::default();
    let inputs = span(2, 0, 1);
    made.push_made(
        "9",
        Origin::Synthesised {
            inputs,
            call_site: inputs,
        },
    );
    let mut value = source("12", 1, 0);
    value.push_range(&made, 0, 1);
    let mut text = Traced::default();
    text.push_value(&value, site, 100);
    assert_eq!(
        text.pieces(),
        [
            (
                0..2,
                Origin::Expanded {
                    from: span(1, 0, 2),
                    call_site: site
                }
            ),
            (
                2..3,
                Origin::Synthesised {
                    inputs,
                    call_site: site
                }
            ),
        ]
    );
    // An expansion at another call site starts a new piece.
    text.push_value(&value, span(0, 7, 8), 100);
    assert_eq!(text.pieces().len(), 4);
    // The limit stops the copy.
    let mut short = Traced::default();
    short.push_value(&value, site, 2);
    assert_eq!(short.text(), "12");
}

#[test]
fn included_bytes_join_only_from_the_same_site() {
    let mut text = Traced::default();
    let site = span(0, 0, 3);
    text.push_copied("ab", span(1, 0, 2), |from| Origin::Included { from, site });
    text.push_copied("c", span(1, 2, 3), |from| Origin::Included {
        from,
        site: span(0, 5, 6),
    });
    assert_eq!(text.pieces().len(), 2);
}

#[test]
fn an_anchor_covers_where_the_bytes_were_written() {
    let mut text = source("ab", 0, 4);
    text.push_range(&source("c", 1, 0), 0, 1);
    assert_eq!(text.anchor(0, 2), Some(span(0, 4, 6)));
    assert_eq!(text.anchor(0, 3), Some(span(0, 4, 6)));
    assert_eq!(text.anchor(2, 3), Some(span(1, 0, 1)));
    assert_eq!(text.anchor(5, 6), None);
}

#[test]
fn bytes_past_the_end_read_as_zero_and_text_stays_valid() {
    let mut text = source("é", 0, 0);
    assert_eq!(text.byte(5), 0);
    assert_eq!(text.slice(0, 1), "");
    assert_eq!(text.rest(0), "é");
    text.truncate(1);
    assert_eq!(text.text(), "");
    assert_eq!(text.rest(0), "");
    text.trim_to_valid();
    assert!(text.is_empty());
    text.set_byte(9, b'x');
    assert!(text.is_empty());
}

#[test]
fn made_bytes_from_one_place_are_one_piece() {
    let at = span(0, 2, 13);
    let mut text = Traced::default();
    text.push_made(
        "12",
        Origin::Synthesised {
            inputs: at,
            call_site: at,
        },
    );
    text.push_made(
        "3",
        Origin::Synthesised {
            inputs: span(0, 20, 31),
            call_site: at,
        },
    );
    assert_eq!(text.pieces().len(), 2);
    assert_eq!(text.pieces()[0].0, 0..2);
}
