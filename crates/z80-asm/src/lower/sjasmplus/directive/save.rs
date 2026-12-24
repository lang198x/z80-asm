//! The words that write files beside the assembly, as SjASMPlus 1.24.0
//! reads them: `SAVEBIN`, `SAVETAP`, `SAVECPR`, `SAVENEX`, `CSPECTMAP`,
//! `LABELSLIST` and `SLDOPT`. Each becomes an operation Asm198x's engine
//! answers once the assembly is finished, from the device's memory. The
//! forms Asm198x's old layer did not write either are refused as not
//! lowered yet.

use asm198x_ir::{ArtifactFormat, Expr as Ir, NexCommand, Operation, TapeKind};

use super::super::super::expr::Problem;
use super::super::warnings::fix_slashes;
use super::Lowering;
use crate::lower::Warning;

/// `op` with each `\` in the file name it writes turned into `/`, warned
/// of as SjASMPlus warns, except for `LABELSLIST`.
pub(super) fn fixed_names(op: Operation, warned: &mut Vec<Warning>) -> Operation {
    match op {
        Operation::SaveRaw {
            name,
            start,
            length,
        } => Operation::SaveRaw {
            name: fix_slashes(name, true, warned),
            start,
            length,
        },
        Operation::SaveTape {
            file,
            kind,
            name,
            start,
            length,
        } => Operation::SaveTape {
            file: fix_slashes(file, true, warned),
            kind,
            name,
            start,
            length,
        },
        Operation::SaveCpr { name, pages } => Operation::SaveCpr {
            name: fix_slashes(name, true, warned),
            pages,
        },
        Operation::SymbolMap {
            name,
            format,
            virtual_labels,
        } => Operation::SymbolMap {
            name: fix_slashes(name, format != ArtifactFormat::LabelsList, warned),
            format,
            virtual_labels,
        },
        Operation::SaveNex(NexCommand::Open { name, values }) => {
            Operation::SaveNex(NexCommand::Open {
                name: fix_slashes(name, true, warned),
                values,
            })
        }
        other => other,
    }
}

impl Lowering<'_> {
    /// The file name the operands start with, as `GetDelimitedStringEx`
    /// reads it: quoted, in angle brackets, or running to the next blank;
    /// and the text after it.
    pub(super) fn file_name(&self) -> Result<(String, String), Problem> {
        self.delimited_name(&self.raw_text())
    }

    /// The string `text` starts with, as for [`file_name`](Self::file_name),
    /// and the text after it.
    pub(super) fn delimited_name(&self, text: &str) -> Result<(String, String), Problem> {
        let close = match text.chars().next() {
            Some('"') => Some('"'),
            Some('\'') => Some('\''),
            Some('<') => Some('>'),
            _ => None,
        };
        let (name, rest) = match close {
            Some(close) => {
                let end = text[1..]
                    .find(close)
                    .ok_or_else(|| self.problem(format!("No closing delimiter: {close}")))?;
                (&text[1..=end], &text[end + 2..])
            }
            None => text.split_at(text.find(char::is_whitespace).unwrap_or(text.len())),
        };
        Ok((name.to_owned(), rest.trim().to_owned()))
    }

    /// The values after a file name, each after a comma, as text: none
    /// when `rest` is empty. Anything before the first comma is refused.
    pub(super) fn after_name<'t>(&self, rest: &'t str) -> Result<Vec<&'t str>, Problem> {
        if rest.is_empty() {
            return Ok(Vec::new());
        }
        let mut pieces = rest.split(',');
        if !pieces.next().is_some_and(|before| before.trim().is_empty()) {
            return Err(self.problem(format!("Unexpected: {rest}")));
        }
        Ok(pieces.map(str::trim).collect())
    }

    /// A value written as text, or a syntax error naming `what`.
    fn piece(&self, piece: &str, what: &str) -> Result<Ir, Problem> {
        self.expression_text(piece)
            .map_err(|_| self.problem(format!("{what} Syntax error")))
    }

    /// `SAVEBIN "file",start[,length]`: a span of the device's memory. The
    /// start is 0 to $FFFF and the length not negative.
    pub(super) fn save_bin(&self) -> Result<Operation, Problem> {
        let (name, rest) = self.file_name()?;
        let pieces = self.after_name(&rest)?;
        let no_parameters = || self.problem("[SAVEBIN] Syntax error. No parameters");
        let start = match pieces.first() {
            Some(start) if !start.is_empty() => self.piece(start, "[SAVEBIN]")?,
            _ => return Err(no_parameters()),
        };
        match self.fold(&start) {
            Some(value) if value < 0 => {
                return Err(self.problem("[SAVEBIN] Values less than 0000h are not allowed"));
            }
            Some(value) if value > 0xFFFF => {
                return Err(self.problem("[SAVEBIN] Values more than FFFFh are not allowed"));
            }
            _ => {}
        }
        let length = match pieces.get(1) {
            Some(length) => Some(self.piece(length, "[SAVEBIN]")?),
            None => None,
        };
        if length
            .as_ref()
            .and_then(|length| self.fold(length))
            .is_some_and(|value| value < 0)
        {
            return Err(self.problem("[SAVEBIN] Negative values are not allowed"));
        }
        if pieces.len() > 2 {
            return Err(self.problem("Unexpected: after <length>"));
        }
        Ok(Operation::SaveRaw {
            name,
            start,
            length,
        })
    }

    /// `SAVETAP "file",CODE|BASIC,"name",start,length`: a tape of one
    /// block with its header. The other forms are not lowered yet.
    pub(super) fn save_tap(&self) -> Result<Operation, Problem> {
        let (file, rest) = self.file_name()?;
        let pieces = self.after_name(&rest)?;
        let [kind, name, start, length] = pieces.as_slice() else {
            return Err(Problem::not_yet(
                self.directive,
                "this `SAVETAP` form is not lowered yet: only \"file\",CODE|BASIC,\"name\",\
                 start,length is",
            ));
        };
        let kind = match *kind {
            "CODE" | "code" => TapeKind::Code,
            "BASIC" | "basic" => TapeKind::Program,
            _ => {
                return Err(Problem::not_yet(
                    self.directive,
                    format!("a `SAVETAP` block of kind `{kind}` is not lowered yet"),
                ));
            }
        };
        let name = name
            .strip_prefix('"')
            .and_then(|name| name.strip_suffix('"'))
            .ok_or_else(|| {
                Problem::not_yet(
                    self.directive,
                    "an unquoted `SAVETAP` name is not lowered yet",
                )
            })?;
        Ok(Operation::SaveTape {
            file,
            kind,
            name: name.to_owned(),
            start: self.piece(start, "[SAVETAP]")?,
            length: self.piece(length, "[SAVETAP]")?,
        })
    }

    /// `SAVECPR "file"[,size]`: an Amstrad Plus cartridge of 1 to 32
    /// pages, 32 if no size is given.
    pub(super) fn save_cpr(&self) -> Result<Operation, Problem> {
        let (name, rest) = self.file_name()?;
        if name.is_empty() {
            return Err(self.problem("[SAVECPR] CPR file name is empty"));
        }
        let pieces = self.after_name(&rest)?;
        let size_error =
            || self.problem("[SAVECPR] only a size from 1 (16KiB) to 32 (512KiB) is allowed");
        let pages = match pieces.as_slice() {
            [] => Ir::Num(32),
            [size] if !size.is_empty() => self.piece(size, "[SAVECPR]")?,
            _ => return Err(size_error()),
        };
        if self
            .fold(&pages)
            .is_some_and(|size| !(1..=32).contains(&size))
        {
            return Err(size_error());
        }
        Ok(Operation::SaveCpr { name, pages })
    }

    /// `SAVENEX OPEN`, `CORE`, `AUTO` and `CLOSE`, which write a Next
    /// executable. The other `SAVENEX` commands are not lowered yet.
    pub(super) fn save_nex(&self) -> Result<Operation, Problem> {
        let text = self.raw_text();
        let (command, tail) = text.split_once(char::is_whitespace).unwrap_or((&text, ""));
        let tail = tail.trim();
        let values = |pieces: &[&str]| {
            pieces
                .iter()
                .map(|piece| self.piece(piece.trim(), "[SAVENEX]"))
                .collect::<Result<Vec<_>, _>>()
        };
        let split = |text: &str| -> Vec<String> {
            if text.is_empty() {
                Vec::new()
            } else {
                text.split(',')
                    .map(|piece| piece.trim().to_owned())
                    .collect()
            }
        };
        let command = match command.to_ascii_lowercase().as_str() {
            "open" => {
                let pieces = split(tail);
                let Some(name) = pieces.first() else {
                    return Err(self.problem("[SAVENEX] OPEN needs a file name"));
                };
                let name = match name.strip_prefix('"') {
                    Some(quoted) => quoted
                        .strip_suffix('"')
                        .ok_or_else(|| self.problem("[SAVENEX] malformed file name"))?,
                    None => name.as_str(),
                };
                if name.is_empty() || pieces.len() > 5 {
                    return Err(self.problem("[SAVENEX] invalid OPEN arguments"));
                }
                let rest: Vec<&str> = pieces[1..].iter().map(String::as_str).collect();
                NexCommand::Open {
                    name: name.to_owned(),
                    values: values(&rest)?,
                }
            }
            "core" => {
                let pieces = split(tail);
                let pieces: Vec<&str> = pieces.iter().map(String::as_str).collect();
                NexCommand::Core(
                    values(&pieces)?
                        .try_into()
                        .map_err(|_| self.problem("[SAVENEX] CORE needs three values"))?,
                )
            }
            "auto" => {
                let pieces = split(tail);
                let pieces: Vec<&str> = pieces.iter().map(String::as_str).collect();
                let values = values(&pieces)?;
                if values.len() > 2 {
                    return Err(self.problem("[SAVENEX] AUTO takes at most two banks"));
                }
                NexCommand::Auto(values)
            }
            "close" if tail.is_empty() => NexCommand::Close,
            "close" | "cfg" | "cfg3" | "bank" | "bar" | "palette" | "screen" | "copper" => {
                return Err(Problem::not_yet(
                    self.directive,
                    format!("`SAVENEX {command}` with these values is not lowered yet"),
                ));
            }
            _ => {
                return Err(self.problem("[SAVENEX] expected an OPEN, CORE, AUTO or CLOSE command"));
            }
        };
        Ok(Operation::SaveNex(command))
    }

    /// `CSPECTMAP ["file"]` and `LABELSLIST "file"[,virtual]`: the labels,
    /// for an emulator, written once the assembly is finished.
    pub(super) fn symbol_map(&self, word: &str) -> Result<Operation, Problem> {
        let (name, rest) = self.file_name()?;
        let cspect = word == "CSPECTMAP";
        if !cspect && name.is_empty() {
            return Err(self.problem("[LABELSLIST] No filename"));
        }
        // `CSPECTMAP` with no name is named after the source file, which only
        // the assembler knows, so the operation's name is left empty.
        let pieces = self.after_name(&rest)?;
        let virtual_labels = match pieces.as_slice() {
            [] => false,
            [value] if !cspect => {
                let value = self
                    .piece(value, "[LABELSLIST]")
                    .map_err(|_| self.problem("[LABELSLIST] Syntax error in <virtual labels>"))?;
                self.required(&value)? != 0
            }
            _ => return Err(self.problem(format!("Unexpected: {rest}"))),
        };
        Ok(Operation::SymbolMap {
            name,
            format: if cspect {
                ArtifactFormat::CspectMap
            } else {
                ArtifactFormat::LabelsList
            },
            virtual_labels,
        })
    }

    /// `SLDOPT COMMENT words`, `SWAPON` or `SWAPOFF`, which change only
    /// SjASMPlus's source-level debugging file, which Asm198x does not
    /// write: Asm198x writes Debug198x instead.
    pub(super) fn sld_opt(&self) -> Result<(), Problem> {
        let text = self.raw_text();
        let word = text
            .split(|c: char| !c.is_ascii_alphabetic())
            .next()
            .unwrap_or("");
        if ["comment", "swapon", "swapoff"]
            .iter()
            .any(|known| word == *known || word == known.to_ascii_uppercase())
        {
            if word.eq_ignore_ascii_case("comment") {
                self.sld_words(&text[word.len()..])?;
            }
            Ok(())
        } else {
            Err(self.problem(format!(
                "[SLDOPT] Syntax error in <type> (valid: COMMENT, SWAPON, SWAPOFF): {text}"
            )))
        }
    }
    /// The words `SLDOPT COMMENT` keeps comments by: one or more names, with
    /// commas between them.
    fn sld_words(&self, text: &str) -> Result<(), Problem> {
        for word in text.split(',').map(str::trim) {
            let end = word
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .unwrap_or(word.len());
            if end == 0 || word.starts_with(|c: char| c.is_ascii_digit()) {
                return Err(self.problem(format!("[SLDOPT COMMENT] invalid keyword: {word}")));
            }
            let rest = word[end..].trim_start();
            if !rest.is_empty() {
                return Err(self.problem(format!("Unexpected: {rest}")));
            }
        }
        Ok(())
    }
}
