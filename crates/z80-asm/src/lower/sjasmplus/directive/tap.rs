//! `EMPTYTAP` and `SAVETAP`, which write ZX Spectrum tape files, as
//! SjASMPlus 1.24.0 reads them.

use asm198x_ir::{Operation, TapeKind};

use super::super::super::expr::Problem;
use super::super::super::{FileCommand, Item, Lowered, TapBlock, TapHeader};
use super::super::warnings::fix_slashes;
use super::{Lowering, display_pieces, label_only};
use crate::expand::sjasmplus::devices::Device;

impl Lowering<'_> {
    /// `EMPTYTAP "file"`, which needs no device.
    pub(super) fn empty_tap(&self, label: Option<String>) -> Result<Lowered, Problem> {
        let (name, rest) = self.file_name()?;
        if name.is_empty() {
            return Err(self.problem("[EMPTYTAP] Syntax error"));
        }
        if !rest.is_empty() {
            return Err(self.problem(format!("Unexpected: {rest}")));
        }
        let mut warned = Vec::new();
        let name = fix_slashes(name, true, &mut warned);
        Ok(Lowered {
            warned,
            file: Some(FileCommand::EmptyTap { name }),
            ..label_only(label)
        })
    }

    /// `SAVETAP "file"[,start]`, the whole machine behind a loader. `text` is
    /// what follows the comma.
    fn tape_machine(
        &self,
        label: Option<String>,
        device: Option<&Device>,
        name: String,
        text: &str,
    ) -> Result<Lowered, Problem> {
        let start = match display_pieces(text).as_slice() {
            [] | [""] => None,
            [start] => Some(self.expression_text(start)?),
            [first, ..] => {
                return Err(self.problem(format!("Unexpected: {}", &text[first.len()..])));
            }
        };
        if let Some(device) = device
            && (!device.name.starts_with("ZXSPECTRUM") || device.is_next())
        {
            return Err(self.problem(format!(
                "[SAVETAP snapshot] Device is not of ZX Spectrum type.: {}",
                device.name
            )));
        }
        let mut warned = Vec::new();
        let name = fix_slashes(name, true, &mut warned);
        Ok(Lowered {
            warned,
            file: Some(FileCommand::TapeMachine { name, start }),
            ..label_only(label)
        })
    }

    /// `SAVETAP "file",kind,…`, or without a kind the whole machine.
    pub(super) fn save_tap(
        &self,
        label: Option<String>,
        device: Option<&Device>,
    ) -> Result<Lowered, Problem> {
        if device.is_none() {
            return Err(
                self.problem("SAVETAP only allowed in real device emulation mode (See DEVICE)")
            );
        }
        let (name, rest) = self.file_name()?;
        if name.is_empty() {
            return Err(self.problem("[SAVETAP] Syntax error"));
        }
        let text = match rest.strip_prefix(',') {
            Some(text) => text.trim_start(),
            None if rest.is_empty() => "",
            None => return Err(self.problem(format!("Unexpected: {rest}"))),
        };
        if text.starts_with(',') {
            return Err(self.problem("[SAVETAP] Syntax error. No parameters"));
        }
        if text.is_empty() && !rest.is_empty() {
            return Err(self.problem("[SAVETAP] Syntax error"));
        }
        let end = text
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .unwrap_or(text.len());
        let (kind, rest) = text.split_at(end);
        let rest = rest.trim_start();
        // A kind is all in capitals or all in small letters.
        let capitals = kind.to_ascii_uppercase();
        let known = matches!(
            capitals.as_str(),
            "BASIC" | "NUMBERS" | "CHARS" | "CODE" | "HEADLESS"
        ) && (kind == capitals || kind == capitals.to_ascii_lowercase());
        if !known || !rest.starts_with(',') {
            return self.tape_machine(label, device, name, text);
        }
        let block = if capitals == "HEADLESS" {
            self.tap_headless(rest)?
        } else {
            self.tap_named(&capitals, &rest[1..])?
        };
        let mut warned = Vec::new();
        let name = fix_slashes(name, true, &mut warned);
        // The plainest form is an operation, as it was before the rest.
        let (kind, title, start, length) = match block {
            TapBlock {
                header:
                    TapHeader::Code {
                        name,
                        load: None,
                        last: None,
                    },
                start,
                length: Some(length),
            } => (TapeKind::Code, name, start, length),
            TapBlock {
                header:
                    TapHeader::Basic {
                        name,
                        autostart: None,
                        program_length: None,
                    },
                start,
                length: Some(length),
            } => (TapeKind::Program, name, start, length),
            block => {
                return Ok(Lowered {
                    warned,
                    file: Some(FileCommand::Tap { name, block }),
                    ..label_only(label)
                });
            }
        };
        let op = Operation::SaveTape {
            file: name,
            kind,
            name: title,
            start,
            length,
        };
        Ok(Lowered {
            warned,
            ..Lowered::of(vec![Item {
                label,
                op: Some(op),
            }])
        })
    }

    /// `,start[,length[,flag]]`.
    fn tap_headless(&self, rest: &str) -> Result<TapBlock, Problem> {
        let expected = "[SAVETAP] Syntax error. Missing start address";
        let mut values = self.cdt_values(rest, 1, 3, expected)?.into_iter();
        let start = values.next().ok_or_else(|| self.problem(expected))?;
        Ok(TapBlock {
            start,
            length: values.next(),
            header: TapHeader::None {
                flag: values.next(),
            },
        })
    }

    /// `"name",start,length[,value[,value]]`.
    fn tap_named(&self, kind: &str, rest: &str) -> Result<TapBlock, Problem> {
        let (name, rest) = self.delimited_name(rest.trim_start())?;
        if name.is_empty() {
            return Err(self.problem("[SAVETAP] Syntax error in tape file name"));
        }
        let expected = if rest.matches(',').count() < 2 && rest.len() > 1 {
            "[SAVETAP] Syntax error. Missing block length"
        } else {
            "[SAVETAP] Syntax error. Missing start address"
        };
        let mut values = self.cdt_values(&rest, 2, 4, expected)?.into_iter();
        let start = values.next().ok_or_else(|| self.problem(expected))?;
        let length = values.next();
        let (first, second) = (values.next(), values.next());
        let header = match kind {
            "BASIC" => TapHeader::Basic {
                name,
                autostart: first,
                program_length: second,
            },
            "CODE" => TapHeader::Code {
                name,
                load: first,
                last: second,
            },
            // SjASMPlus reads a second value here and ignores it.
            _ => TapHeader::Array {
                name,
                characters: kind == "CHARS",
                variable: first,
            },
        };
        Ok(TapBlock {
            header,
            start,
            length,
        })
    }
}
