//! `BPLIST` and `SETBREAKPOINT`, which list breakpoints for an emulator, as
//! SjASMPlus 1.24.0 reads them.

use asm198x_ir::Expr as Ir;

use super::super::super::expr::Problem;
use super::super::super::{BreakpointFormat, FileCommand, Lowered};
use super::super::warnings::fix_slashes;
use super::{Lowering, display_pieces, label_only};
use crate::expand::sjasmplus::devices::Device;
use crate::lower::Warning;

impl Lowering<'_> {
    /// `BPLIST "file" [unreal|zesarux|mame|fuse]`. Text after a format is
    /// ignored, and an unknown format is Unreal's, with a warning.
    pub(super) fn breakpoint_list(
        &self,
        label: Option<String>,
        device: Option<&Device>,
    ) -> Result<Lowered, Problem> {
        if device.is_none() {
            return Err(
                self.problem("BPLIST only allowed in real device emulation mode (See DEVICE)")
            );
        }
        let (name, rest) = self.file_name()?;
        if name.is_empty() {
            return Err(self.problem("empty filename"));
        }
        let mut warned = Vec::new();
        let word = rest.split_whitespace().next().unwrap_or_default();
        let lower = word.to_ascii_lowercase();
        // A format is all in capitals or all in small letters.
        let spelled = word == lower || word == lower.to_ascii_uppercase();
        let format = match lower.as_str() {
            "unreal" if spelled => BreakpointFormat::Unreal,
            "zesarux" if spelled => BreakpointFormat::Zesarux,
            "mame" if spelled => BreakpointFormat::Mame,
            "fuse" if spelled => BreakpointFormat::Fuse,
            _ => {
                if !rest.is_empty() {
                    warned.push(Warning::BreakpointFormat(rest));
                }
                BreakpointFormat::Unreal
            }
        };
        let name = fix_slashes(name, true, &mut warned);
        Ok(Lowered {
            warned,
            file: Some(FileCommand::Breakpoints { name, format }),
            ..label_only(label)
        })
    }

    /// `SETBREAKPOINT [address][, "condition"]`, where a condition may stand
    /// alone too. Without an address it is the one here.
    pub(super) fn breakpoint(&self, label: Option<String>) -> Result<Lowered, Problem> {
        let delimited = |text: &str| text.starts_with(['"', '\'', '<']);
        let text = self.raw_text();
        let text = text.trim();
        let (address, condition) = if text.is_empty() || delimited(text) {
            (Ir::Pc, text)
        } else {
            let address = display_pieces(text).first().copied().unwrap_or(text);
            let after = text[address.len()..].trim_start_matches(',').trim_start();
            (self.expression_text(address)?, after)
        };
        let refused = |rest: &str| self.problem(format!("[SETBREAKPOINT] Syntax error: {rest}"));
        let condition = if condition.is_empty() {
            None
        } else if delimited(condition) {
            let (condition, rest) = self.delimited_name(condition)?;
            if !rest.is_empty() {
                return Err(refused(&rest));
            }
            (!condition.is_empty()).then_some(condition)
        } else {
            return Err(refused(condition));
        };
        Ok(Lowered {
            file: Some(FileCommand::Breakpoint { address, condition }),
            ..label_only(label)
        })
    }
}
