//! `SAVECDT`, which writes Amstrad CPC tape files, as SjASMPlus 1.24.0 reads
//! it.

use asm198x_ir::Expr as Ir;

use super::super::super::expr::Problem;
use super::super::super::{CpcTape, FileCommand, Lowered};
use super::super::warnings::fix_slashes;
use super::{Lowering, label_only};
use crate::expand::sjasmplus::devices::Device;

impl Lowering<'_> {
    /// `SAVECDT command "file"…`.
    pub(super) fn save_cdt(
        &self,
        label: Option<String>,
        device: Option<&Device>,
    ) -> Result<Lowered, Problem> {
        if !device.is_some_and(|d| matches!(&*d.name, "AMSTRADCPC464" | "AMSTRADCPC6128")) {
            return Err(self.problem(
                "[SAVECDT] is allowed only in AMSTRADCPC464 or AMSTRADCPC6128 device mode",
            ));
        }
        let text = self.raw_text();
        let end = text
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .unwrap_or(text.len());
        let (command, rest) = text.split_at(end);
        // A command is all in capitals or all in small letters.
        let command = match command.to_ascii_uppercase() {
            capitals if command == capitals || command == capitals.to_ascii_lowercase() => capitals,
            _ => String::new(),
        };
        if !matches!(
            command.as_str(),
            "FULL" | "EMPTY" | "BASIC" | "CODE" | "HEADLESS"
        ) {
            return Err(self.problem(
                "[SAVECDT] unknown command (commands: FULL, EMPTY, BASIC, CODE, HEADLESS)",
            ));
        }
        let (name, rest) = self.delimited_name(rest.trim_start())?;
        if name.is_empty() {
            return Err(self.problem("[SAVECDT] CDT file name is empty"));
        }
        let tape = match command.as_str() {
            "EMPTY" if rest.is_empty() => CpcTape::Empty,
            "EMPTY" => return Err(self.problem(format!("Unexpected: {rest}"))),
            "FULL" => self.cdt_full(&rest)?,
            "HEADLESS" => self.cdt_headless(&rest)?,
            command => self.cdt_file(command, &rest)?,
        };
        let mut warned = Vec::new();
        let name = fix_slashes(name, true, &mut warned);
        Ok(Lowered {
            warned,
            file: Some(FileCommand::CpcTape { name, tape }),
            ..label_only(label)
        })
    }

    /// `FULL "file"[,start[,mode[,border[,ink0…ink15]]]]`.
    fn cdt_full(&self, rest: &str) -> Result<CpcTape, Problem> {
        let expected = "[SAVECDT] Invalid args. SAVECDT FULL <cdtname>[,<startaddr>\
                        [,<screenmode>[,<border>[,<ink0>...<ink15>]]]]";
        let mut values = if rest.is_empty() {
            Vec::new()
        } else {
            self.cdt_values(rest, 1, 19, expected)?
        }
        .into_iter();
        Ok(CpcTape::Full {
            start: values.next(),
            mode: values.next(),
            colours: values.collect(),
        })
    }

    /// `BASIC "file","name",start,length` and
    /// `CODE "file","name",start,length[,entry]`.
    fn cdt_file(&self, command: &str, rest: &str) -> Result<CpcTape, Problem> {
        let basic = command == "BASIC";
        let expected = if basic {
            "[SAVECDT] Invalid args. SAVECDT BASIC <cdtname>,<name>,<start>,<length>"
        } else {
            "[SAVECDT] Invalid args. SAVECDT CODE <cdtname>,<name>,<start>,<length>\
             [,<customstartaddress>]"
        };
        let Some(rest) = rest.strip_prefix(',') else {
            return Err(self.problem(expected));
        };
        let (name, rest) = self.delimited_name(rest.trim_start())?;
        let most = if basic { 2 } else { 3 };
        let mut values = self.cdt_values(&rest, 2, most, expected)?.into_iter();
        let (Some(start), Some(length)) = (values.next(), values.next()) else {
            return Err(self.problem(expected));
        };
        Ok(if basic {
            CpcTape::Basic {
                name,
                start,
                length,
            }
        } else {
            CpcTape::Code {
                name,
                start,
                length,
                entry: values.next(),
            }
        })
    }

    /// `HEADLESS "file",start,length[,sync[,format]]`.
    fn cdt_headless(&self, rest: &str) -> Result<CpcTape, Problem> {
        let expected = "[SAVECDT] Invalid args. SAVECDT HEADLESS <cdtname>,<start>,<length>\
                        [,<sync>[,<format>]]";
        let mut values = self.cdt_values(rest, 2, 4, expected)?.into_iter();
        let (Some(start), Some(length)) = (values.next(), values.next()) else {
            return Err(self.problem(expected));
        };
        Ok(CpcTape::Headless {
            start,
            length,
            sync: values.next(),
            format: values.next(),
        })
    }

    /// The values in `rest`, each after a comma: `least` or more, and no more
    /// than `most`.
    pub(super) fn cdt_values(
        &self,
        rest: &str,
        least: usize,
        most: usize,
        expected: &str,
    ) -> Result<Vec<Ir>, Problem> {
        let invalid = || self.problem(expected);
        let pieces = rest.strip_prefix(',').ok_or_else(invalid)?;
        let pieces: Vec<&str> = pieces.split(',').map(str::trim).collect();
        // SjASMPlus stops reading at an empty one with more after it.
        if let Some(empty) = pieces.iter().position(|piece| piece.is_empty())
            && (least..pieces.len() - 1).contains(&empty)
        {
            let left = pieces[empty..].join(",");
            return Err(self.problem(format!("Unexpected: ,{left}")));
        }
        if !(least..=most).contains(&pieces.len()) {
            return Err(invalid());
        }
        pieces
            .into_iter()
            .map(|piece| match piece {
                "" => Err(invalid()),
                piece => self.expression_text(piece),
            })
            .collect()
    }
}
