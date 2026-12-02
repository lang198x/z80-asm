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
