//! Splitting source text into tokens.
//!
//! The lexer reads the text once, from start to end, and gives every byte to
//! exactly one token. Nothing is skipped, so joining the tokens' text gives
//! back the source exactly. Whitespace, comments and line endings are tokens
//! too, because the tree keeps them.
//!
//! Lexing never fails. A character the dialect does not allow becomes an
//! `ERROR` token, and a malformed number or an unclosed string keeps its usual
//! kind. Each of those comes with a diagnostic saying what is wrong.
//!
//! What counts as a number, a name, an operator, a comment or a string comes
//! from the [`Profile`]. The rules in this file are the ones every Z80 dialect
//! so far shares:
//!
//! - `\n` and `\r\n` end a line. A lone `\r`, and `\n\r`, do too if the
//!   profile says so; otherwise a lone `\r` is whitespace.
//! - A name starts with a letter and continues with letters and digits, plus
//!   the characters the profile adds.
//! - A run that starts with a digit is a number, however it continues. If it
//!   is not a valid number, it is reported, not split.

use lang198x_syntax::{Diagnostic, DiagnosticKind, SyntaxKind, TextRange, TextSize};

use crate::profile::{BlockComment, DigitLed, Lexical};
use crate::{Profile, kinds};

/// One token: its kind and how many bytes of text it covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Token {
    kind: SyntaxKind,
    len: TextSize,
}

impl Token {
    /// Returns the token's kind, such as [`kinds::NUMBER`].
    #[must_use]
    pub fn kind(self) -> SyntaxKind {
        self.kind
    }

    /// Returns how many bytes of text the token covers. It is never zero.
    #[must_use]
    pub fn len(self) -> TextSize {
        self.len
    }
}

/// The tokens of a text, in order, and the problems found while lexing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lexed {
    tokens: Vec<Token>,
    diagnostics: Vec<Diagnostic>,
}

impl Lexed {
    /// Returns the tokens in source order. Their lengths add up to the length
    /// of the text.
    #[must_use]
    pub fn tokens(&self) -> &[Token] {
        &self.tokens
    }

    /// Returns the problems found, in source order.
    #[must_use]
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }
}

/// Splits `text` into tokens, following `profile`.
///
/// ```
/// use lang198x_z80_asm::{Profile, kinds, lex};
///
/// let lexed = lex("ld a,$2A", Profile::PASMONEXT_0_1_3);
/// let kinds: Vec<_> = lexed.tokens().iter().map(|t| t.kind()).collect();
/// assert_eq!(
///     kinds,
///     [kinds::IDENT, lang198x_syntax::SyntaxKind::WHITESPACE, kinds::IDENT, kinds::COMMA, kinds::NUMBER],
/// );
/// assert!(lexed.diagnostics().is_empty());
/// ```
///
/// Text longer than 4 GiB cannot be measured with 32-bit offsets. It gives no
/// tokens and one diagnostic.
#[must_use]
pub fn lex(text: &str, profile: Profile) -> Lexed {
    let mut lexer = Lexer {
        text,
        pos: 0,
        rules: profile.lexical,
        tokens: Vec::new(),
        diagnostics: Vec::new(),
        comment_depth: 0,
    };
    if TextSize::of(text).is_none() {
        lexer.diagnostics.push(Diagnostic::new(
            DiagnosticKind::Invalid,
            TextRange::empty(TextSize::ZERO),
            "the text is longer than 4 GiB",
        ));
    } else {
        lexer.run();
    }
    Lexed {
        tokens: lexer.tokens,
        diagnostics: lexer.diagnostics,
    }
}

struct Lexer<'t> {
    text: &'t str,
    pos: usize,
    rules: Lexical,
    tokens: Vec<Token>,
    diagnostics: Vec<Diagnostic>,
    /// How many block comments are open. A block comment that spans lines is
    /// one `COMMENT` token per line, with the line endings between them, so
    /// the depth carries from one line to the next.
    comment_depth: u32,
}

impl Lexer<'_> {
    fn run(&mut self) {
        while let Some(c) = self.text[self.pos..].chars().next() {
            let rest = &self.text[self.pos..];
            let (kind, len) = if let Some(len) = self.line_ending(rest) {
                (SyntaxKind::NEWLINE, len)
            } else if let Some(len) = self.continuation(rest) {
                (SyntaxKind::WHITESPACE, len)
            } else if let Some(block) = self.rules.block_comment.filter(|_| self.comment_depth > 0)
            {
                (SyntaxKind::COMMENT, self.block_comment_rest(block, rest))
            } else if self.is_space(rest) {
                (SyntaxKind::WHITESPACE, self.space_run(rest))
            } else if self
                .rules
                .comment_markers
                .iter()
                .any(|m| rest.starts_with(m))
            {
                (SyntaxKind::COMMENT, self.line_rest(rest))
            } else if let Some(block) = self
                .rules
                .block_comment
                .filter(|b| rest.starts_with(b.open))
            {
                self.comment_depth = 1;
                let open = block.open.len();
                (
                    SyntaxKind::COMMENT,
                    open + self.block_comment_rest(block, &rest[open..]),
                )
            } else if c == '"' || c == '\'' {
                (kinds::STRING, self.string(rest, c))
            } else if let Some(paste) = self.rules.token_paste.filter(|p| rest.starts_with(p)) {
                (kinds::SHARP_SHARP, paste.len())
            } else if c.is_ascii_digit() {
                (kinds::NUMBER, self.digit_led_number(rest))
            } else if let Some(len) = self.committed_number(rest) {
                (kinds::NUMBER, len)
            } else if let Some(len) = self.alnum_number(rest) {
                (kinds::NUMBER, len)
            } else if let Some(len) = self.prefixed_number(rest) {
                self.check_range(&rest[..len]);
                (kinds::NUMBER, len)
            } else if self.starts_name(rest) {
                (kinds::IDENT, self.name(rest))
            } else if Some(c) == self.rules.current_address {
                (kinds::DOLLAR, c.len_utf8())
            } else if let Some(&(op, kind)) = self
                .rules
                .operators
                .iter()
                .find(|(op, _)| rest.starts_with(op))
            {
                (kind, op.len())
            } else {
                let len = c.len_utf8();
                let message = format!("{c:?} is not allowed here");
                let message = match crate::source_bytes::shown(c.encode_utf8(&mut [0; 4])) {
                    std::borrow::Cow::Owned(byte) => format!("'{byte}' is not allowed here"),
                    std::borrow::Cow::Borrowed(_) => message,
                };
                self.report(len, message);
                (SyntaxKind::ERROR, len)
            };
            self.push(kind, len);
        }
    }

    fn push(&mut self, kind: SyntaxKind, len: usize) {
        // The whole text fits in 32 bits, so every token does.
        let len = TextSize::try_from(len).unwrap_or(TextSize::ZERO);
        self.tokens.push(Token { kind, len });
        self.pos += len.to_usize();
    }

    /// Records an invalid-source diagnostic for the next `len` bytes.
    fn report(&mut self, len: usize, message: String) {
        self.report_as(DiagnosticKind::Invalid, len, message);
    }

    /// Records a diagnostic of `kind` for the next `len` bytes.
    fn report_as(&mut self, kind: DiagnosticKind, len: usize, message: String) {
        let start = TextSize::try_from(self.pos).unwrap_or(TextSize::ZERO);
        let len = TextSize::try_from(len).unwrap_or(TextSize::ZERO);
        let range = TextRange::at(start, len).unwrap_or(TextRange::empty(start));
        self.diagnostics.push(Diagnostic::new(kind, range, message));
    }

    /// A quoted string, from its opening quote to its closing one. If the line
    /// ends first, the string stops there and is reported. So does a string
    /// whose quote comes straight after a letter or digit, at the first of
    /// the profile's unprotected stops.
    fn string(&mut self, rest: &str, quote: char) -> usize {
        let escapes = quote == '"' && self.rules.double_quote_escapes;
        let unprotected = self.text[..self.pos]
            .chars()
            .next_back()
            .is_some_and(|before| before.is_ascii_alphanumeric());
        let stops: &[&str] = if unprotected {
            self.rules.unprotected_string_stops
        } else {
            &[]
        };
        let mut end = rest.len();
        let mut chars = rest.char_indices().skip(1).peekable();
        while let Some((i, c)) = chars.next() {
            if self.line_ending(&rest[i..]).is_some()
                || stops.iter().any(|stop| rest[i..].starts_with(stop))
            {
                end = i;
                break;
            }
            if c == quote {
                // A single-quoted string writes its quote twice to include it.
                if !escapes && chars.peek().is_some_and(|&(_, next)| next == quote) {
                    chars.next();
                    continue;
                }
                return i + 1;
            }
            if escapes && c == '\\' {
                // The escaped character is part of the string, unless it
                // would end the line or the string is unprotected and it
                // is a stop: SjASMPlus's reader sees no string there, so a
                // `\` escapes nothing.
                if chars.peek().is_some_and(|&(j, _)| {
                    self.line_ending(&rest[j..]).is_none()
                        && !stops.iter().any(|stop| rest[j..].starts_with(stop))
                }) {
                    chars.next();
                }
            }
        }
        self.report(end, format!("this string has no closing {quote}"));
        end
    }

    /// The rest of a block comment on this line, from after what is already
    /// taken. It stops at the comment's last closing marker, or before the
    /// line ending if the comment is still open there, and at the end of the
    /// text if the comment is never closed.
    fn block_comment_rest(&mut self, block: BlockComment, rest: &str) -> usize {
        let mut i = 0;
        while let Some(c) = rest[i..].chars().next() {
            let here = &rest[i..];
            if self.line_ending(here).is_some() {
                return i;
            }
            if let Some(len) = self.continuation_len(here) {
                i += len;
            } else if here.starts_with(block.close) {
                i += block.close.len();
                self.comment_depth -= 1;
                if self.comment_depth == 0 {
                    return i;
                }
            } else if block.nests && here.starts_with(block.open) {
                i += block.open.len();
                self.comment_depth += 1;
            } else {
                i += c.len_utf8();
            }
        }
        i
    }

    /// The length of the line ending at the start of `rest`, if there is one.
    fn line_ending(&self, rest: &str) -> Option<usize> {
        let bare_cr = self.rules.bare_cr_line_endings;
        if rest.starts_with("\r\n") || (bare_cr && rest.starts_with("\n\r")) {
            Some(2)
        } else if rest.starts_with('\n') || (bare_cr && rest.starts_with('\r')) {
            Some(1)
        } else {
            None
        }
    }

    /// The length of a line continuation at the start of `rest`, if the
    /// profile has them: a `\` and the line ending straight after it. One
    /// that splits a word is reported as unsupported, since the word would
    /// need its two halves joined.
    fn continuation(&mut self, rest: &str) -> Option<usize> {
        let len = self.continuation_len(rest)?;
        let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let before = self.text[..self.pos].chars().next_back().is_some_and(word);
        let after = rest[len..].chars().next().is_some_and(word);
        if before && after {
            self.report_as(
                DiagnosticKind::Unsupported,
                len,
                "a line continuation inside a word is not supported yet".to_owned(),
            );
        }
        Some(len)
    }

    /// The length of a line continuation at the start of `rest`, without
    /// checking what it joins.
    fn continuation_len(&self, rest: &str) -> Option<usize> {
        if !self.rules.line_continuation || !rest.starts_with('\\') {
            return None;
        }
        Some(1 + self.line_ending(&rest[1..])?)
    }

    /// Whether `rest` starts with whitespace: a space, a tab, or a `\r` that
    /// does not end a line.
    fn is_space(&self, rest: &str) -> bool {
        rest.starts_with([' ', '\t'])
            || (rest.starts_with('\r') && self.line_ending(rest).is_none())
    }

    /// The length of the run of whitespace at the start of `rest`.
    fn space_run(&self, rest: &str) -> usize {
        let mut len = 0;
        while self.is_space(&rest[len..]) {
            len += 1;
        }
        len
    }

    /// The length of `rest` up to its line ending, not including it.
    fn line_rest(&self, rest: &str) -> usize {
        rest.char_indices()
            .find(|&(i, _)| self.line_ending(&rest[i..]).is_some())
            .map_or(rest.len(), |(i, _)| i)
    }

    /// The length of the run of letters, digits and separators a number
    /// takes. A separator that counts only between digits joins the run only
    /// when a letter or digit follows it.
    fn number_run(&self, rest: &str) -> usize {
        let mut chars = rest.char_indices().peekable();
        while let Some((i, c)) = chars.next() {
            let joins = c.is_ascii_alphanumeric()
                || Some(c) == self.rules.digit_separator
                || (self.rules.between_digit_separators.contains(&c)
                    && chars
                        .peek()
                        .is_some_and(|&(_, next)| next.is_ascii_alphanumeric()));
            if !joins {
                return i;
            }
        }
        rest.len()
    }

    /// A run starting with a digit. It is a number whatever follows, and is
    /// reported if the profile's formats do not accept it, or if it is above
    /// the profile's limit for such numbers.
    fn digit_led_number(&mut self, rest: &str) -> usize {
        let len = self.number_run(rest);
        let len = len + self.fraction(&rest[..len], &rest[len..]);
        let text = &rest[..len];
        // Binary digits touching the operand prefix, as in SjASMPlus's
        // `%101`, may be one binary number, which the parser checks whole
        // against the prefixed limit when it joins the two. Read as decimal
        // here, 32 ones would be out of range.
        let binary_after_prefix = self
            .rules
            .operand_binary_prefix
            .is_some_and(|prefix| self.text[..self.pos].ends_with(prefix))
            && text.chars().all(|c| matches!(c, '0' | '1'));
        let (whole, _) = split_fraction(text, &self.rules);
        if !valid_digit_led(whole, &self.rules) || number_value(text, &self.rules).is_none() {
            self.report(len, format!("`{text}` is not a valid number"));
        } else if !binary_after_prefix
            && let Some(max) = self.rules.digit_led_max
            && number_value(text, &self.rules).is_some_and(|value| value > max)
        {
            self.report(len, format!("`{text}` is out of range"));
        }
        len
    }

    /// A number whose prefix starts it when a letter or digit follows, such
    /// as SjASMPlus's `$FF`. It runs over every letter and digit, and is
    /// reported if one is outside its base.
    fn alnum_number(&mut self, rest: &str) -> Option<usize> {
        // Straight after the same character, as in `$$label`, it is part of
        // an operator instead.
        let before = &self.text[..self.pos];
        let &(prefix, radix) = self.rules.alnum_prefixes.iter().find(|(p, _)| {
            !before.ends_with(p)
                && rest
                    .strip_prefix(*p)
                    .and_then(|digits| digits.chars().next())
                    .is_some_and(|c| c.is_ascii_alphanumeric())
        })?;
        let len = prefix.len() + self.number_run(&rest[prefix.len()..]);
        let len = len + self.fraction(&rest[..len], &rest[len..]);
        let (whole, fraction) = split_fraction(&rest[prefix.len()..len], &self.rules);
        if digits_fit(whole, radix, &self.rules)
            && fraction.is_none_or(|fraction| digits_fit(fraction, radix, &self.rules))
        {
            self.check_range(&rest[..len]);
        } else {
            self.report(len, format!("`{}` is not a valid number", &rest[..len]));
        }
        Some(len)
    }

    /// A number whose prefix makes it a number whatever follows, such as
    /// `&HFF`. It takes hexadecimal digits, as PasmoNext's tokenizer does,
    /// and is reported without any or with one outside its base.
    fn committed_number(&mut self, rest: &str) -> Option<usize> {
        let &(prefix, radix) = self
            .rules
            .committed_prefixes
            .iter()
            .find(|(p, _)| rest.starts_with(*p))?;
        let digits = &rest[prefix.len()..];
        let run = digits
            .find(|c: char| !c.is_ascii_hexdigit() && Some(c) != self.rules.digit_separator)
            .unwrap_or(digits.len());
        let len = prefix.len() + run;
        let body: Vec<char> = digits[..run]
            .chars()
            .filter(|&c| Some(c) != self.rules.digit_separator)
            .collect();
        if body.is_empty() || !body.iter().all(|c| c.is_digit(radix)) {
            self.report(len, format!("`{}` is not a valid number", &rest[..len]));
        } else {
            self.check_range(&rest[..len]);
        }
        Some(len)
    }

    /// Reports a number written with a prefix whose value is above the
    /// profile's limit.
    /// The length of the decimal part after the number `number`, at the
    /// start of `after`, where the profile reads one: a `.`, then a letter
    /// or digit, then the run of them a number takes. SjASMPlus reads none
    /// where no prefix sets the base and a suffix letter does, as in
    /// `12h.5`.
    fn fraction(&self, number: &str, after: &str) -> usize {
        if !self.rules.fraction_ignored {
            return 0;
        }
        let Some(digits) = after.strip_prefix('.') else {
            return 0;
        };
        if !digits.starts_with(|c: char| c.is_ascii_alphanumeric()) {
            return 0;
        }
        let lower = number.to_ascii_lowercase();
        let last = lower.chars().last();
        let prefixed = lower.starts_with(['#', '$', '%'])
            || lower.starts_with("0x")
            || lower.starts_with("0q")
            || (lower.starts_with("0b") && last != Some('h'));
        if !prefixed && matches!(last, Some('h' | 'q' | 'o' | 'b' | 'd')) {
            return 0;
        }
        1 + self.number_run(digits)
    }

    fn check_range(&mut self, text: &str) {
        let Some(max) = self.rules.prefixed_max else {
            return;
        };
        if number_value(text, &self.rules).is_some_and(|value| value > max) {
            self.report(text.len(), format!("`{text}` is out of range"));
        }
    }

    /// A number written with a prefix, such as `$2A` or `%101`. The prefix
    /// must be followed directly by a digit of its base, and the number takes
    /// only digits of that base, and separators, after it.
    fn prefixed_number(&self, rest: &str) -> Option<usize> {
        let bases = [
            (self.rules.hex_prefixes, 16),
            (self.rules.binary_prefixes, 2),
        ];
        bases.iter().find_map(|&(prefixes, radix)| {
            prefixes.iter().find_map(|prefix| {
                let digits = rest.strip_prefix(prefix)?;
                let separated = self.rules.separated_hex_prefixes.contains(prefix);
                let first = digits
                    .chars()
                    .find(|&c| !separated || Some(c) != self.rules.digit_separator)?;
                if !first.is_digit(radix) {
                    return None;
                }
                let run = digits
                    .find(|c: char| !c.is_digit(radix) && Some(c) != self.rules.digit_separator)
                    .unwrap_or(digits.len());
                Some(prefix.len() + run)
            })
        })
    }

    /// A name, including a prime if it is one of the registers that takes
    /// one, such as `af'`.
    fn name(&self, rest: &str) -> usize {
        let len = rest
            .char_indices()
            .skip(1)
            .find(|&(_, c)| !self.continues_name(c))
            .map_or(rest.len(), |(i, _)| i);
        let primed = rest[len..].starts_with('\'')
            && self
                .rules
                .primed_registers
                .iter()
                .any(|register| register.eq_ignore_ascii_case(&rest[..len]));
        len + usize::from(primed)
    }

    /// Whether a character can continue a name.
    fn continues_name(&self, c: char) -> bool {
        c.is_ascii_alphanumeric() || self.rules.name_continue.contains(&c)
    }

    /// Whether `rest` starts with a name. Some characters, such as `?`,
    /// start one only when a name character follows; on their own they are
    /// operators.
    fn starts_name(&self, rest: &str) -> bool {
        let mut chars = rest.chars();
        match chars.next() {
            Some(c) if c.is_ascii_alphabetic() || self.rules.name_start.contains(&c) => true,
            Some(c) if self.rules.name_start_before_name.contains(&c) => {
                chars.next().is_some_and(|next| self.continues_name(next))
            }
            _ => false,
        }
    }
}

/// The value of a number token, read as PasmoNext's tokenizer reads it, or
/// `None` if the profile does not accept it. Like C's `strtoul`, a value too
/// large for 64 bits is `u64::MAX`; what to keep of a large value is the
/// caller's choice.
pub(crate) fn number_value(text: &str, rules: &Lexical) -> Option<u64> {
    let (text, fraction) = split_fraction(text, rules);
    let (body, radix) = number_body(text, rules)?;
    if fraction.is_some_and(|fraction| !digits_fit(fraction, radix, rules)) {
        return None;
    }
    body.chars().try_fold(0u64, |value, c| {
        let digit = u64::from(c.to_digit(radix)?);
        Some(
            value
                .checked_mul(u64::from(radix))
                .and_then(|v| v.checked_add(digit))
                .unwrap_or(u64::MAX),
        )
    })
}

/// A number token's whole part and, where the profile reads one and the
/// token has one, its decimal part, after the `.`.
pub(crate) fn split_fraction<'t>(text: &'t str, rules: &Lexical) -> (&'t str, Option<&'t str>) {
    match text.split_once('.') {
        Some((whole, fraction)) if rules.fraction_ignored => (whole, Some(fraction)),
        _ => (text, None),
    }
}

/// A number's digits, without prefix, suffix or separators, and its base,
/// or `None` if it has no digits.
fn number_body(text: &str, rules: &Lexical) -> Option<(String, u32)> {
    let starts = |prefix: &str| {
        text.get(..prefix.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
    };
    let without_separators = |s: &str| -> String {
        s.chars()
            .filter(|&c| Some(c) != rules.digit_separator)
            .filter(|c| !rules.between_digit_separators.contains(c))
            .collect()
    };
    let prefixed = rules
        .committed_prefixes
        .iter()
        .copied()
        .chain(rules.alnum_prefixes.iter().copied())
        .chain(rules.operand_binary_prefix.map(|p| (p, 2)))
        .chain(rules.hex_prefixes.iter().map(|&p| (p, 16)))
        .chain(rules.binary_prefixes.iter().map(|&p| (p, 2)))
        .find(|&(prefix, _)| starts(prefix));
    // A prefix is matched before the separators come out, since a separator
    // can look like one; a suffix is matched after.
    let (body, radix) = match prefixed {
        Some((prefix, radix)) => (without_separators(&text[prefix.len()..]), radix),
        None => {
            let digits = without_separators(text);
            let last = digits.chars().last()?;
            rules
                .digit_led
                .iter()
                .find_map(|&rule| match rule {
                    DigitLed::Prefix(prefix, radix) if starts(prefix) => {
                        Some((without_separators(&text[prefix.len()..]), radix))
                    }
                    DigitLed::Suffix(suffix, radix) if suffix.eq_ignore_ascii_case(&last) => {
                        Some((digits[..digits.len() - last.len_utf8()].to_owned(), radix))
                    }
                    _ => None,
                })
                .unwrap_or((digits, 10))
        }
    };
    (!body.is_empty()).then_some((body, radix))
}

/// The bytes of a string token, read as PasmoNext's tokenizer reads them:
/// a doubled quote is one quote, and in double-quoted strings, if the
/// profile has escapes, a backslash starts one. `None` if the string has no
/// closing quote.
///
/// The escapes are `\n`, `\r`, `\t`, `\a`, up to three octal digits, and
/// `\x` with up to two hexadecimal digits, none meaning zero. Any other
/// character after a backslash stands for itself. Each character is one
/// byte, its code's low eight bits, as in PasmoNext's `char`.
#[cfg(any(feature = "ir", test))]
pub(crate) fn string_bytes(text: &str, rules: &Lexical) -> Option<Vec<u8>> {
    let mut chars = text.chars().peekable();
    let quote = chars.next()?;
    let escapes = quote == '"' && rules.double_quote_escapes;
    // Truncation is the point: PasmoNext keeps each character in a `char`.
    #[allow(clippy::cast_possible_truncation)]
    let byte = |c: u32| c as u8;
    let mut bytes = Vec::new();
    while let Some(c) = chars.next() {
        if c == quote {
            if !escapes && chars.peek() == Some(&quote) {
                chars.next();
                bytes.push(byte(u32::from(quote)));
                continue;
            }
            return chars.next().is_none().then_some(bytes);
        }
        if !(escapes && c == '\\') {
            bytes.push(byte(u32::from(c)));
            continue;
        }
        let escaped = chars.next()?;
        let value = match escaped {
            'n' => 0x0A,
            'r' => 0x0D,
            't' => 0x09,
            'a' => 0x07,
            '0'..='7' => {
                let mut value = escaped.to_digit(8).unwrap_or(0);
                for _ in 0..2 {
                    match chars.peek().and_then(|c| c.to_digit(8)) {
                        Some(digit) => {
                            value = value * 8 + digit;
                            chars.next();
                        }
                        None => break,
                    }
                }
                value
            }
            'x' | 'X' => {
                let mut value = 0;
                for _ in 0..2 {
                    match chars.peek().and_then(|c| c.to_digit(16)) {
                        Some(digit) => {
                            value = value * 16 + digit;
                            chars.next();
                        }
                        None => break,
                    }
                }
                value
            }
            other => u32::from(other),
        };
        bytes.push(byte(value));
    }
    None
}

/// Whether a run that starts with a digit is a number the profile accepts.
fn valid_digit_led(text: &str, rules: &Lexical) -> bool {
    let digits: String = text
        .chars()
        .filter(|&c| Some(c) != rules.digit_separator)
        .collect();
    let Some(last) = digits.chars().last() else {
        return false;
    };
    rules
        .digit_led
        .iter()
        .find_map(|&rule| match rule {
            DigitLed::Prefix(prefix, radix)
                if digits
                    .get(..prefix.len())
                    .is_some_and(|start| start.eq_ignore_ascii_case(prefix)) =>
            {
                Some(digits_fit(&digits[prefix.len()..], radix, rules))
            }
            DigitLed::Suffix(suffix, radix) if suffix.eq_ignore_ascii_case(&last) => Some(
                digits_fit(&digits[..digits.len() - last.len_utf8()], radix, rules),
            ),
            _ => None,
        })
        .unwrap_or_else(|| digits_fit(&digits, 10, rules))
}

/// The problem with `text` as a binary number written with the profile's
/// operand prefix, such as `%101`, if it has one: a digit outside binary, a
/// misplaced separator, or a value above the profile's limit.
pub(crate) fn operand_binary_problem(text: &str, rules: &Lexical) -> Option<String> {
    let prefix = rules.operand_binary_prefix?;
    let (body, fraction) = split_fraction(text.strip_prefix(prefix)?, rules);
    if !digits_fit(body, 2, rules) || fraction.is_some_and(|f| !digits_fit(f, 2, rules)) {
        return Some(format!("`{text}` is not a valid number"));
    }
    let max = rules.prefixed_max?;
    number_value(text, rules)
        .filter(|&value| value > max)
        .map(|_| format!("`{text}` is out of range"))
}

/// Whether `body` is a number's digits in `radix`: at least one, with each
/// separator that counts only between digits having a digit on both sides.
fn digits_fit(body: &str, radix: u32, rules: &Lexical) -> bool {
    let mut after_digit = false;
    for c in body.chars() {
        if c.is_digit(radix) {
            after_digit = true;
        } else if after_digit && rules.between_digit_separators.contains(&c) {
            after_digit = false;
        } else {
            return false;
        }
    }
    after_digit
}

#[cfg(test)]
mod tests;
