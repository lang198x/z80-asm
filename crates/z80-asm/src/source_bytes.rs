//! Source files as SjASMPlus 1.24.0 reads them: as bytes.
//!
//! A file saved in Latin-1 or a code page is not UTF-8, but SjASMPlus copies
//! such bytes from a string to the output and skips them in a comment. This
//! crate reads source as text, so [`from_bytes`] gives each byte that is not
//! part of a UTF-8 character a stand-in, one of the last 128 characters in
//! Unicode's private planes, and [`to_bytes`] gives the byte back. Should a
//! file hold one of those characters itself, each of its bytes gets a
//! stand-in, so [`to_bytes`] always gives the file as it was.

use std::borrow::Cow;

/// The stand-in for byte 0x80. The one for 0xFF is U+10FFFF, the last
/// character there is.
const FIRST: u32 = 0x10_FF80;

/// The marks a file may start with that say it is in an encoding SjASMPlus
/// refuses, in the order it looks for them.
const REFUSED: [(&[u8], &str); 4] = [
    (&[0xFF, 0xFE, 0, 0], "UTF32LE"),
    (&[0, 0, 0xFE, 0xFF], "UTF32BE"),
    (&[0xFF, 0xFE], "UTF16LE"),
    (&[0xFE, 0xFF], "UTF16BE"),
];

/// The text to run for a source file holding `bytes`, which need not be
/// UTF-8.
///
/// # Errors
/// SjASMPlus's message for a file that starts with the mark of an encoding
/// it does not read, such as UTF-16.
pub fn from_bytes(bytes: &[u8]) -> Result<String, String> {
    if let Some((_, name)) = REFUSED.iter().find(|(mark, _)| bytes.starts_with(mark)) {
        return Err(format!(
            "Invalid UTF encoding detected (only ASCII and UTF8 works): {name}"
        ));
    }
    Ok(text(bytes))
}

/// `bytes` as text, with a stand-in for each byte that is not part of a
/// UTF-8 character. Unlike [`from_bytes`], it reads any bytes, so it suits
/// a string a script made.
#[must_use]
pub fn text(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        for c in chunk.valid().chars() {
            if byte(c).is_some() {
                let mut buffer = [0; 4];
                text.extend(c.encode_utf8(&mut buffer).bytes().map(stand_in));
            } else {
                text.push(c);
            }
        }
        text.extend(chunk.invalid().iter().copied().map(stand_in));
    }
    text
}

/// The bytes `text` was read from.
#[must_use]
pub fn to_bytes(text: &str) -> Cow<'_, [u8]> {
    if !text.chars().any(|c| byte(c).is_some()) {
        return Cow::Borrowed(text.as_bytes());
    }
    let mut bytes = Vec::with_capacity(text.len());
    for c in text.chars() {
        push(&mut bytes, c);
    }
    Cow::Owned(bytes)
}

/// `c`, with each byte it was read from that is not ASCII changed from
/// Windows-1251 to DOS-866, as SjASMPlus's `ENCODING "dos"` asks. Bytes are
/// changed one at a time even where they make a UTF-8 character.
pub(crate) fn to_dos(c: char) -> impl Iterator<Item = char> {
    let mut bytes = Vec::with_capacity(4);
    push(&mut bytes, c);
    bytes.into_iter().map(|byte| {
        let dos = dos_byte(byte);
        if dos.is_ascii() {
            char::from(dos)
        } else {
            stand_in(dos)
        }
    })
}

/// The byte SjASMPlus 1.24.0 changes `byte` to. The Cyrillic letters are
/// right. The rest fill the places left in order, whatever they stand for,
/// except the last, which has none left and becomes a space.
fn dos_byte(byte: u8) -> u8 {
    match byte {
        0x00..=0x7F => byte,
        // `Ё` and `ё`.
        0xA8 => 0xF0,
        0xB8 => 0xF1,
        0x80..=0xA7 => byte + 0x30,
        0xA9..=0xB0 => byte + 0x2F,
        0xB1..=0xB7 => byte + 0x41,
        0xB9..=0xBE => byte + 0x40,
        0xBF => b' ',
        0xC0..=0xEF => byte - 0x40,
        0xF0..=0xFF => byte - 0x10,
    }
}

/// `text` for a message: a byte that is not part of a UTF-8 character shows
/// as the Latin-1 character with its number.
#[must_use]
pub fn shown(text: &str) -> Cow<'_, str> {
    if !text.chars().any(|c| byte(c).is_some()) {
        return Cow::Borrowed(text);
    }
    let mut shown = String::with_capacity(text.len());
    for chunk in to_bytes(text).utf8_chunks() {
        shown.push_str(chunk.valid());
        shown.extend(chunk.invalid().iter().copied().map(char::from));
    }
    Cow::Owned(shown)
}

/// How many bytes `text` was read from.
pub(crate) fn len(text: &str) -> usize {
    text.chars()
        .map(|c| byte(c).map_or(c.len_utf8(), |_| 1))
        .sum()
}

/// Appends the bytes `c` was read from: its byte if it is a stand-in, and
/// otherwise its UTF-8.
pub(crate) fn push(bytes: &mut Vec<u8>, c: char) {
    match byte(c) {
        Some(byte) => bytes.push(byte),
        None => bytes.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes()),
    }
}

/// The byte `c` stands in for, if it is a stand-in.
fn byte(c: char) -> Option<u8> {
    let above = u32::from(c).checked_sub(FIRST)?;
    u8::try_from(above + 0x80).ok()
}

/// The stand-in for `byte`, which is part of no ASCII character.
fn stand_in(byte: u8) -> char {
    char::from_u32(FIRST + u32::from(byte) - 0x80).unwrap_or(char::REPLACEMENT_CHARACTER)
}

#[cfg(test)]
mod tests {
    use super::{dos_byte, from_bytes, len, shown, text, to_bytes, to_dos};

    #[test]
    fn every_byte_comes_back() {
        let all: Vec<u8> = (0..=255).collect();
        let private = "\u{10ff80}\u{10ffff}\u{10ff7f}é".as_bytes();
        for bytes in [&all[..], private, b"caf\xe9 \xc3\xa9 \xc3", b"plain", b""] {
            let read = text(bytes);
            assert_eq!(to_bytes(&read), bytes);
            assert_eq!(len(&read), bytes.len());
        }
    }

    #[test]
    fn utf_8_reads_as_itself() {
        assert_eq!(from_bytes("é ©".as_bytes()).as_deref(), Ok("é ©"));
    }

    #[test]
    fn a_message_shows_a_byte_as_latin_1() {
        assert_eq!(shown(&text(b"caf\xe9")), "café");
        assert_eq!(shown("café"), "café");
        let private = "\u{10ff80}";
        assert_eq!(shown(&text(private.as_bytes())), private);
    }

    #[test]
    fn other_unicode_encodings_are_refused_by_name() {
        for (bytes, name) in [
            (&b"\xff\xfe \0"[..], "UTF16LE"),
            (b"\xfe\xff\0 ", "UTF16BE"),
            (b"\xff\xfe\0\0", "UTF32LE"),
            (b"\0\0\xfe\xff", "UTF32BE"),
        ] {
            let message = from_bytes(bytes).expect_err(name);
            assert!(message.ends_with(name), "{message}");
        }
    }

    #[test]
    fn a_byte_changes_to_the_one_sjasmplus_gives() {
        // What SjASMPlus 1.24.0 made of $80 to $FF after `ENCODING "dos"`.
        let mut expected: Vec<u8> = (0xB0..=0xD7).collect();
        expected.push(0xF0);
        expected.extend(0xD8..=0xDF);
        expected.extend(0xF2..=0xF8);
        expected.push(0xF1);
        expected.extend(0xF9..=0xFE);
        expected.push(b' ');
        expected.extend(0x80..=0xAF);
        expected.extend(0xE0..=0xEF);
        let given: Vec<u8> = (0x80..=0xFF).map(dos_byte).collect();
        assert_eq!(given, expected);
        assert!((0..0x80).all(|byte| dos_byte(byte) == byte));
    }

    #[test]
    fn a_character_changes_byte_by_byte() {
        let dos: String = "a\u{E9}".chars().flat_map(to_dos).collect();
        assert_eq!(to_bytes(&dos), [b'a', 0x83, 0xD8].as_slice());
    }
}
