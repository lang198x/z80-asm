//! `EMPTYTRD` and `SAVETRD`, which write TR-DOS disks, as SjASMPlus 1.24.0
//! reads them.

use super::super::super::expr::Problem;
use super::super::super::{FileCommand, Lowered, TrDosMode, TrDosName};
use super::super::warnings::fix_slashes;
use super::{Lowering, label_only};
use crate::expand::sjasmplus::devices::Device;
use crate::lower::Warning;
use crate::source_bytes::{text, to_bytes};

impl Lowering<'_> {
    /// `EMPTYTRD "file"[,label]`, which needs no device.
    pub(super) fn empty_trd(&self, line_label: Option<String>) -> Result<Lowered, Problem> {
        let (name, rest) = self.file_name()?;
        if name.is_empty() {
            return Err(self.problem("[EMPTYTRD] Syntax error"));
        }
        let mut warned = Vec::new();
        let name = fix_slashes(name, true, &mut warned);
        let mut label = [b' '; 8];
        let mut left = rest.clone();
        if let Some(rest) = rest.strip_prefix(',') {
            let (given, rest) = self.delimited_name(rest.trim_start())?;
            let given = to_bytes(&given);
            if given.is_empty() {
                return Err(self.problem("[EMPTYTRD] Syntax error, empty label"));
            }
            let kept = given.len().min(8);
            label[..kept].copy_from_slice(&given[..kept]);
            if given.len() > 8 {
                warned.push(Warning::TrDosLabel(text(&label)));
            }
            left = rest;
        }
        if !left.is_empty() {
            return Err(self.problem(format!("Unexpected: {left}")));
        }
        Ok(Lowered {
            warned,
            file: Some(FileCommand::EmptyTrDos { name, label }),
            ..label_only(line_label)
        })
    }

    /// `SAVETRD "file",[|&]"name",start,length[,autostart[,length without
    /// variables]]`.
    pub(super) fn save_trd(
        &self,
        label: Option<String>,
        device: Option<&Device>,
    ) -> Result<Lowered, Problem> {
        if device.is_none() {
            return Err(
                self.problem("SAVETRD only allowed in real device emulation mode (See DEVICE)")
            );
        }
        let (disk, rest) = self.file_name()?;
        let Some(rest) = rest.strip_prefix(',').map(str::trim_start) else {
            return Err(self.problem("[SAVETRD] Syntax error. No parameters"));
        };
        let (mode, rest) = match rest.as_bytes().first() {
            Some(b'|') => (TrDosMode::Replace, rest[1..].trim_start()),
            Some(b'&') => (TrDosMode::Append, rest[1..].trim_start()),
            _ => (TrDosMode::Add, rest),
        };
        let (name, rest) = if rest.starts_with(',') {
            (String::new(), rest.to_owned())
        } else {
            self.delimited_name(rest)?
        };
        if name.is_empty() {
            return Err(self.problem("[SAVETRD] No filename"));
        }
        let Some(rest) = rest.strip_prefix(',') else {
            return Err(self.problem("[SAVETRD] Syntax error. No address"));
        };
        let pieces: Vec<&str> = rest.split(',').map(str::trim).collect();
        let [start, length, more @ ..] = pieces.as_slice() else {
            return Err(self.problem("[SAVETRD] Syntax error. No length"));
        };
        // SjASMPlus says what is wrong with these two only once it has read
        // the rest.
        let given = |piece: &str| match piece {
            "" => Ok(None),
            piece => self.expression_text(piece).map(Some),
        };
        let (start, length) = (given(start)?, given(length)?);
        if mode == TrDosMode::Append && !more.is_empty() {
            return Err(self.problem("[SAVETRD] Autostart is not used here"));
        }
        let needed = |piece: Option<&&str>| match piece {
            None => Ok(None),
            Some(&"") => Err(self.problem("[SAVETRD] Syntax error")),
            Some(piece) => self.expression_text(piece).map(Some),
        };
        let (autostart, program_length) = (needed(more.first())?, needed(more.get(1))?);
        if let Some(extra) = more.get(2..).filter(|extra| !extra.is_empty()) {
            return Err(self.problem(format!("Unexpected: ,{}", extra.join(","))));
        }
        let mut warned = Vec::new();
        let disk = fix_slashes(disk, true, &mut warned);
        let on_disk = trdos_name(&name, mode, &mut warned);
        Ok(Lowered {
            warned,
            file: Some(FileCommand::TrDos {
                disk,
                name: on_disk,
                mode,
                start,
                length,
                autostart,
                program_length,
            }),
            ..label_only(label)
        })
    }
}

/// `name` as a TR-DOS directory holds it, with SjASMPlus's warnings, which it
/// doesn't give when it adds to a file.
fn trdos_name(name: &str, mode: TrDosMode, warned: &mut Vec<Warning>) -> TrDosName {
    let given = to_bytes(name);
    let dot = given.iter().rposition(|byte| *byte == b'.');
    let (base, extension) = match dot {
        Some(dot) => (&given[..dot], &given[dot + 1..]),
        None => (&given[..], &[][..]),
    };
    let mut bytes = [b' '; 11];
    let kept = base.len().min(8);
    bytes[..kept].copy_from_slice(&base[..kept]);
    let kept = extension.len().min(3);
    bytes[8..8 + kept].copy_from_slice(&extension[..kept]);
    let mut warn = |warning: fn(String) -> Warning| {
        if mode != TrDosMode::Append {
            warned.push(warning(name.to_owned()));
        }
    };
    let mut long = kept > 1;
    if long {
        warn(Warning::TrDosLongExtension);
        if bytes[8] == b'B' {
            warn(Warning::TrDosBasicExtension);
            long = mode == TrDosMode::Append;
        }
    } else if !matches!(bytes[8], b'B' | b'C' | b'D' | b'#') {
        warn(Warning::TrDosExtension);
    }
    TrDosName { bytes, long }
}
