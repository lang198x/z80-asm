//! Reading macro arguments and `DEFARRAY` items, as `GetMacroArgumentValue`
//! in SjASMPlus 1.24.0's `reader.cpp` does. Measured on SjASMPlus 1.24.0:
//!
//! - An argument runs to the next comma, with blanks trimmed from both ends.
//! - `<` at its start makes the argument the text up to `>`, without the
//!   angle brackets, so it may hold commas. `!!` and `!>` inside stand for
//!   `!` and `>`. `<` anywhere else is plain text.
//! - Quotes and apostrophes keep their strings whole, quotes included: `\`
//!   escapes the next character in `"`, and `''` stands for `'` in `'`.
//! - An apostrophe between two characters that could be hexadecimal digits
//!   groups digits, as in `1'000`, rather than starting a string.
//! - A string or `<` left open makes the argument fail.

use super::traced::Traced;
use super::words::{is_blank, skip_blanks};

/// Reads one argument from `text` at `start`. Returns its value and where
/// reading stopped, at the comma after it or the end, or `None` if a
/// string or `<` was left open.
pub(crate) fn argument(text: &Traced, start: usize) -> Option<(Traced, usize)> {
    let bytes = text.bytes();
    let at = |i: usize| bytes.get(i).copied().unwrap_or(0);
    let origin = skip_blanks(bytes, start);
    let mut p = origin;
    let mut value = Traced::default();
    let mut keep = 0;
    while p < bytes.len() && at(p) != b',' {
        let mut delimiter = match at(p) {
            b'<' if p == origin => Some(b'>'),
            b'"' => Some(b'"'),
            b'\'' => Some(b'\''),
            _ => None,
        };
        if delimiter == Some(b'\'') && p > origin && hex_digit(at(p - 1)) && hex_digit(at(p + 1)) {
            delimiter = None;
        }
        let Some(end) = delimiter else {
            value.push_from(text, p);
            p += 1;
            continue;
        };
        let quoted = end != b'>';
        if quoted {
            value.push_from(text, p);
        }
        p += 1;
        loop {
            if p >= bytes.len() {
                return None;
            }
            // `''` in apostrophes needs no case of its own: the second quote
            // straight after the closing one opens another string, which
            // gives the same text.
            let escape = match end {
                b'>' => at(p) == b'!' && matches!(at(p + 1), b'!' | b'>'),
                b'"' => at(p) == b'\\' && p + 1 < bytes.len(),
                _ => false,
            };
            if escape {
                if quoted {
                    value.push_from(text, p);
                }
                value.push_from(text, p + 1);
                p += 2;
                continue;
            }
            if at(p) == end {
                break;
            }
            value.push_from(text, p);
            p += 1;
        }
        if quoted {
            value.push_from(text, p);
        }
        keep = value.len();
        p += 1;
    }
    let mut len = value.len();
    while len > keep && is_blank(value.byte(len - 1)) {
        len -= 1;
    }
    value.truncate(len);
    Some((value, p))
}

/// Whether `c` could be a digit up to base 16, as SjASMPlus tests it: it
/// sets bit 5 to lower the case, then looks for `0`-`9` or `a`-`f`.
fn hex_digit(c: u8) -> bool {
    let c = c | 0x20;
    c.is_ascii_digit() || (b'a'..=b'f').contains(&c)
}

/// Reads a comma after any blanks from `at`, as `anyComma` does, and
/// returns where reading carries on.
pub(crate) fn any_comma(bytes: &[u8], at: usize) -> Option<usize> {
    let p = skip_blanks(bytes, at);
    (bytes.get(p) == Some(&b',')).then_some(p + 1)
}

/// Reads a comma after any blanks from `at`, as `comma` does: a double
/// comma does not count.
pub(crate) fn comma(bytes: &[u8], at: usize) -> Option<usize> {
    let p = skip_blanks(bytes, at);
    (bytes.get(p) == Some(&b',') && bytes.get(p + 1) != Some(&b',')).then_some(p + 1)
}

#[cfg(test)]
mod tests;
