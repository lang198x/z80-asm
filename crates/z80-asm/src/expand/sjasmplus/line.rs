//! The line SjASMPlus 1.24.0 builds from a segment, before substitution.
//!
//! `ReadBufLine` in `sjio.cpp` does not copy a segment as written. It drops
//! line continuations, drops the indentation and `>` before a marked label,
//! and starts a segment after a colon with a space, so that it never has a
//! label. A size tag keeps the colon before it. The line ends at its first
//! NUL.

use lang198x_syntax::{FileId, Origin, Span, TextId, TextRange, TextSize};

use super::reader::{File, Segment};
use super::traced::Traced;

/// The longest line SjASMPlus reads: `ReadBufData` stops at `LINEMAX - 2`.
const MAX_LEN: usize = 2045;

/// Builds the line SjASMPlus reads from `segment`, which is in `file`, the
/// file with ID `id`. Returns a message too if the line is too long, which
/// SjASMPlus treats as fatal.
pub(crate) fn line(file: &File, id: FileId, segment: &Segment) -> (Traced, Option<String>) {
    let text: &str = &file.text;
    let origin = |from: Span| match file.included_at {
        Some(site) => Origin::Included { from, site },
        None => Origin::Source { from },
    };
    let copy = |line: &mut Traced, start: usize, end: usize| {
        if let (Some(piece), Some(range)) = (text.get(start..end), range(start, end)) {
            line.push_copied(piece, Span::new(TextId::File(id), range), origin);
        }
    };
    let mut line = Traced::default();
    let start = segment.range.start().to_usize();
    let end = segment.range.end().to_usize();
    let mut pos = start;
    let colon = start.saturating_sub(1);
    if segment.size_tag {
        copy(&mut line, colon, start);
    } else if segment.after_colon {
        if let Some(range) = range(colon, start) {
            let at = Span::new(TextId::File(id), range);
            line.push_made(
                " ",
                Origin::Synthesised {
                    inputs: at,
                    call_site: at,
                },
            );
        }
    } else if segment.comment_depth == 0 {
        let bytes = text.as_bytes();
        let mut indent = pos;
        while indent < end && matches!(bytes[indent], b' ' | b'\t') {
            indent += 1;
        }
        if indent < end && bytes[indent] == b'>' {
            pos = indent + 1;
        }
    }
    let bytes = text.as_bytes();
    let mut copied = pos;
    while pos < end {
        if bytes[pos] == b'\\' && matches!(bytes.get(pos + 1), Some(b'\r' | b'\n')) {
            copy(&mut line, copied, pos);
            pos += 2;
            if let (Some(&first), Some(&second)) = (bytes.get(pos - 1), bytes.get(pos))
                && matches!((first, second), (b'\r', b'\n') | (b'\n', b'\r'))
            {
                pos += 1;
            }
            copied = pos;
        } else {
            pos += 1;
        }
    }
    copy(&mut line, copied, end);
    let problem = (crate::source_bytes::len(line.text()) > MAX_LEN)
        .then(|| format!("the line is longer than {MAX_LEN} characters"));
    // Everything after `ReadBufLine` reads the line as a C string, so it
    // ends at the first NUL. The segment was still split as written: a
    // colon after the NUL starts the next one.
    if let Some(nul) = line.bytes().iter().position(|&b| b == 0) {
        line.truncate(nul);
    }
    (line, problem)
}

fn range(start: usize, end: usize) -> Option<TextRange> {
    TextRange::new(
        TextSize::try_from(start).ok()?,
        TextSize::try_from(end).ok()?,
    )
}

#[cfg(test)]
mod tests;
