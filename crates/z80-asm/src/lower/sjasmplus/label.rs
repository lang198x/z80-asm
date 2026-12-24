//! The offset a SjASMPlus label takes from what follows its name.
//!
//! `label+1` is one byte into the instruction after it, where code that
//! changes itself writes. `label+*` finds that byte: the first of the
//! instruction's value, but not of an index register's displacement. Each
//! rule was measured on SjASMPlus 1.24.0.

use asm198x_ir::{Operation, Piece};
use isa198x::OperandKind;

use crate::ast::{Label, LabelOffset};
use crate::lower::Cpu;
use crate::lower::expr::Problem;
use crate::lower::instruction::form;
use crate::lower::line::Item;

const NO_TARGET: &str = "unresolved smart-SMC symbol (no significant target)";

/// How far past its address `label` is, given the statements its line makes.
pub(crate) fn offset(label: &Label, items: &[Item], cpu: Cpu) -> Result<i64, Problem> {
    match label.offset() {
        None => Ok(0),
        Some(LabelOffset::Bytes(bytes)) => Ok(i64::from(bytes)),
        // One instruction written as several, such as `LD A,B,C,2`, gives
        // the place in the first that has a value.
        Some(LabelOffset::Value) => items
            .iter()
            .filter_map(|item| item.op.as_ref())
            .find_map(|op| target(op, cpu))
            .ok_or_else(|| Problem::at(label, NO_TARGET)),
    }
}

/// Why `label` cannot have the offset it has, if `what` may have none.
pub(crate) fn refused(label: &Label, what: &str) -> Option<Problem> {
    let bytes = match label.offset()? {
        LabelOffset::Bytes(bytes) => bytes,
        LabelOffset::Value => 1,
    };
    (bytes != 0).then(|| Problem::at(label, format!("{what} can't use SMC-offset")))
}

/// Where the value `op` holds starts, in bytes from the start of `op`.
fn target(op: &Operation, cpu: Cpu) -> Option<i64> {
    match op {
        // SjASMPlus counts neither a port nor `PUSH nn`'s value.
        Operation::Instruction { mnemonic, .. }
            if ["IN", "OUT", "PUSH"]
                .iter()
                .any(|none| mnemonic.eq_ignore_ascii_case(none)) =>
        {
            None
        }
        Operation::Instruction { mnemonic, mode, .. } => {
            let form = form(mnemonic, mode, cpu)?;
            let mut at = form.opcode.len();
            // `NEXTREG n,n` has two values, and the second is the one meant.
            let skipped = usize::from(mnemonic.eq_ignore_ascii_case("NEXTREG"));
            let mut values = 0;
            for operand in form.operands {
                if operand.kind != OperandKind::Displacement {
                    if values == skipped {
                        return i64::try_from(at).ok();
                    }
                    values += 1;
                }
                at += usize::from(operand.bytes);
            }
            None
        }
        Operation::ComputedInstruction(pieces) => {
            let mut at = 0;
            for piece in pieces {
                at += match piece {
                    Piece::Val { signed: false, .. } => return Some(at),
                    Piece::Lit(_) => 1,
                    Piece::Val { bytes, .. } | Piece::Packed { bytes, .. } => i64::from(*bytes),
                    _ => return None,
                };
            }
            None
        }
        _ => None,
    }
}
