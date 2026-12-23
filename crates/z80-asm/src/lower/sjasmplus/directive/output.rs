//! The words that choose where assembled bytes go, as SjASMPlus 1.24.0
//! reads them: `OUTPUT`, `OUTEND`, `SIZE`, `FPOS`, `TAPOUT` and `TAPEND`.
//! They make no statement of their own. The assembler is told in
//! [`Lowered::file`], since only it has the bytes.

use asm198x_ir::Expr as Ir;

use super::super::super::expr::Problem;
use super::super::super::{FileCommand, Lowered, OpenMode};
use super::super::warnings::fix_slashes;
use super::{Lowering, label_only};
use crate::ast::View;

impl Lowering<'_> {
    /// The line `word` starts, with its `label`.
    pub(super) fn file_command(
        &self,
        word: &str,
        label: Option<String>,
    ) -> Result<Lowered, Problem> {
        let mut warned = Vec::new();
        let command = match word {
            // `dirOUTPUT`: with no name it takes the last one, or at first
            // the source's own with `.out`.
            "OUTPUT" => {
                let (name, rest) = self.file_name()?;
                let mode = self.open_mode(&rest)?;
                let name = fix_slashes(name, true, &mut warned);
                FileCommand::Open {
                    name: (!name.is_empty()).then_some(name),
                    mode,
                }
            }
            // `dirSIZE`.
            "SIZE" => {
                FileCommand::Size(self.value(self.one("[SIZE] Syntax error in <filesize>")?)?)
            }
            // `dirFPOS`: a sign makes it a move from here.
            "FPOS" => FileCommand::Seek {
                to: self.value(self.one("[FPOS] Syntax error")?)?,
                relative: self.raw_text().starts_with(['+', '-']),
            },
            // `dirTAPOUT`: the flag byte is 255 unless given.
            "TAPOUT" => {
                let (name, rest) = self.file_name()?;
                let flag = match self.after_name(&rest)?.as_slice() {
                    [] => Ir::Num(255),
                    [""] => return Err(self.problem("[TAPOUT] Missing flagbyte value")),
                    [flag] => self.expression_text(flag)?,
                    _ => return Err(self.problem("Unexpected: after <flagbyte>")),
                };
                FileCommand::OpenTape {
                    name: fix_slashes(name, true, &mut warned),
                    flag,
                }
            }
            // `dirOUTEND` and `dirTAPEND`.
            _ => {
                if let Some(extra) = self.operands.first() {
                    return Err(self.problem(format!("Unexpected: {}", extra.syntax().text())));
                }
                if word == "OUTEND" {
                    FileCommand::Close
                } else {
                    FileCommand::CloseTape
                }
            }
        };
        Ok(Lowered {
            warned,
            file: Some(command),
            ..label_only(label)
        })
    }

    /// The mode after `OUTPUT`'s file name: one letter, in either case.
    fn open_mode(&self, rest: &str) -> Result<OpenMode, Problem> {
        if rest.is_empty() {
            return Ok(OpenMode::Truncate);
        }
        let Some(mode) = rest.strip_prefix(',').map(str::trim_start) else {
            return Err(self.problem(format!("Unexpected: {rest}")));
        };
        let mut letters = mode.chars();
        let opened = match letters.next().map(|letter| letter.to_ascii_lowercase()) {
            Some('t') => OpenMode::Truncate,
            Some('r') => OpenMode::Rewind,
            Some('a') => OpenMode::Append,
            _ => return Err(self.problem("[OUTPUT] Invalid <mode> (valid modes: t, a, r)")),
        };
        match letters.as_str().trim() {
            "" => Ok(opened),
            more => Err(self.problem(format!("Unexpected: {more}"))),
        }
    }
}
