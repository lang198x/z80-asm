//! Directives, as PasmoNext 0.1.3 reads them.
//!
//! Each rule names the routine in PasmoNext's `asm.cpp` it follows, and each
//! was measured on PasmoNext. Directives that shape the flow of lines, such
//! as `IF` and `REPT`, never reach here: the expander runs them.

use std::cell::RefCell;

use asm198x_ir::{Expr as Ir, Operation};

use super::expr::{self, Known, Problem};
use super::instruction::{low_byte, meaningful_tokens};
use super::{Definition, Item, Lowered, Message, Piece, Quirk, Scope};
use lang198x_syntax::SyntaxToken;

use crate::ast::{self, Operand, View};
use crate::expand::unquote;
use crate::kinds;
use crate::lexer::{number_value, string_bytes};
use crate::profile::Profile;

/// Lowers `directive`, with the line's `label`, to the statements it makes
/// and the change it makes to the scopes or definitions, if any.
pub(super) fn lower(
    directive: &ast::Directive,
    label: Option<String>,
    profile: &Profile,
    known: &dyn Known,
    binaries: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
) -> Result<Lowered, Problem> {
    let keyword = directive
        .keyword()
        .map(|t| t.text().to_ascii_uppercase())
        .ok_or_else(|| Problem::at(directive, "expected a directive"))?;
    let lowering = Lowering {
        directive,
        profile,
        known,
        operands: directive.operands().collect(),
    };
    let item = |op| {
        Lowered::of(vec![Item {
            label: label.clone(),
            op,
        }])
    };
    // The line's label alone, defined where the line stands.
    let label_only = || {
        Lowered::of(
            label
                .iter()
                .map(|name| Item {
                    label: Some(name.clone()),
                    op: None,
                })
                .collect(),
        )
    };
    let scope = |scope| Lowered {
        scope: Some(scope),
        ..label_only()
    };
    let definition = |definition| Lowered {
        definition: Some(definition),
        ..Lowered::of(Vec::new())
    };
    Ok(match keyword.as_str() {
        // `parseLOCAL`, `parsePROC` and `parseENDP`. A label on the line is
        // defined first, where the line stands, so `here LOCAL here` defines
        // the outer `here`.
        "LOCAL" => scope(Scope::Local(lowering.names()?)),
        "PROC" => {
            lowering.only(0)?;
            scope(Scope::Proc)
        }
        "ENDP" => {
            lowering.only(0)?;
            scope(Scope::Endp)
        }
        // `parsePUBLIC` is reached only from the start of a line: after a
        // label, PasmoNext reads the word as an instruction.
        "PUBLIC" if label.is_some() => {
            return Err(lowering.problem("Unexpected 'PUBLIC' used as instruction"));
        }
        "PUBLIC" => scope(Scope::Public(lowering.names()?)),
        // `parseSTRUCT`: the lines up to `ENDS` are its fields, which the
        // expander hands over as such. After a label, PasmoNext reads the
        // word as an instruction.
        "STRUCT" | "STACK" if label.is_some() => {
            return Err(lowering.problem(format!("Unexpected '{keyword}' used as instruction")));
        }
        "STRUCT" => definition(Definition::Struct(lowering.struct_name()?)),
        // `parseSTRUCT` stops at `ENDS` and reads nothing after it.
        "ENDS" => Lowered {
            quirks: if lowering.operands.is_empty() {
                Vec::new()
            } else {
                vec![Quirk::RestIgnored]
            },
            ..definition(Definition::EndStruct)
        },
        // `parseRB` and `parseRW`. PasmoNext reads the count with
        // `Token::num`, whatever the token is, and stops without a message
        // when it is not a number; a count must be one.
        "RB" | "RW" => {
            let Some(name) = label else {
                return Err(lowering.problem("EQU without label"));
            };
            let count = lowering.number().ok_or_else(|| {
                lowering.problem(format!(
                    "`{keyword}` takes a number; PasmoNext 0.1.3 stops without a message here"
                ))
            })?;
            let size = if keyword == "RW" { count * 2 } else { count };
            definition(Definition::Reserve { name, size })
        }
        // `parseRSSET`: nothing sets the counter to 0. PasmoNext reads its
        // first token, a number or else 0, and nothing after it.
        "RSSET" => {
            let first = lowering
                .operands
                .first()
                .and_then(|operand| meaningful_tokens(operand.syntax()).into_iter().next());
            let value = first
                .filter(|token| token.kind() == kinds::NUMBER)
                .and_then(|token| number_value(token.text(), &lowering.profile.lexical))
                .and_then(|n| i64::try_from(n).ok());
            let exact = lowering.operands.is_empty() || lowering.number().is_some();
            Lowered {
                definition: Some(Definition::ReserveFrom(value.unwrap_or(0))),
                quirks: if exact {
                    Vec::new()
                } else {
                    vec![Quirk::NumberOnly]
                },
                ..label_only()
            }
        }
        // `parse_ERROR`: the text, as written, stops the assembly.
        ".ERROR" => {
            return Err(lowering.problem(format!(".ERROR directive: {}", lowering.raw_text())));
        }
        // `parse_WARNING`: PasmoNext gives the warning on every pass, so twice;
        // the assembler gives it once.
        ".WARNING" => Lowered {
            message: Some(Message::Warning(lowering.raw_text())),
            ..label_only()
        },
        "MESSAGE" => Lowered {
            message: Some(Message::Print(lowering.message()?)),
            ..label_only()
        },
        "HEX" => {
            let (bytes, quirks) = lowering.hex()?;
            Lowered {
                quirks,
                ..item(Some(Operation::Bytes(bytes)))
            }
        }
        // `parseBANK`: each value must start with a number or a name.
        "SETBANK" => {
            let [address, bank] = lowering.led_by_number_or_name("Error SETBANK Params")?;
            Lowered {
                definition: Some(Definition::Bank { address, bank }),
                ..label_only()
            }
        }
        // `parseSAVEBIN`. PasmoNext skips the line without a word when the
        // address does not start with a number or a name, saves an empty
        // file when the size does not, and reads nothing after the size;
        // lowering does the same, with a quirk for each.
        "SAVEBIN" => {
            let file = lowering.quoted_file()?;
            if lowering.operands.len() < 2 {
                return Err(lowering.problem("Expected ',' but '(eol)' found"));
            }
            let mut quirks = Vec::new();
            if lowering.operands.len() > 2 {
                quirks.push(Quirk::RestIgnored);
            }
            if !lowering.led_by_number_or_name_at(0) {
                quirks.push(Quirk::NothingSaved);
                return Ok(Lowered {
                    quirks,
                    ..label_only()
                });
            }
            let start = lowering.value(0)?;
            let size = if lowering.led_by_number_or_name_at(1) {
                lowering.value(1)?
            } else {
                quirks.push(Quirk::NothingSaved);
                Ir::Num(0)
            };
            Lowered {
                definition: Some(Definition::SaveBinary { file, start, size }),
                quirks,
                ..label_only()
            }
        }
        // `parseSTACK`: a value PasmoNext needs as it reads the line.
        "STACK" => {
            lowering.some()?;
            lowering.only(1)?;
            definition(Definition::Stack(lowering.required(0)?))
        }
        // `parseORG`: the label takes the new address, and the rest of the
        // line is never read.
        "ORG" => {
            let address = lowering.required(0)?;
            let mut items = vec![Item {
                label: None,
                op: Some(Operation::Org(Ir::Num(address))),
            }];
            if label.is_some() {
                items.push(Item { label, op: None });
            }
            Lowered::of(items)
        }
        "EQU" | "DEFL" => {
            if label.is_none() {
                return Err(lowering.problem(format!("{keyword} without label")));
            }
            lowering.only(1)?;
            let value = lowering.value(0)?;
            item(Some(if keyword == "EQU" {
                Operation::Equ(value)
            } else {
                Operation::Set(value)
            }))
        }
        k if writes_bytes(k) => item(Some(Operation::Bytes(lowering.bytes()?))),
        "DEFW" | "DW" => {
            lowering.some()?;
            let words = (0..lowering.operands.len())
                .map(|index| lowering.value(index).map(expr::word))
                .collect::<Result<_, _>>()?;
            item(Some(Operation::Words(words)))
        }
        "DEFS" | "DS" => item(Some(lowering.space()?)),
        // `parseALIGN` reads one number and nothing after it.
        "ALIGN" => {
            let modulus = lowering.alignment()?;
            let more = lowering.operands.len() > 1
                || lowering
                    .operands
                    .first()
                    .is_some_and(|operand| meaningful_tokens(operand.syntax()).len() > 1);
            Lowered {
                quirks: if more {
                    vec![Quirk::RestIgnored]
                } else {
                    Vec::new()
                },
                ..item(Some(Operation::AlignTo {
                    modulus,
                    fill: vec![0],
                }))
            }
        }
        "INCBIN" => item(Some(Operation::Binary(lowering.binary(binaries)?))),
        // `parseEND`: the address after it, if any, is where the program
        // starts. The expander stops reading at `END`.
        "END" => match lowering.operands.first() {
            None => item(None),
            Some(_) => {
                lowering.only(1)?;
                item(Some(Operation::Entry(lowering.value(0)?)))
            }
        },
        // PasmoNext's tokenizer knows the word, but no routine handles it.
        "FMESSAGE" => {
            return Err(lowering.problem("Unexpected 'FMESSAGE' used as instruction"));
        }
        other => {
            return Err(Problem::not_yet(
                directive,
                format!("`{other}` is not lowered yet"),
            ));
        }
    })
}

/// Lowers a line of a structure's body (`parseSTRUCT`) to the field it
/// defines, or to nothing for a blank or comment line. A field is a name and
/// a `DB`, `DW` or `DS` of what it takes; the values are not kept. The
/// quirks say where PasmoNext sizes it other than as written.
pub(super) fn field(
    line: &ast::Line,
    profile: &Profile,
    known: &dyn Known,
) -> Result<(Option<Definition>, Vec<Quirk>), Problem> {
    let not_allowed =
        |word: &str| Problem::at(line, format!("Token '{word}' not allowed within a STRUCT"));
    let statement = line.statement();
    let Some(label) = line.label() else {
        return match statement {
            None => Ok((None, Vec::new())),
            Some(statement) => {
                let word = meaningful_tokens(statement.syntax())
                    .first()
                    .map(|t| t.text().to_ascii_uppercase())
                    .unwrap_or_default();
                Err(not_allowed(&word))
            }
        };
    };
    if label.colon().is_some() {
        return Err(not_allowed(":"));
    }
    let name = label
        .name()
        .map(|token| profile.grammar.name(token.text()))
        .ok_or_else(|| Problem::at(line, "expected the field's name"))?;
    let directive = match statement {
        None => return Err(not_allowed("(eol)")),
        Some(ast::Statement::Directive(directive)) => directive,
        Some(other) => {
            let word = meaningful_tokens(other.syntax())
                .first()
                .map(|t| t.text().to_ascii_uppercase())
                .unwrap_or_default();
            return Err(not_allowed(&word));
        }
    };
    let keyword = directive
        .keyword()
        .map(|t| t.text().to_ascii_uppercase())
        .unwrap_or_default();
    let lowering = Lowering {
        directive: &directive,
        profile,
        known,
        operands: directive.operands().collect(),
    };
    let (size, quirks) = match keyword.as_str() {
        "DB" | "DEFB" | "DEFM" => lowering.counted(|token| {
            match token
                .filter(|t| t.kind() == kinds::STRING)
                .and_then(|t| decoded(t.text(), profile))
            {
                Some(bytes) => bytes.len() as i64,
                None => 1,
            }
        })?,
        "DW" | "DEFW" => lowering.counted(|_| 2)?,
        // The count is needed now; a fill after it is not read.
        "DS" | "DEFS" => {
            lowering.some()?;
            (lowering.required(0)?, Vec::new())
        }
        _ => return Err(not_allowed(&keyword)),
    };
    Ok((Some(Definition::Field { name, size }), quirks))
}

struct Lowering<'a> {
    directive: &'a ast::Directive,
    profile: &'a Profile,
    known: &'a dyn Known,
    operands: Vec<Operand>,
}

impl Lowering<'_> {
    fn problem(&self, message: impl Into<String>) -> Problem {
        Problem::at(self.directive, message)
    }

    /// The expression of operand `index`.
    fn expr(&self, index: usize) -> Result<ast::Expr, Problem> {
        self.operands
            .get(index)
            .and_then(Operand::expr)
            .ok_or_else(|| self.problem("Value expected"))
    }

    /// Operand `index`, lowered for the back end to resolve.
    fn value(&self, index: usize) -> Result<Ir, Problem> {
        expr::lower(&self.expr(index)?, self.profile, self.known)
    }

    /// Operand `index`, which the tool evaluates as it reads the line.
    /// Lowered operators keep the tool's width, so the value does too.
    fn required(&self, index: usize) -> Result<i64, Problem> {
        let missing = RefCell::new(None);
        let value = |name: &str| {
            let value = self.known.value(name);
            if value.is_none() {
                missing.borrow_mut().get_or_insert_with(|| name.to_owned());
            }
            value
        };
        self.value(index)?
            .eval_with(&value, self.known.pc(), 0)
            .map_err(|error| {
                if !self.profile.is_sjasmplus() {
                    return self.problem(
                        "PasmoNext evaluates this as it reads the line, so everything it uses \
                         must be defined above",
                    );
                }
                match missing.into_inner() {
                    Some(name) => self.problem(format!("Label not found: {name}")),
                    None => self.problem(error.message),
                }
            })
    }

    /// `LOCAL`'s and `PUBLIC`'s names: one or more, separated by commas,
    /// each a name that is not a register or a keyword.
    fn names(&self) -> Result<Vec<String>, Problem> {
        // PasmoNext 0.1.3 prints only "Expected '" here: its name for an
        // identifier token is empty, and the message stops there. This is
        // the message it means to give.
        let expected =
            |found: &str| self.problem(format!("Expected identifier but '{found}' found"));
        if self.operands.is_empty() {
            return Err(expected(""));
        }
        self.operands
            .iter()
            .map(|operand| {
                let tokens = meaningful_tokens(operand.syntax());
                match (operand.expr(), tokens.as_slice()) {
                    (Some(ast::Expr::Name(_)), [token])
                        if !self.profile.grammar.is_reserved(token.text())
                            && !self.profile.grammar.is_keyword(token.text()) =>
                    {
                        Ok(self.profile.grammar.name(token.text()))
                    }
                    (_, [first, ..]) => Err(expected(first.text())),
                    (_, []) => Err(expected("")),
                }
            })
            .collect()
    }

    /// The bytes a structure's `DB` or `DW` field takes: for each item,
    /// which must be one token, what `size` gives it. PasmoNext reads one
    /// token for each item, whatever it is, then a comma or the end of the
    /// line, so a missing item counts too: `db` is one byte and `db 1,` two.
    /// Those come with a quirk.
    fn counted(
        &self,
        size: impl Fn(Option<&SyntaxToken>) -> i64,
    ) -> Result<(i64, Vec<Quirk>), Problem> {
        let tokens: Vec<SyntaxToken> = meaningful_tokens(self.directive.syntax())
            .into_iter()
            .skip(1)
            .collect();
        let mut at = 0;
        let mut count = 0;
        let mut missing = false;
        loop {
            // Any token is an item, a comma too: `fa dw ,` is two bytes.
            let item = tokens.get(at);
            if item.is_some() {
                at += 1;
            }
            if item.is_none_or(|t| t.kind() == kinds::COMMA) {
                missing = true;
            }
            count += size(item);
            match tokens.get(at) {
                None => break,
                Some(t) if t.kind() == kinds::COMMA => at += 1,
                Some(t) => {
                    return Err(self.problem(format!("Expected ',' but '{}' found", t.text())));
                }
            }
        }
        Ok((
            count,
            if missing {
                vec![Quirk::StructItemCounted]
            } else {
                Vec::new()
            },
        ))
    }

    /// A `.ERROR` or `.WARNING` directive's text, to the end of the line,
    /// comments included, as PasmoNext's `parsemessage` takes it.
    fn raw_text(&self) -> String {
        self.directive
            .text()
            .map_or_else(String::new, |text| text.text().to_owned())
    }

    /// `parseMESSAGE`: items separated by commas, each one token, after an
    /// optional `%d` for decimal.
    fn message(&self) -> Result<Vec<Piece>, Problem> {
        let tokens = self
            .directive
            .text()
            .map(|text| meaningful_tokens(text.syntax()))
            .unwrap_or_default();
        let format = || self.problem("Error in Message format");
        let mut pieces = Vec::new();
        let mut decimal = false;
        let mut at = 0;
        while let Some(token) = tokens.get(at) {
            if token.kind() == kinds::PERCENT {
                // `%` and the word after it: `d` asks for decimal.
                decimal = tokens
                    .get(at + 1)
                    .is_some_and(|word| word.text().eq_ignore_ascii_case("d"));
                at += 2;
                continue;
            }
            let text = token.text();
            let grammar = &self.profile.grammar;
            let address = text == "$" || text.eq_ignore_ascii_case("PC");
            let piece = if address {
                Piece::Value {
                    value: Ir::Pc,
                    decimal,
                }
            } else if token.kind() == kinds::IDENT
                && !grammar.is_reserved(text)
                && !grammar.is_keyword(text)
            {
                Piece::Value {
                    value: Ir::Sym(grammar.name(text)),
                    decimal,
                }
            } else if token.kind() == kinds::STRING {
                let bytes = string_bytes(text, &self.profile.lexical).unwrap_or_default();
                Piece::Text(bytes.iter().map(|&b| char::from(b)).collect())
            } else if token.kind() == kinds::NUMBER {
                let value = number_value(text, &self.profile.lexical).unwrap_or(0);
                Piece::Text(format!("{:04X}", value & 0xFFFF))
            } else {
                Piece::Text(text.to_ascii_uppercase())
            };
            pieces.push(piece);
            decimal = false;
            match tokens.get(at + 1) {
                None => break,
                Some(next) if next.kind() == kinds::COMMA => at += 2,
                Some(_) => return Err(format()),
            }
        }
        Ok(pieces)
    }

    /// `parseHEX`, as PasmoNext 0.1.3 runs it, measured: one word, read as
    /// a name is, with `$` stripped as in a name, then each pair of its
    /// characters as `sscanf ("%2hhx")` reads it, so a pair takes its one or
    /// two leading hex digits: `HEX 0ABh` is `0A 0B`. Nothing after the word
    /// is read. A string, a reserved word or a word that starts with `$`
    /// writes nothing; an odd number of characters is refused. Each of those
    /// comes with a quirk.
    ///
    /// A pair that does not start with a hex digit is refused: `sscanf`
    /// reads nothing, and PasmoNext writes whatever its variable held, so
    /// `HEX _A` wrote `20`. That byte is not fixed, so it cannot be copied.
    fn hex(&self) -> Result<(Vec<Ir>, Vec<Quirk>), Problem> {
        let text = self.raw_text();
        let text = text.trim_start();
        let is_word =
            |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '?' | '@' | '.');
        let end = text.find(|c: char| !is_word(c)).unwrap_or(text.len());
        let (word, rest) = text.split_at(end);
        let rest = rest.trim_start();
        let commented = rest.is_empty() || rest.starts_with(';') || rest.starts_with("//");
        let not_a_name = word.starts_with('$')
            || self.profile.grammar.is_keyword(word)
            || self.profile.grammar.is_reserved(word);
        if word.is_empty() || not_a_name {
            let quirks = if word.is_empty() && commented {
                Vec::new()
            } else {
                vec![Quirk::HexNotAName]
            };
            return Ok((Vec::new(), quirks));
        }
        let mut quirks = Vec::new();
        if !commented {
            quirks.push(Quirk::RestIgnored);
        }
        let word = crate::profile::strip(word, '$');
        let chars: Vec<char> = word.chars().collect();
        if chars.is_empty() || !chars.len().is_multiple_of(2) {
            return Err(self.problem("`HEX` takes an even number of hex digits"));
        }
        let mut bytes = Vec::new();
        for pair in chars.chunks(2) {
            let digits: Vec<u32> = pair.iter().map_while(|c| c.to_digit(16)).collect();
            if digits.is_empty() {
                return Err(self.problem(
                    "`HEX` takes a hex digit first in each pair: PasmoNext 0.1.3 writes an \
                     uninitialised byte here",
                ));
            }
            if digits.len() < 2 {
                quirks.push(Quirk::HexAsScanned);
            }
            let byte = digits.iter().fold(0, |n, d| n * 16 + d);
            bytes.push(Ir::Num(i64::from(byte)));
        }
        quirks.dedup();
        Ok((bytes, quirks))
    }

    /// Exactly `N` operands, each of which PasmoNext requires to start with
    /// a number or a name, lowered for the assembler to evaluate.
    fn led_by_number_or_name<const N: usize>(&self, refused: &str) -> Result<[Ir; N], Problem> {
        for operand in &self.operands {
            let first = meaningful_tokens(operand.syntax()).into_iter().next();
            if !first.is_some_and(|t| matches!(t.kind(), kinds::NUMBER | kinds::IDENT)) {
                return Err(self.problem(refused));
            }
        }
        if self.operands.len() < N {
            return Err(self.problem("Expected ',' but '(eol)' found"));
        }
        self.only(N)?;
        let values = (0..N)
            .map(|index| self.value(index))
            .collect::<Result<Vec<_>, _>>()?;
        values
            .try_into()
            .map_err(|_| self.problem("Value expected"))
    }

    /// Whether operand `index` starts with a number or a name, which is all
    /// PasmoNext's `SAVEBIN` takes.
    fn led_by_number_or_name_at(&self, index: usize) -> bool {
        self.operands
            .get(index)
            .and_then(|operand| meaningful_tokens(operand.syntax()).into_iter().next())
            .is_some_and(|t| matches!(t.kind(), kinds::NUMBER | kinds::IDENT))
    }

    /// The quoted file a directive such as `SAVEBIN` names.
    fn quoted_file(&self) -> Result<String, Problem> {
        self.directive
            .file_name()
            .and_then(|name| name.string())
            .map(|string| unquote(string.text()))
            .ok_or_else(|| self.problem("Missing filename"))
    }

    /// The one operand, if it is a number written alone.
    fn number(&self) -> Option<i64> {
        let [operand] = self.operands.as_slice() else {
            return None;
        };
        match meaningful_tokens(operand.syntax()).as_slice() {
            [token] if token.kind() == kinds::NUMBER => {
                number_value(token.text(), &self.profile.lexical)
                    .and_then(|n| i64::try_from(n).ok())
            }
            _ => None,
        }
    }

    /// `STRUCT`'s name: one name that is not a register or a keyword.
    fn struct_name(&self) -> Result<String, Problem> {
        let first = self
            .operands
            .first()
            .and_then(|operand| meaningful_tokens(operand.syntax()).into_iter().next());
        let Some(token) = first else {
            return Err(self.problem("Identifier expected but '(eol)'found"));
        };
        self.only(1)?;
        let grammar = &self.profile.grammar;
        let single = self.operands.first().is_some_and(|operand| {
            meaningful_tokens(operand.syntax()).len() == 1
                && matches!(operand.expr(), Some(ast::Expr::Name(_)))
        });
        if !single || grammar.is_reserved(token.text()) || grammar.is_keyword(token.text()) {
            return Err(self.problem(format!("Identifier expected but '{}'found", token.text())));
        }
        Ok(grammar.name(token.text()))
    }

    /// Fails unless there is at least one operand.
    fn some(&self) -> Result<(), Problem> {
        if self.operands.is_empty() {
            return Err(self.problem("Value expected"));
        }
        Ok(())
    }

    /// Fails unless there are at most `count` operands, as PasmoNext's
    /// `checkendline` does.
    fn only(&self, count: usize) -> Result<(), Problem> {
        if self.operands.len() > count {
            return Err(self.problem("End line expected"));
        }
        Ok(())
    }

    /// `parseDEFB`: a string of other than one character is its bytes, and
    /// must stand alone; anything else is a value, kept to its low byte.
    fn bytes(&self) -> Result<Vec<Ir>, Problem> {
        self.some()?;
        let mut bytes = Vec::new();
        for (index, operand) in self.operands.iter().enumerate() {
            match data_string(operand, self.profile) {
                Some((_, string)) => {
                    let alone = matches!(self.expr(index)?, ast::Expr::Literal(_));
                    if !alone {
                        return Err(self.problem("Expected ',' after a string"));
                    }
                    bytes.extend(string.into_iter().map(|b| Ir::Num(i64::from(b))));
                }
                None => bytes.push(low_byte(self.value(index)?)),
            }
        }
        // SjASMPlus writes nothing for an empty string, and refuses a line
        // that writes nothing at all: `db ""` is an error, `db 1,""` is 1.
        if bytes.is_empty() && self.profile.is_sjasmplus() {
            return Err(self.problem("no arguments"));
        }
        Ok(bytes)
    }

    /// `parseDEFS`: a count PasmoNext needs as it reads the line, and a fill
    /// byte that may be defined further on. The bytes are data the line
    /// writes, as `DEFB` would, so a debugger maps them to the line.
    fn space(&self) -> Result<Operation, Problem> {
        self.only(2)?;
        let count = self.required(0)?;
        let fill = if self.operands.len() < 2 {
            Ir::Num(0)
        } else {
            // Each byte is a copy of the fill, so a number is made as small as it can be.
            match self.value(1)? {
                Ir::Num(fill) => Ir::Num(fill & 0xFF),
                fill => low_byte(fill),
            }
        };
        Ok(Operation::Bytes(vec![fill; count as usize]))
    }

    /// `parseALIGN`: one number, written as a number, which is all
    /// `number_value` reads; anything after it is never read. Zero and one
    /// pad nothing.
    fn alignment(&self) -> Result<i64, Problem> {
        let first = self
            .operands
            .first()
            .and_then(|operand| meaningful_tokens(operand.syntax()).into_iter().next())
            .and_then(|t| number_value(t.text(), &self.profile.lexical));
        let modulus = first.ok_or_else(|| self.problem("Error ALIGN failed"))?;
        Ok(i64::try_from(modulus).unwrap_or(i64::MAX))
    }

    /// `parseINCBIN`: the file's bytes, from the caller.
    fn binary(
        &self,
        binaries: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
    ) -> Result<Vec<u8>, Problem> {
        let name = self
            .directive
            .file_name()
            .ok_or_else(|| self.problem("Expected a file name"))?;
        let name = match name.string() {
            Some(string) => unquote(string.text()),
            None => name.text().to_owned(),
        };
        binaries(&name).ok_or_else(|| self.problem(format!("File '{name}' not found")))
    }
}

/// The string that starts a `DB`, `DEFB` or `DEFM` operand and is written as
/// data, with its bytes: any but a one-byte string, which is a value, as in
/// `db "a"+1`.
pub(super) fn data_string(operand: &Operand, profile: &Profile) -> Option<(SyntaxToken, Vec<u8>)> {
    let first = meaningful_tokens(operand.syntax())
        .into_iter()
        .next()
        .filter(|t| t.kind() == kinds::STRING)?;
    let bytes = decoded(first.text(), profile).filter(|bytes| bytes.len() != 1)?;
    Some((first, bytes))
}

/// Whether `keyword`, in capitals, writes its operands as bytes, strings as
/// data.
pub(super) fn writes_bytes(keyword: &str) -> bool {
    matches!(keyword, "DEFB" | "DB" | "DEFM")
}

/// The bytes the string literal `text` stands for, as the profile's tool
/// reads it.
fn decoded(text: &str, profile: &Profile) -> Option<Vec<u8>> {
    if profile.is_sjasmplus() {
        super::sjasmplus::text::bytes(text)
    } else {
        string_bytes(text, &profile.lexical)
    }
}
