//! Encoding lowered instructions as Asm198x's engine does, for the tests
//! that compare lowering with a reference assembler's bytes.

use asm198x_ir::{Expr as Ir, Operation, Piece};
use isa198x::OperandKind as Kind;
use isa198x::z80;

/// The low `bytes` bytes of `value`, least significant first.
fn little_endian(value: i64, bytes: u8) -> impl Iterator<Item = u8> {
    (0..bytes).map(move |i| (value >> (8 * i)) as u8)
}

/// Encodes an operation as Asm198x's engine does, for an instruction at 0,
/// with `symbols` giving every symbol's final value.
pub(crate) fn encode(op: &Operation, symbols: &dyn Fn(&str) -> Option<i64>) -> Option<Vec<u8>> {
    encode_at(op, symbols, 0)
}

/// [`encode`], for an instruction at `pc`.
pub(crate) fn encode_at(
    op: &Operation,
    symbols: &dyn Fn(&str) -> Option<i64>,
    pc: i64,
) -> Option<Vec<u8>> {
    let value = |expr: &Ir| {
        expr.eval_with(&|name: &str| symbols(name), Some(pc), 0)
            .ok()
    };
    match op {
        Operation::Instruction {
            mnemonic,
            mode,
            operands,
        } => {
            let form = z80::SET
                .find_form(mnemonic, mode)
                .or_else(|| z80::NEXT.find_form(mnemonic, mode))?;
            let len: usize = form.opcode.len()
                + form
                    .operands
                    .iter()
                    .map(|o| usize::from(o.bytes))
                    .sum::<usize>()
                + form.suffix.len();
            let mut bytes = form.opcode.to_vec();
            for (slot, expr) in form.operands.iter().zip(operands) {
                let v = value(expr)?;
                match slot.kind {
                    Kind::RelativePc => {
                        let offset = v - pc - len as i64;
                        (-128..=127).contains(&offset).then_some(())?;
                        bytes.push(offset as u8);
                    }
                    Kind::Displacement => {
                        (-128..=127).contains(&v).then_some(())?;
                        bytes.push(v as u8);
                    }
                    Kind::ImmediateBe => {
                        bytes.extend(
                            little_endian(v, slot.bytes)
                                .collect::<Vec<_>>()
                                .into_iter()
                                .rev(),
                        );
                    }
                    _ => bytes.extend(little_endian(v, slot.bytes)),
                }
            }
            bytes.extend(form.suffix);
            Some(bytes)
        }
        Operation::ComputedInstruction(pieces) => {
            let mut bytes = Vec::new();
            for piece in pieces {
                match piece {
                    Piece::Lit(byte) => bytes.push(*byte),
                    Piece::Val {
                        expr,
                        bytes: n,
                        signed,
                        ..
                    } => {
                        let v = value(expr)?;
                        if *signed {
                            (-128..=127).contains(&v).then_some(())?;
                        }
                        bytes.extend(little_endian(v, *n));
                    }
                    Piece::Packed {
                        expr,
                        bytes: n,
                        min,
                        max,
                        mask,
                        or_bits,
                        ..
                    } => {
                        let v = value(expr)?;
                        (*min..=*max).contains(&v).then_some(())?;
                        let packed = (v & i64::from(*mask)) | i64::from(*or_bits);
                        bytes.extend(little_endian(packed, *n));
                    }
                    Piece::Branch { .. } => return None,
                }
            }
            Some(bytes)
        }
        _ => None,
    }
}
