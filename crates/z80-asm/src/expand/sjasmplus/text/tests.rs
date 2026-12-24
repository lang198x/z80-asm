//! SjASMPlus's string reading, beside the measured tables that check it
//! through expressions and data.

use super::*;

#[test]
fn a_string_must_be_whole() {
    assert_eq!(bytes(r#""ab""#), Some(b"ab".to_vec()));
    assert_eq!(bytes(r#""a\""#), None);
    assert_eq!(bytes(r#""a\"#), None);
    assert_eq!(bytes("'a"), None);
    assert_eq!(bytes(r#""a"b"#), None);
}

#[test]
fn a_value_keeps_the_last_four_bytes_signed() {
    assert_eq!(packed(b""), 0);
    assert_eq!(packed(b"ab"), 0x6162);
    assert_eq!(packed(b"abcde"), 0x6263_6465);
    assert_eq!(packed(&[0xF0, 0x9F, 0x98, 0x80]), -0x0F60_6780);
}

#[test]
fn each_unknown_escape_is_found_at_its_backslash() {
    // Measured: `"\q\z"` warns twice, `"\x41"` and `"\Q"` once, `'\q'` not
    // at all, and an unterminated `"a\` once.
    assert_eq!(unknown_escapes(r#""\q\z""#), [1, 3]);
    assert_eq!(unknown_escapes(r#""\x41""#), [1]);
    assert_eq!(unknown_escapes(r#""\Q""#), [1]);
    assert_eq!(unknown_escapes(r#""a\"#), [2]);
    assert_eq!(unknown_escapes(r"'\q'"), Vec::<usize>::new());
    assert_eq!(unknown_escapes(r#""\n\\\"\?""#), Vec::<usize>::new());
}

#[test]
fn a_byte_that_is_not_utf_8_is_itself() {
    let read = |bytes: &[u8]| super::bytes(&crate::source_bytes::text(bytes));
    assert_eq!(read(b"\"caf\xe9\""), Some(b"caf\xe9".to_vec()));
    assert_eq!(read(b"'\xe9'"), Some(vec![0xE9]));
    assert_eq!(read(b"\"\\\xe9\""), Some(b"\\\xe9".to_vec()));
}
