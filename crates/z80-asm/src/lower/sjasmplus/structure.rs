//! SjASMPlus 1.24.0's structures, lowered: `CStructure::deflab` for the
//! `ENDS` that ends a definition, and `emitlab` and `emitmembs` for an
//! instance. The runner has read the structure; see
//! `expand::sjasmplus::structure`.

use asm198x_ir::{BinOp, DataRange, Expr as Ir, Operation};

use super::super::expr::{Known, Problem};
use super::super::{Item, Lowered};
use crate::ast::{Line, View};
use crate::expand::sjasmplus::structure::{self, Element, Filled, Structure, Width};
use crate::profile::Profile;

/// `deflab`: the structure's name is its size, and each member label,
/// under the name, its offset.
pub(crate) fn defined(structure: &Structure) -> Lowered {
    let size = Item {
        label: Some(structure.name.clone()),
        op: Some(Operation::Equ(Ir::Num(structure.size()))),
    };
    let members = structure.labels.iter().map(|(name, offset)| Item {
        label: Some(format!("{}.{name}", structure.name)),
        op: Some(Operation::Equ(Ir::Num(*offset))),
    });
    Lowered::of(std::iter::once(size).chain(members).collect())
}

/// An instance of `structure` on `line`, labelled `label`: the label and
/// one under it for each member label, then the members' bytes, each the
/// initialiser's value or the member's default. `label = address` gives
/// the labels that address and makes no bytes.
pub(crate) fn instance(
    line: &Line,
    structure: &Structure,
    label: Option<String>,
    profile: &Profile,
    known: &dyn Known,
) -> Result<Lowered, Problem> {
    let (_, elements) = structure::instance(line.syntax())
        .ok_or_else(|| Problem::at(line, "Unrecognized instruction"))?;
    let designed = designed_address(&elements);
    let mut items = Vec::new();
    if let Some(label) = &label {
        let base = match &designed {
            Some(address) => super::expr::lower(address, profile, known)?,
            None => Ir::Pc,
        };
        items.push(Item {
            label: Some(label.clone()),
            op: designed.as_ref().map(|_| Operation::Equ(base.clone())),
        });
        for (name, offset) in &structure.labels {
            items.push(Item {
                label: Some(format!("{label}.{name}")),
                op: Some(Operation::Equ(plus(base.clone(), *offset))),
            });
        }
    }
    if designed.is_some() {
        return Ok(Lowered::of(items));
    }
    let mut problem = None;
    let filled = structure::fill(
        &structure.members,
        &elements,
        false,
        |expr, _| {
            super::expr::lower(expr, profile, known).unwrap_or_else(|found| {
                problem.get_or_insert(found);
                Ir::Num(0)
            })
        },
        |default, width| Ir::Num(cut(width, default)),
    );
    if let Some(problem) = problem {
        return Err(problem);
    }
    if filled.text_given {
        return Err(Problem::not_yet(
            line,
            "a TEXT member's bytes in an initialiser are not lowered yet",
        ));
    }
    if let Some(message) = filled.problems.into_iter().next() {
        return Err(Problem::at(line, message));
    }
    items.extend(filled.members.into_iter().filter_map(|member| {
        let op = match member {
            Filled::Block { len, fill } => {
                let len = usize::try_from(len).ok().filter(|&len| len > 0)?;
                Operation::Bytes(vec![Ir::Num(i64::from(fill.unwrap_or(0))); len])
            }
            Filled::Value { width, value } => match width {
                Width::Byte => Operation::Bytes(vec![value]),
                Width::Word => Operation::Words(vec![value]),
                Width::D24 => sized(3, value),
                Width::Dword => sized(4, value),
            },
            Filled::Text(bytes) => {
                Operation::Bytes(bytes.into_iter().map(|b| Ir::Num(i64::from(b))).collect())
            }
            Filled::Open | Filled::Close => return None,
        };
        Some(Item {
            label: None,
            op: Some(op),
        })
    }));
    Ok(Lowered::of(items))
}

/// The address after `=`, `ParseDesignedAddress`, if the instance gives
/// one in place of an initialiser.
fn designed_address(elements: &[Element]) -> Option<crate::ast::Expr> {
    match elements {
        [Element::Equals, Element::Value(address)] => Some(address.clone()),
        _ => None,
    }
}

/// `value` cut to `width`, as SjASMPlus emits a default.
const fn cut(width: Width, value: i64) -> i64 {
    match width {
        Width::Byte => value & 0xFF,
        Width::Word => value & 0xFFFF,
        Width::D24 => value & 0xFF_FFFF,
        Width::Dword => value & 0xFFFF_FFFF,
    }
}

/// `base` moved on by `offset`.
fn plus(base: Ir, offset: i64) -> Ir {
    if offset == 0 {
        return base;
    }
    Ir::Bin(BinOp::Add, Box::new(base), Box::new(Ir::Num(offset)))
}

/// `width` bytes of `value`, low byte first.
fn sized(width: u8, value: Ir) -> Operation {
    Operation::Sized {
        width,
        big_endian: false,
        range: DataRange::SignedOrUnsigned,
        values: vec![value],
    }
}
