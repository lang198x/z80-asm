//! Text that remembers where each of its bytes came from.
//!
//! SjASMPlus rewrites a line byte by byte: it drops comments and line
//! continuations, swaps names for their values and glues pieces together.
//! Keeping an [`Origin`] for every byte lets each step do the same, and the
//! runner turns the result into an expansion whose pieces trace back to the
//! files.

use crate::source_bytes;
use lang198x_syntax::{ExpansionBuilder, Origin, Provenance, Span, TextId, TextRange, TextSize};

/// Text with an [`Origin`] for each byte.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Traced {
    bytes: Vec<u8>,
    origins: Vec<Origin>,
}

impl Traced {
    /// Returns the text. Every step keeps it valid UTF-8; if one ever did
    /// not, the text ends at the first invalid byte.
    pub(crate) fn text(&self) -> &str {
        match std::str::from_utf8(&self.bytes) {
            Ok(text) => text,
            Err(error) => std::str::from_utf8(&self.bytes[..error.valid_up_to()]).unwrap_or(""),
        }
    }

    /// Returns the bytes.
    pub(crate) fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub(crate) fn len(&self) -> usize {
        self.bytes.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// Returns the byte at `index`, or 0 past the end, as SjASMPlus's
    /// zero-terminated lines read.
    pub(crate) fn byte(&self, index: usize) -> u8 {
        self.bytes.get(index).copied().unwrap_or(0)
    }

    /// Returns where byte `index` came from.
    pub(crate) fn origin(&self, index: usize) -> Option<Origin> {
        self.origins.get(index).copied()
    }

    pub(crate) fn set_byte(&mut self, index: usize, byte: u8) {
        if let Some(slot) = self.bytes.get_mut(index) {
            *slot = byte;
        }
    }

    /// Returns the bytes in `range` as text, or `""` if they are not valid
    /// UTF-8 on their own.
    pub(crate) fn slice(&self, start: usize, end: usize) -> &str {
        self.bytes
            .get(start..end)
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .unwrap_or("")
    }

    /// Returns the rest of the text from `start`, as far as it is valid.
    pub(crate) fn rest(&self, start: usize) -> &str {
        let bytes = self.bytes.get(start..).unwrap_or(&[]);
        match std::str::from_utf8(bytes) {
            Ok(text) => text,
            Err(error) => std::str::from_utf8(&bytes[..error.valid_up_to()]).unwrap_or(""),
        }
    }

    /// Appends `text`, copied from `from`, which must be as long. `origin`
    /// makes each byte's origin from the one-byte span it was copied from.
    pub(crate) fn push_copied(&mut self, text: &str, from: Span, origin: impl Fn(Span) -> Origin) {
        let start = from.range().start();
        for (offset, &byte) in text.as_bytes().iter().enumerate() {
            let Some(at) = TextSize::try_from(offset)
                .ok()
                .and_then(|offset| start.checked_add(offset))
            else {
                return;
            };
            let Some(range) = TextRange::at(at, TextSize::new(1)) else {
                return;
            };
            self.bytes.push(byte);
            self.origins.push(origin(Span::new(from.text(), range)));
        }
    }

    /// Appends `text`, every byte of which was made rather than copied.
    pub(crate) fn push_made(&mut self, text: &str, origin: Origin) {
        for &byte in text.as_bytes() {
            self.bytes.push(byte);
            self.origins.push(origin);
        }
    }

    /// The text with every character that is not ASCII changed from
    /// Windows-1251 to DOS-866.
    pub(crate) fn to_dos(&self) -> Self {
        let mut dos = Self::default();
        for (at, c) in self.text().char_indices() {
            let end = at + c.len_utf8();
            let made: String = source_bytes::to_dos(c).collect();
            // A character as long as its own keeps the place of each byte.
            if made.len() == c.len_utf8() {
                dos.bytes.extend_from_slice(made.as_bytes());
                dos.origins.extend_from_slice(&self.origins[at..end]);
                continue;
            }
            // Otherwise they are one piece: half a character is no text.
            let from = |&origin: &Origin| origin.copied_from().or_else(|| origin.made_from());
            let mut spans = self.origins[at..end].iter().filter_map(from);
            let (Some(first), Some(call_site)) = (spans.next(), self.anchor(at, end)) else {
                break;
            };
            let inputs = spans
                .filter(|span| span.text() == first.text())
                .fold(first, |all, span| {
                    Span::new(all.text(), all.range().cover(span.range()))
                });
            let origin = Origin::Synthesised { inputs, call_site };
            dos.push_made(&made, origin);
        }
        dos
    }

    /// Appends byte `index` of `other`, keeping its origin.
    pub(crate) fn push_from(&mut self, other: &Self, index: usize) {
        if let (Some(&byte), Some(&origin)) = (other.bytes.get(index), other.origins.get(index)) {
            self.bytes.push(byte);
            self.origins.push(origin);
        }
    }

    /// Appends bytes `start..end` of `other`, keeping their origins.
    pub(crate) fn push_range(&mut self, other: &Self, start: usize, end: usize) {
        for index in start..end {
            self.push_from(other, index);
        }
    }

    /// Appends `value`, which a name at `call_site` stands for. Each byte
    /// becomes an expansion of where it was copied from, or stays made, at
    /// that call site. At most `limit` bytes are kept in all.
    pub(crate) fn push_value(&mut self, value: &Self, call_site: Span, limit: usize) {
        for (&byte, &origin) in value.bytes.iter().zip(&value.origins) {
            if self.bytes.len() >= limit {
                break;
            }
            let origin = match (origin.copied_from(), origin.made_from()) {
                (Some(from), _) => Origin::Expanded { from, call_site },
                (None, Some(inputs)) => Origin::Synthesised { inputs, call_site },
                (None, None) => origin,
            };
            self.bytes.push(byte);
            self.origins.push(origin);
        }
    }

    pub(crate) fn truncate(&mut self, len: usize) {
        self.bytes.truncate(len);
        self.origins.truncate(len);
    }

    /// Drops any bytes from the first that is not valid UTF-8, which a limit
    /// on length may leave by cutting a character in two.
    pub(crate) fn trim_to_valid(&mut self) {
        if let Err(error) = std::str::from_utf8(&self.bytes) {
            self.truncate(error.valid_up_to());
        }
    }

    /// Returns where the user wrote bytes `start..end`: the span covering
    /// each byte's file position, or the call that expanded it. If the bytes
    /// come from more than one text, the first byte's is used.
    pub(crate) fn anchor(&self, start: usize, end: usize) -> Option<Span> {
        let mut spans = self
            .origins
            .get(start..end)?
            .iter()
            .filter_map(|&o| anchor(o));
        let first = spans.next()?;
        Some(spans.fold(first, |span, next| {
            if span.text() == next.text() {
                Span::new(span.text(), span.range().cover(next.range()))
            } else {
                span
            }
        }))
    }

    /// Adds the text to `provenance` as an expansion, and returns it as
    /// text copied from there, so that each byte has a place of its own to
    /// trace through. Returns `None` if it cannot be added.
    pub(crate) fn registered(&self, provenance: &mut Provenance) -> Option<Self> {
        let mut builder = ExpansionBuilder::new();
        for (range, origin) in self.pieces() {
            builder.push(self.slice(range.start, range.end), origin);
        }
        let expansion = builder
            .finish()
            .ok()
            .filter(|expansion| expansion.text() == self.text())?;
        let id = provenance.add(expansion).ok()?;
        let range = TextRange::at(TextSize::ZERO, TextSize::of(self.text())?)?;
        let mut copied = Self::default();
        copied.push_copied(
            self.text(),
            Span::new(TextId::Expansion(id), range),
            |from| Origin::Source { from },
        );
        Some(copied)
    }

    /// Returns the text as pieces, each a run of bytes whose origins follow
    /// on from each other, with the origin that covers the run.
    pub(crate) fn pieces(&self) -> Vec<(std::ops::Range<usize>, Origin)> {
        let mut pieces: Vec<(std::ops::Range<usize>, Origin)> = Vec::new();
        for (index, &origin) in self.origins.iter().enumerate() {
            if let Some((range, last)) = pieces.last_mut()
                && let Some(joined) = join(*last, origin)
            {
                range.end = index + 1;
                *last = joined;
                continue;
            }
            pieces.push((index..index + 1, origin));
        }
        pieces
    }
}

/// Where the user wrote a byte with `origin`: its file position, or the
/// call that expanded or made it.
fn anchor(origin: Origin) -> Option<Span> {
    match origin {
        Origin::Expanded { call_site, .. } | Origin::Synthesised { call_site, .. } => {
            Some(call_site)
        }
        _ => origin.copied_from().or_else(|| origin.made_from()),
    }
}

/// `last` extended by `next`, if `next` follows straight on from it.
fn join(last: Origin, next: Origin) -> Option<Origin> {
    let follows = |a: Span, b: Span| a.text() == b.text() && a.range().end() == b.range().start();
    let cover = |a: Span, b: Span| Span::new(a.text(), a.range().cover(b.range()));
    match (last, next) {
        (Origin::Source { from: a }, Origin::Source { from: b }) if follows(a, b) => {
            Some(Origin::Source { from: cover(a, b) })
        }
        (Origin::Included { from: a, site }, Origin::Included { from: b, site: s })
            if site == s && follows(a, b) =>
        {
            Some(Origin::Included {
                from: cover(a, b),
                site,
            })
        }
        (
            Origin::Expanded { from: a, call_site },
            Origin::Expanded {
                from: b,
                call_site: c,
            },
        ) if call_site == c && follows(a, b) => Some(Origin::Expanded {
            from: cover(a, b),
            call_site,
        }),
        (Origin::Synthesised { .. }, Origin::Synthesised { .. }) if last == next => Some(last),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
