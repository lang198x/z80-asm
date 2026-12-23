//! `RELOCATE_START`, `RELOCATE_END` and `RELOCATE_TABLE`, as SjASMPlus
//! 1.24.0's `relocate.cpp` reads them. The assembler keeps the table, which
//! it is told of in [`Lowered::relocation`], since only it knows which
//! labels move with the block.

use asm198x_ir::Operation;

use super::super::super::expr::Problem;
use super::super::super::{Item, Lowered, Relocation};
use super::{Lowering, label_only, split_commas};

impl Lowering<'_> {
    /// `RELOCATE_START [HIGH]`.
    pub(super) fn relocate_start(&self, label: Option<String>) -> Result<Lowered, Problem> {
        let text = self.raw_text();
        let high = match text.trim_end() {
            "" => false,
            "high" | "HIGH" => true,
            other => return Err(self.problem(format!("Unexpected: {other}"))),
        };
        Ok(Lowered {
            relocation: Some(Relocation::Start { high }),
            ..label_only(label)
        })
    }

    /// `RELOCATE_END`.
    pub(super) fn relocate_end(&self, label: Option<String>) -> Result<Lowered, Problem> {
        match self.raw_text().trim_end() {
            "" => Ok(Lowered {
                relocation: Some(Relocation::End),
                ..label_only(label)
            }),
            other => Err(self.problem(format!("Unexpected: {other}"))),
        }
    }

    /// `RELOCATE_TABLE [subtract]`. The words are the assembler's to fill in.
    pub(super) fn relocate_table(&self, label: Option<String>) -> Result<Lowered, Problem> {
        let text = self.raw_text();
        let subtract = if text.trim_end().is_empty() {
            0
        } else {
            let pieces = split_commas(&text);
            let first = pieces.first().map_or("", |piece| piece.trim());
            let refused = |_| {
                self.problem(format!(
                    "[RELOCATE_TABLE] Syntax error in <subtract_offset>: {}",
                    text.trim_end()
                ))
            };
            if first.is_empty() {
                return Err(refused(()));
            }
            let value = self
                .expression_text(first)
                .map_err(|_| refused(()))
                .and_then(|value| self.required(&value))?;
            if pieces.len() > 1 {
                let rest = pieces[1..].join(",");
                return Err(self.problem(format!("Unexpected: ,{}", rest.trim())));
            }
            value
        };
        Ok(Lowered {
            relocation: Some(Relocation::Table { subtract }),
            ..Lowered::of(vec![Item {
                label,
                op: Some(Operation::Words(Vec::new())),
            }])
        })
    }
}
