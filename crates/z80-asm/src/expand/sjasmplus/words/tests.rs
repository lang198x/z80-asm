use super::*;

#[test]
fn a_word_is_all_lower_or_all_upper_case_and_stands_alone() {
    for text in [
        "endif",
        "ENDIF",
        "endif x",
        "endif\t",
        "endif;c",
        "endif//c",
        "endif/*c*/",
    ] {
        assert!(word_at(text.as_bytes(), 0, "endif"), "{text:?}");
    }
    for text in ["EndIf", "endifx", "endif/x", "endif.", "endi", "ENDif"] {
        assert!(!word_at(text.as_bytes(), 0, "endif"), "{text:?}");
    }
    assert!(word_at(b"  else", 2, "else"));
}

#[test]
fn labels_start_with_a_letter_or_underscore() {
    assert!(is_label_start(b"a", 0, false));
    assert!(is_label_start(b"_", 0, false));
    assert!(!is_label_start(b"1", 0, false));
    assert!(!is_label_start(b".a", 0, false));
    assert!(is_label_start(b".a", 0, true));
    assert!(is_label_start(b"@a", 0, true));
    assert!(!is_label_start(b".1", 0, true));
    assert!(!is_label_start(b"", 0, true));
}

#[test]
fn an_identifier_follows_any_blanks() {
    assert_eq!(identifier(b"  abc def", 0), Some((2, 5)));
    assert_eq!(identifier(b".x.y? z", 0), Some((0, 5)));
    assert_eq!(identifier(b" 1x", 0), None);
    assert_eq!(identifier(b"", 0), None);
    assert_eq!(skip_blanks(b" \t x", 0), 3);
    assert!(is_blank(b'\n'));
    assert!(!is_blank(0));
    assert!(is_label_char(b'#'));
    assert!(!is_label_char(b'+'));
}
