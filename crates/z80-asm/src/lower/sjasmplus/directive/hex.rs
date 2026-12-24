//! `HEXOUT` and `HEXEND`, which write what is assembled as Intel HEX, and
//! `EXPORT`, which lists a label's value, as SjASMPlus 1.24.0 reads them.

use asm198x_ir::Expr as Ir;

use super::super::super::expr::Problem;
use super::super::super::{FileCommand, Lowered};
use super::super::warnings::fix_slashes;
use super::{Lowering, label_only};
use crate::expand::sjasmplus::words;

impl Lowering<'_> {
    /// `HEXOUT "file"`.
    pub(super) fn hex_out(&self, label: Option<String>) -> Result<Lowered, Problem> {
        let (name, rest) = self.file_name()?;
        if name.is_empty() {
            return Err(self.problem("[HEXOUT] invalid filename"));
        }
        if !rest.is_empty() {
            return Err(self.problem(format!("Unexpected: {rest}")));
        }
        let mut warned = Vec::new();
        let name = fix_slashes(name, true, &mut warned);
        Ok(Lowered {
            warned,
            file: Some(FileCommand::OpenHex { name }),
            ..label_only(label)
        })
    }

    /// `HEXEND [start]`.
    pub(super) fn hex_end(&self, label: Option<String>) -> Result<Lowered, Problem> {
        let start = match self.operands.as_slice() {
            [] => None,
            _ => Some(self.value(self.one("[HEXEND] Syntax error")?)?),
        };
        Ok(Lowered {
            file: Some(FileCommand::CloseHex { start }),
            ..label_only(label)
        })
    }

    /// `EXPORT label`. The name goes in the file as it is written here, and
    /// not with the module or main label it belongs to.
    pub(super) fn export(&self, label: Option<String>) -> Result<Lowered, Problem> {
        let text = self.raw_text();
        let text = text.trim_end();
        let Some((start, end)) = words::identifier(text.as_bytes(), 0) else {
            return Err(self.problem(format!("[EXPORT] Syntax error: {text}")));
        };
        let after = text[end..].trim_start();
        if !after.is_empty() {
            return Err(self.problem(format!("Unexpected: {after}")));
        }
        let name = &text[start..end];
        Ok(Lowered {
            file: Some(FileCommand::Export {
                name: name.to_owned(),
                // Only the last pass reads the label, so an `IFUSED` above
                // this line does not count it.
                value: if self.known.last_pass() {
                    self.expression_text(name)?
                } else {
                    Ir::Num(0)
                },
            }),
            ..label_only(label)
        })
    }
}
