//! SjASMPlus 1.24.0's structures, lowered: `CStructure::deflab` for the
//! `ENDS` that ends a definition, and `emitlab` and `emitmembs` for an
//! instance. The runner has read the structure; see
//! `expand::sjasmplus::structure`.

use std::cell::RefCell;

use asm198x_ir::{BinOp, DataRange, Expr as Ir, Operation};

use super::super::expr::{Known, Problem};
use super::super::{Item, Lowered, Warning};
use super::warnings::truncated;
use crate::ast::{Line, View};
use crate::expand::sjasmplus::structure::{self, Element, Filled, Structure, Width};
use crate::profile::Profile;

/// `deflab`: the structure's name is its size, and each member label,
/// under the name, its offset. Each is marked as a structure's, which a
/// symbol map shows apart from an `EQU`.
pub(crate) fn defined(structure: &Structure) -> Lowered {
    let size = (structure.name.clone(), structure.size());
    let members = structure
        .labels
        .iter()
        .map(|(name, offset)| (format!("{}.{name}", structure.name), *offset));
    let items = std::iter::once(size)
        .chain(members)
        .flat_map(|(name, value)| {
            [
                Item {
                    label: Some(name.clone()),
                    op: Some(Operation::Equ(Ir::Num(value))),
                },
                Item {
                    label: None,
                    op: Some(Operation::StructSymbol(name)),
                },
            ]
        });
    Lowered::of(items.collect())
}

/// `label` as the address `at`, wherever the line is: a label, not an
/// `EQU`, so it has a page and a symbol map lists it with the labels.
fn placed(label: String, at: Ir) -> [Item; 3] {
    [
        Item {
            label: None,
            op: Some(Operation::PseudoPc(Some(at))),
        },
        Item {
            label: Some(label),
            op: None,
        },
        Item {
            label: None,
            op: Some(Operation::PseudoPc(None)),
        },
    ]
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
    let mut warned = Vec::new();
    if let Some(label) = &label {
        let base = match &designed {
            Some(address) => super::expr::lower(address, profile, known)?,
            None => Ir::Pc,
        };
        // `emitlab` warns where the structure's `ALIGN` does not divide
        // the address.
        let address = base
            .eval_with(&|name| known.value(name), known.pc(), 0)
            .ok();
        if let Some(address) = address.filter(|_| structure.max_alignment > 0) {
            let by = address.wrapping_neg() & (structure.max_alignment - 1);
            if by != 0 {
                warned.push(Warning::Misaligned {
                    name: structure.name.clone(),
                    align: structure.max_alignment,
                    by,
                });
            }
        }
        if designed.is_some() {
            items.extend(placed(label.clone(), base.clone()));
        } else {
            items.push(Item {
                label: Some(label.clone()),
                op: None,
            });
        }
        for (name, offset) in &structure.labels {
            items.extend(placed(
                format!("{label}.{name}"),
                plus(base.clone(), *offset),
            ));
        }
    }
    if designed.is_some() {
        if label.is_none() {
            warned.push(Warning::DesignedWithoutLabel);
        }
        return Ok(Lowered {
            warned,
            ..Lowered::of(items)
        });
    }
    let mut problem = None;
    let defaults = RefCell::new(Vec::new());
    let filled = structure::fill(
        &structure.members,
        &elements,
        false,
        |expr, _| {
            let value = super::expr::lower(expr, profile, known).unwrap_or_else(|found| {
                problem.get_or_insert(found);
                Ir::Num(0)
            });
            (value, None)
        },
        // A default too wide for its member is warned of again at each
        // instance that takes it.
        |default, width, moves| {
            let bits = match width {
                Width::Byte => Some(8),
                Width::Word => Some(16),
                Width::D24 => Some(24),
                Width::Dword => None,
            };
            defaults
                .borrow_mut()
                .extend(bits.and_then(|bits| truncated(default, bits)));
            (Ir::Num(cut(width, default)), moves)
        },
    );
    if let Some(problem) = problem {
        return Err(problem);
    }
    warned.extend(defaults.into_inner());
    if filled.text_given {
        return Err(Problem::not_yet(
            line,
            "a TEXT member's bytes in an initialiser are not lowered yet",
        ));
    }
    if let Some(message) = filled.problems.into_iter().next() {
        return Err(Problem::at(line, message));
    }
    let mut moving = Vec::new();
    for member in filled.members {
        let op = match member {
            Filled::Block { len, fill } => {
                let Some(len) = usize::try_from(len).ok().filter(|&len| len > 0) else {
                    continue;
                };
                match fill {
                    Some(fill) => Operation::Bytes(vec![Ir::Num(i64::from(fill)); len]),
                    // A device's memory keeps what was there.
                    None => Operation::Reserve(len),
                }
            }
            Filled::Value {
                width,
                value: (value, moves),
            } => {
                moving.extend(moves.map(|moves| (items.len(), moves)));
                match width {
                    Width::Byte => Operation::Bytes(vec![value]),
                    Width::Word => Operation::Words(vec![value]),
                    Width::D24 => sized(3, value),
                    Width::Dword => sized(4, value),
                }
            }
            Filled::Text(bytes) => {
                Operation::Bytes(bytes.into_iter().map(|b| Ir::Num(i64::from(b))).collect())
            }
            Filled::Open | Filled::Close => continue,
        };
        items.push(Item {
            label: None,
            op: Some(op),
        });
    }
    Ok(Lowered {
        warned,
        moving,
        ..Lowered::of(items)
    })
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
