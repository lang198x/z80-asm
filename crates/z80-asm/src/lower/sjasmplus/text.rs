//! Strings and characters, with SjASMPlus 1.24.0's meaning.
//!
//! SjASMPlus reads source as bytes, so a character outside ASCII is its
//! UTF-8 bytes: `"é"` is `$C3 $A9`. A single-quoted string takes no escapes,
//! and two quotes inside it are one: `'it''s'`. A double-quoted string takes
//! the escapes below, letters in either case, and keeps any other backslash
//! as written, so `"\x41"` is four bytes; SjASMPlus has no `\x`. As a value,
//! a string packs its bytes big-endian, keeping the last four: `'ab'` is
//! `$6162`. Each was measured on SjASMPlus 1.24.0.

/// The bytes a string literal `text`, quotes included, stands for, or `None`
/// if it is not a whole string.
pub(crate) fn bytes(text: &str) -> Option<Vec<u8>> {
    let mut chars = text.chars().peekable();
    let quote = chars.next()?;
    let escapes = quote == '"';
    let mut bytes = Vec::new();
    while let Some(c) = chars.next() {
        if c == quote {
            if !escapes && chars.peek() == Some(&quote) {
                chars.next();
                push(&mut bytes, quote);
                continue;
            }
            return chars.next().is_none().then_some(bytes);
        }
        if !(escapes && c == '\\') {
            push(&mut bytes, c);
            continue;
        }
        let escaped = chars.next()?;
        // `\"` is a quote, so `"a\"` has no closing quote and is refused.
        match escape(escaped) {
            Some(byte) => bytes.push(byte),
            None => {
                bytes.push(b'\\');
                push(&mut bytes, escaped);
            }
        }
    }
    None
}

/// Where, in the string literal `text`, each escape SjASMPlus does not know
/// starts: the byte offset of its backslash. SjASMPlus warns of each one.
pub(crate) fn unknown_escapes(text: &str) -> Vec<usize> {
    let mut found = Vec::new();
    if !text.starts_with('"') {
        return found;
    }
    let mut chars = text.char_indices().skip(1);
    while let Some((at, c)) = chars.next() {
        if c == '"' {
            break;
        }
        if c != '\\' {
            continue;
        }
        match chars.next() {
            Some((_, escaped)) if escape(escaped).is_some() => {}
            _ => found.push(at),
        }
    }
    found
}

/// Appends `c` as SjASMPlus reads it from the source: its UTF-8 bytes.
fn push(bytes: &mut Vec<u8>, c: char) {
    let mut buffer = [0; 4];
    bytes.extend_from_slice(c.encode_utf8(&mut buffer).as_bytes());
}

/// What a double-quoted string's escape `\c` stands for, if SjASMPlus knows
/// it.
fn escape(c: char) -> Option<u8> {
    Some(match c.to_ascii_lowercase() {
        '0' => 0x00,
        'a' => 0x07,
        'b' => 0x08,
        'd' => 0x7F,
        'e' => 0x1B,
        'f' => 0x0C,
        'n' => 0x0A,
        'r' => 0x0D,
        't' => 0x09,
        'v' => 0x0B,
        '\\' => b'\\',
        '\'' => b'\'',
        '"' => b'"',
        '?' => b'?',
        _ => return None,
    })
}

/// A string's value: its bytes packed big-endian, keeping the last four, and
/// read as a signed 32-bit number. An empty string is 0.
pub(crate) fn packed(bytes: &[u8]) -> i64 {
    let value = bytes
        .iter()
        .fold(0u32, |value, &byte| (value << 8) | u32::from(byte));
    i64::from(value.cast_signed())
}

#[cfg(test)]
mod tests;
