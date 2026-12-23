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
use crate::expand::sjasmplus::devices::Device;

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

    /// `SAVESNA "file"[,start]`, for the Spectrums with 16K slots.
    ///
    /// A comma with nothing after it makes SjASMPlus write no file and say
    /// nothing, so it is refused here rather than lose the snapshot.
    pub(super) fn save_sna(
        &self,
        label: Option<String>,
        device: Option<&Device>,
    ) -> Result<Lowered, Problem> {
        let Some(device) = device else {
            return Err(
                self.problem("SAVESNA only allowed in real device emulation mode (See DEVICE)")
            );
        };
        if !device.name.starts_with("ZXSPECTRUM") || device.name == "ZXSPECTRUMNEXT" {
            return Err(self.problem("[SAVESNA] Device must be ZXSPECTRUM48 or ZXSPECTRUM128."));
        }
        let (name, rest) = self.file_name()?;
        let start = match rest.strip_prefix(',').map(str::trim) {
            None => None,
            Some("") => return Err(self.problem("[SAVESNA] Missing start address")),
            Some(start) => match start.split_once(',') {
                Some((_, extra)) => return Err(self.problem(format!("Unexpected: ,{extra}"))),
                None => Some(self.expression_text(start)?),
            },
        };
        if start
            .as_ref()
            .and_then(|start| self.fold(start))
            .is_some_and(|start| start < 0)
        {
            return Err(self.problem("[SAVESNA] Negative values are not allowed"));
        }
        let mut warned = Vec::new();
        let name = fix_slashes(name, true, &mut warned);
        Ok(Lowered {
            warned,
            file: Some(FileCommand::Snapshot { name, start }),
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
