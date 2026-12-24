//! The warnings SjASMPlus 1.24.0 gives for quoted literals, each measured on
//! it.
//!
//! - Each escape it does not know, in double quotes: `Unknown escape`, from
//!   the backslash to the end of the line's code.
//! - Each empty literal, as data or a value: `empty string`, from the
//!   literal to the end of the line's code. Read as a value, as in `dw ""`,
//!   it is also `Empty string literal converted to value 0!`.
//! - Each literal read as a value with more than four bytes, as in
//!   `dd "abcde"`: `String literal truncated`, with the value kept.
//!
//! - Each value too wide for where it goes, by `check8`, `check16` or
//!   `check24` in `reader.cpp`: `value 0x… is truncated to 8bit value`.
//!
//! A literal is data where `DB` or a directive like it writes it as bytes,
//! and a value everywhere else it is part of an expression. The line's code ends
//! where its comment starts. Conditions and repeat counts, which the runner
//! evaluates, are not lines lowered here, so they give no warnings yet.

use lang198x_syntax::{SyntaxKind, SyntaxToken};

use super::super::Warning;
use super::super::directive::data_string;
use super::expr::{lower, pair_low};
use super::text;
use crate::ast::{self, Line, Statement, View};
use crate::kinds;
use crate::lexer::split_fraction;
use crate::lower::expr::Known;
use crate::profile::Profile;

/// Whether the directive `keyword` writes its strings as bytes, as
/// `GetBytes` reads them. `ABYTE` and its like do too, but after an offset,
/// so lowering reads their operands itself.
fn writes_bytes(keyword: &str) -> bool {
    matches!(
        keyword.trim_start_matches('.'),
        "DB" | "DEFB" | "DM" | "DEFM" | "BYTE" | "DC" | "DZ"
    )
}

/// The warnings SjASMPlus gives for the quoted literals of `line`, in the
/// order it gives them.
pub(crate) fn quoted(line: &Line, profile: &Profile) -> Vec<Warning> {
    let data: Vec<_> = match line.statement() {
        Some(Statement::Directive(directive))
            if directive
                .keyword()
                .is_some_and(|k| writes_bytes(&super::bare(k.text()).to_ascii_uppercase())) =>
        {
            directive
                .operands()
                .filter_map(|operand| data_string(&operand, profile))
                .map(|(token, _)| token.text_range())
                .collect()
        }
        _ => Vec::new(),
    };
    let tokens: Vec<SyntaxToken> = line
        .syntax()
        .descendants()
        .filter_map(|element| element.into_token())
        .collect();
    let mut warnings = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        let rest = |from: usize| code_from(&tokens[index..], from);
        if token.kind() == kinds::QUESTION && token.parent().kind() == kinds::NAME_REF {
            warnings.push(Warning::QuestionName(rest(0)));
            continue;
        }
        if token.kind() == kinds::NUMBER && token.parent().kind() == kinds::LITERAL {
            if let (_, Some(fraction)) = split_fraction(token.text(), &profile.lexical) {
                // `%1.1` is quoted from its `%`.
                let first = match index.checked_sub(1) {
                    Some(before) if tokens[before].parent() == token.parent() => before,
                    _ => index,
                };
                let code = code_from(&tokens[first..], 0);
                let zero = !fraction
                    .chars()
                    .any(|c| c.is_ascii_alphanumeric() && c != '0');
                warnings.push(if zero {
                    Warning::ZeroDecimalPart(code)
                } else {
                    Warning::DecimalPart(code)
                });
            }
            continue;
        }
        if token.kind() != kinds::STRING || token.parent().kind() != kinds::LITERAL {
            continue;
        }
        for at in text::unknown_escapes(token.text()) {
            warnings.push(Warning::UnknownEscape(rest(at)));
        }
        let Some(bytes) = text::bytes(token.text()) else {
            continue;
        };
        let value = !data.contains(&token.text_range());
        if bytes.is_empty() {
            warnings.push(Warning::EmptyString(rest(0)));
            if value {
                warnings.push(Warning::EmptyStringValue(rest(0)));
            }
        } else if value && bytes.len() > 4 {
            warnings.push(Warning::TruncatedString {
                value: text::packed(&bytes) as u32,
                literal: token.text().to_owned(),
            });
        }
    }
    warnings
}

/// The line's code from byte `from` of the first of `tokens` to where its
/// comment starts, without the space before that.
fn code_from(tokens: &[SyntaxToken], from: usize) -> String {
    let mut code = String::new();
    for (index, token) in tokens.iter().enumerate() {
        if matches!(token.kind(), SyntaxKind::COMMENT | SyntaxKind::NEWLINE) {
            break;
        }
        let text = token.text();
        code.push_str(if index == 0 {
            text.get(from..).unwrap_or_default()
        } else {
            text
        });
    }
    code.truncate(code.trim_end().len());
    code
}

/// Whether `name` is one of the operator words SjASMPlus reserves in its
/// label table, all lower or all upper case, so that defining a label of
/// that full name warns.
pub(crate) fn is_keyword(name: &str) -> bool {
    const KEYWORDS: [&str; 15] = [
        "abs", "and", "exist", "high", "low", "mod", "norel", "not", "or", "pair", "shl", "shr",
        "sizeof", "u16", "xor",
    ];
    KEYWORDS
        .iter()
        .any(|keyword| name == *keyword || name == keyword.to_ascii_uppercase())
}

/// `name` with each `\` turned into `/`, as SjASMPlus's `SJ_FixSlashes`
/// does, and the warning it gives where `warn`. `LABELSLIST` reads its
/// name in the first pass only, where the warning is not shown.
pub(crate) fn fix_slashes(name: String, warn: bool, warned: &mut Vec<Warning>) -> String {
    if !name.contains('\\') {
        return name;
    }
    let fixed = name.replace('\\', "/");
    if warn {
        warned.push(Warning::Backslash(name));
    }
    fixed
}

/// The warnings `PAIR(hi,lo)` gives, by `check8`, for each value too wide
/// for a byte, the high one first. A value not known yet gives none.
pub(crate) fn pairs(line: &Line, profile: &Profile, known: &dyn Known) -> Vec<Warning> {
    let mut warnings = Vec::new();
    for unary in line
        .syntax()
        .descendants()
        .filter_map(|element| element.into_node().and_then(ast::UnaryExpr::cast))
    {
        if !unary
            .op()
            .is_some_and(|op| op.text().eq_ignore_ascii_case("pair"))
        {
            continue;
        }
        for value in [unary.operand(), pair_low(&unary)].into_iter().flatten() {
            let value = lower(&value, profile, known)
                .ok()
                .and_then(|ir| ir.eval_with(&|name| known.value(name), known.pc(), 0).ok());
            warnings.extend(value.and_then(|value| truncated(value, 8)));
        }
    }
    warnings
}

/// The warning `check8`, `check16` or `check24` gives for `value` where it
/// must fit in `bits` bits, if any. Each takes a value from minus the
/// width's size to the width's largest unsigned number without a word:
/// -256 to 255 for 8 bits.
pub(crate) fn truncated(value: i64, bits: u8) -> Option<Warning> {
    let size = 1i64 << bits;
    (!(-size..size).contains(&value)).then_some(Warning::Truncated { value, bits })
}
