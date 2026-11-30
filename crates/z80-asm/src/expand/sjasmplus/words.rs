//! How SjASMPlus 1.24.0 reads words in raw text: `cmphstr`, `isLabelStart`,
//! `islabchar`, `White` and `GetID` in `reader.cpp`.

/// Whether `word`, given in lower case, starts at `i`, as `cmphstr` matches
/// it: all lower case or all upper case, and followed by the end, a blank,
/// a line comment or a block comment.
pub(crate) fn word_at(bytes: &[u8], i: usize, word: &str) -> bool {
    let at = |k: usize| bytes.get(k).copied().unwrap_or(0);
    let upper = at(i).is_ascii_uppercase();
    let matches = word.bytes().enumerate().all(|(k, c)| {
        let want = if upper { c.to_ascii_uppercase() } else { c };
        at(i + k) == want
    });
    let next = i + word.len();
    matches
        && match at(next) {
            0 | b';' => true,
            b'/' => matches!(at(next + 1), b'/' | b'*'),
            byte => is_blank(byte),
        }
}

/// Whether a label starts at `i`, as `isLabelStart` decides: a letter or
/// `_`, after a `.` or `@` if `modifiers` allows one.
pub(crate) fn is_label_start(bytes: &[u8], i: usize, modifiers: bool) -> bool {
    let at = |k: usize| bytes.get(k).copied().unwrap_or(0);
    if modifiers && matches!(at(i), b'.' | b'@') {
        return is_label_start(bytes, i + 1, false);
    }
    at(i).is_ascii_alphabetic() || at(i) == b'_'
}

/// Whether `c` may be part of a label, as `islabchar` decides.
pub(crate) fn is_label_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'?' | b'!' | b'#' | b'@')
}

/// SjASMPlus's `White`: any control character or space, but not the end.
pub(crate) fn is_blank(c: u8) -> bool {
    c != 0 && c <= b' '
}

/// The first byte from `i` on that is not a blank.
pub(crate) fn skip_blanks(bytes: &[u8], mut i: usize) -> usize {
    while bytes.get(i).is_some_and(|&b| is_blank(b)) {
        i += 1;
    }
    i
}

/// Reads an identifier after any blanks from `i`, as `GetID` does: it
/// starts with a letter, `_` or `.`, and runs over label characters.
/// Returns its start and end, or `None` if there is none.
pub(crate) fn identifier(bytes: &[u8], i: usize) -> Option<(usize, usize)> {
    let start = skip_blanks(bytes, i);
    if !is_label_start(bytes, start, false) && bytes.get(start) != Some(&b'.') {
        return None;
    }
    let mut end = start;
    while bytes.get(end).is_some_and(|&b| is_label_char(b)) {
        end += 1;
    }
    Some((start, end))
}

#[cfg(test)]
mod tests;
